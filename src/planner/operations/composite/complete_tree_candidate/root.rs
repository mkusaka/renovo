//! Internal composition of previously verified source root lanes, now
//! consuming the same full-tree response evidence as every other occurrence.
use super::super::{
    INVALID, Origin, Profile, SourceContext,
    complete_tree_source::Entry,
    intent,
    joint_source::{
        inventory,
        model::{Member, Stage},
    },
    maintenance_branch, ordinary_source_branch, release_metadata, stable,
};
use super::{OccurrenceReview, Proposal, RootFact, SourceBranch};
use std::collections::BTreeMap;

pub(super) struct Input<'a> {
    pub(super) profile: &'a Profile,
    pub(super) workflow: Option<&'a inventory::Workflow>,
    pub(super) origin: Origin,
    pub(super) now: u64,
    pub(super) trusted: &'a intent::Trusted,
    pub(super) max_response_age_seconds: u64,
    pub(super) rows: &'a [Entry],
}
pub(super) struct RootReview {
    pub(super) by_occurrence: BTreeMap<usize, OccurrenceReview>,
    pub(super) maintenance: Vec<Proposal>,
    pub(super) complete: bool,
}
fn branch(m: &Member) -> SourceBranch {
    SourceBranch {
        name: m.source_branch_name.clone(),
        group_name: m.source_group_name.clone(),
        group_slug: m.source_group_slug.clone(),
        automerge: m.source_automerge,
        platform_automerge: m.source_platform_automerge,
        automerge_type: m.source_automerge_type,
        minimum_group_size: m.source_minimum_group_size,
    }
}
fn enrich(m: Member, row: &Entry, source: &SourceContext) -> Result<Proposal, String> {
    if m.manager != row.manager
        || m.file != row.file
        || m.dep_type.as_deref() != row.dep_type
        || m.name.as_deref() != Some(row.name.as_str())
        || m.current_value != row.current_value
        || m.current_digest != row.current_digest
    {
        return Err(INVALID.into());
    }
    let facts = branch(&m);
    let mut out = Proposal::for_occurrence(row, source, m.current_version, m.kind, facts);
    out.bucket = m.bucket;
    out.release = m.release;
    out.value = m.value;
    out.digest = m.digest;
    out.pending = m.pending;
    out.pending_versions = m.pending_versions;
    out.lockfile_update = m.lockfile_update;
    out.source_is_bump = m.source_is_bump;
    out.replace_position = m.source_file_replace_position;
    Ok(out)
}
fn maintenance(member: &Member, file: &str) -> Result<Proposal, String> {
    if member.kind != "lockFileMaintenance"
        || member.name.is_some()
        || member.dep_type.is_some()
        || member.release.is_some()
        || member.value.is_some()
    {
        return Err(INVALID.into());
    }
    let b = branch(member);
    Ok(Proposal {
        manager: "npm",
        file: file.into(),
        dep_type: None,
        name: None,
        kind: member.kind,
        bucket: None,
        current_value: None,
        current_version: None,
        current_digest: None,
        release: None,
        value: None,
        digest: None,
        pending: member.pending,
        pending_versions: member.pending_versions.clone(),
        lockfile_update: member.lockfile_update,
        source_is_bump: member.source_is_bump,
        replace_position: None,
        replace_string: None,
        new_name: None,
        new_package_name: None,
        replacement_name: None,
        replacement_version: None,
        datasource: None,
        source_url: None,
        source_branch_name: b.name,
        source_group_name: b.group_name,
        source_group_slug: b.group_slug,
        source_automerge: b.automerge,
        source_platform_automerge: b.platform_automerge,
        source_automerge_type: b.automerge_type,
        source_minimum_group_size: b.minimum_group_size,
        occurrence_ordinal: None,
        native_literal_offset: None,
        executable: false,
    })
}

pub(super) fn evaluate(
    input: Input<'_>,
    mut release: impl FnMut(&Entry) -> (SourceContext, release_metadata::Response),
) -> Result<RootReview, String> {
    let old = inventory::extract(input.profile, input.workflow)?;
    let mut roots = BTreeMap::new();
    for row in input.rows.iter().filter(|r| r.manager == "npm") {
        if row.file != "package.json"
            || roots
                .insert((row.dep_type.ok_or(INVALID)?, row.name.as_str()), row)
                .is_some()
        {
            return Err(INVALID.into());
        }
    }
    let mut legacy = vec![];
    let mut catalog = vec![];
    let mut peers = vec![];
    let mut tool = None;
    let mut sources = BTreeMap::new();
    for row in old.into_iter().filter(|r| r.manager == "npm") {
        let actual = roots
            .get(&(row.dep_type, row.name.as_str()))
            .ok_or(INVALID)?;
        if actual.current_value != row.current_value || actual.locked != row.locked {
            return Err(INVALID.into());
        }
        let (source, response) = release(actual);
        sources.insert(actual.ordinal, source.clone());
        match row.lane {
            "ordinary" => {
                let current = row.locked.clone().ok_or(INVALID)?;
                if let release_metadata::Response::Observed { raw_releases, .. } = &response {
                    legacy.push(super::super::Observation {
                        dep_type: row.dep_type.into(),
                        dep_name: row.name.clone(),
                        current_version: current.clone(),
                        source: source.clone(),
                        releases: raw_releases
                            .iter()
                            .filter(|r| stable(&r.version).is_some())
                            .map(|r| super::super::Release {
                                version: r.version.clone(),
                                published: r.published,
                            })
                            .collect(),
                    });
                }
                catalog.push(release_metadata::Declaration::bind(
                    row.dep_type.into(),
                    row.name,
                    current,
                    source,
                    response,
                ));
            }
            "peer_engine" => peers.push((row, source, response)),
            "package_manager" => {
                if tool.replace((source, response)).is_some() {
                    return Err(INVALID.into());
                }
            }
            _ => return Err(INVALID.into()),
        }
    }
    if sources.len() != roots.len() {
        return Err(INVALID.into());
    }
    let observed = super::super::Observed {
        basis: input.profile.basis.clone(),
        origin: input.origin,
        now: input.now,
        declarations: legacy,
    };
    let catalog = release_metadata::Mode::from_joint(
        input.profile.basis.clone(),
        catalog,
        input.max_response_age_seconds,
    );
    let ordinary = ordinary_source_branch::inspect_joint(
        input.profile.clone(),
        observed,
        catalog,
        input.trusted.clone(),
    )?;
    let peer = release_metadata::peer_engine::inspect_joint(
        input.profile.clone(),
        input.origin,
        input.trusted.clone(),
        input.max_response_age_seconds,
        input.now,
        peers,
    )?;
    let mut facts = ordinary.full_tree_facts();
    facts.extend(peer.full_tree_facts());
    let mut stages = vec![ordinary.into_joint(), peer.into_joint()];
    if let Some((source, response)) = tool {
        let pm = release_metadata::package_manager::inspect_joint(
            input.profile.clone(),
            input.origin,
            input.now,
            source,
            response,
            input.trusted.clone(),
            input.max_response_age_seconds,
        )?;
        facts.extend(pm.full_tree_facts());
        stages.push(pm.into_joint());
    }
    let maintenance_stage = maintenance_branch::inspect_joint(
        input.profile.clone(),
        input.origin,
        input.now,
        input.trusted.clone(),
    )?
    .into_joint();
    let mut maintenance_rows = vec![];
    for member in &maintenance_stage.flattened {
        maintenance_rows.push(maintenance(member, "package.json")?);
        if input.workflow.is_some() {
            maintenance_rows.push(maintenance(member, "pnpm-workspace.yaml")?);
        }
    }
    let complete = maintenance_stage.complete && stages.iter().all(|stage| stage.complete);
    let mut proposals = BTreeMap::<usize, Vec<Proposal>>::new();
    for Stage { flattened, .. } in stages {
        for member in flattened {
            let key = (
                member.dep_type.as_deref().ok_or(INVALID)?,
                member.name.as_deref().ok_or(INVALID)?,
            );
            let actual = *roots.get(&key).ok_or(INVALID)?;
            proposals.entry(actual.ordinal).or_default().push(enrich(
                member,
                actual,
                sources.get(&actual.ordinal).ok_or(INVALID)?,
            )?);
        }
    }
    let mut by_occurrence = BTreeMap::new();
    for RootFact {
        dep_type,
        name,
        source_current,
        source_skip_reason,
        complete,
        ..
    } in facts
    {
        let actual = roots.get(&(dep_type, name.as_str())).ok_or(INVALID)?;
        let proposals = proposals.remove(&actual.ordinal).unwrap_or_default();
        let result = if complete {
            OccurrenceReview::reviewed(actual, source_current, source_skip_reason, proposals)
        } else {
            OccurrenceReview::held(actual, "held_root_source_candidate_scope")
        };
        if by_occurrence.insert(actual.ordinal, result).is_some() {
            return Err(INVALID.into());
        }
    }
    if !proposals.is_empty() || by_occurrence.len() != roots.len() {
        return Err(INVALID.into());
    }
    Ok(RootReview {
        by_occurrence,
        maintenance: maintenance_rows,
        complete,
    })
}
