//! Exact source nodenv candidate lane over the shared raw Node response.
//! The actual .node-version literal is not an observed installed runtime.
use super::super::{
    INVALID, Policy, Profile, Scope, SourceContext, age, branch_scope, candidate_groups,
    complete_tree_source::Entry, condition, coverage, groups, intent, ranges, release_metadata,
    stable,
};
use super::{OccurrenceReview, Proposal, SourceBranch};
use crate::{Dependency, planner::time::Age};
use semver::Version;

pub(super) struct NodenvPolicy {
    policy: Policy,
    strategy: ranges::Strategy,
}
impl NodenvPolicy {
    pub(super) fn new(profile: &Profile) -> Result<Self, String> {
        let policy = Policy::new(profile, Scope::SeparateBuckets)?;
        let strategy = policy
            .review
            .settings
            .range_strategy
            .map_or(ranges::Strategy::Auto, ranges::Strategy::from);
        if !matches!(strategy, ranges::Strategy::Auto | ranges::Strategy::Bump) {
            return Err(INVALID.into());
        }
        Ok(Self { policy, strategy })
    }
}
struct Candidate {
    rank: Version,
    label: String,
    kind: &'static str,
    pending: bool,
    branch: SourceBranch,
}
fn branch_fact(
    policy: &NodenvPolicy,
    row: &Entry,
    dep: &Dependency,
    source: &SourceContext,
    kind: &'static str,
    target: &Version,
) -> Result<Option<(SourceBranch, u64)>, String> {
    let p = &policy.policy;
    let cover = p
        .catalog
        .evaluate_occurrence(dep, &row.name, None, Some(kind), source.source())?;
    if !release_metadata::source_defaults(&cover, policy.strategy)
        || cover.effective.contains_key("versioning")
    {
        return Ok(None);
    }
    let mut age = age::Decision::new("nodenv", "node-version", None, kind);
    age.apply_named(age::validated(&p.review)?, dep, &row.name)?;
    let checked_age = |key: &str, value: u64| {
        cover.effective.get(key).is_none_or(|v| {
            if v.is_null() {
                value == 0
            } else {
                serde_json::from_value::<Age>(v.clone()).is_ok_and(|a| a.0 == value)
            }
        })
    };
    if !checked_age("minimumReleaseAge", age.age_seconds)
        || !checked_age("minimumReleaseAgeBuffer", age.buffer_seconds)
        || cover
            .effective
            .get("internalChecksFilter")
            .is_some_and(|v| v.as_str() != Some("strict"))
    {
        return Ok(None);
    }
    let flags = groups::merge_policy(&p.review, &p.group, dep, &row.name, None, kind)?;
    if intent::Flags::from_coverage(flags, &cover).is_none() {
        return Ok(None);
    }
    let mut group = candidate_groups::assign_occurrence(
        &p.base,
        &p.review.settings,
        dep,
        &row.name,
        None,
        kind,
        source.url(),
    )?;
    if cover
        .effective
        .get("groupName")
        .is_some_and(|v| v.as_str() != group.name.as_deref())
        || cover
            .effective
            .get("groupSlug")
            .is_some_and(|v| v.as_str() != group.slug.as_deref())
        || group.name.is_none() && !p.catalog.known_absent_group_identity(&cover)
    {
        return Ok(None);
    }
    if group.name.is_some() && group.slug.is_none() {
        group.slug = group
            .name
            .as_deref()
            .and_then(crate::planner::group::simple_slug);
        if group.slug.is_none() {
            return Ok(None);
        }
    }
    let bucket = if kind == "major" {
        branch_scope::BranchBucket::Major
    } else {
        branch_scope::BranchBucket::NonMajor
    };
    let Some(branch) = branch_scope::render(
        bucket,
        &row.name,
        group.name.as_deref(),
        group.slug.as_deref(),
        target.major,
    ) else {
        return Ok(None);
    };
    Ok(Some((
        SourceBranch {
            name: branch.branch_name,
            group_name: branch.candidate_group_name,
            group_slug: branch.source_group_slug,
            automerge: flags.automerge,
            platform_automerge: flags.platform_automerge,
            automerge_type: flags.automerge_type,
            minimum_group_size: 1,
        },
        age.effective_seconds,
    )))
}
pub(super) fn review(
    policy: &NodenvPolicy,
    row: &Entry,
    source: &SourceContext,
    response: &release_metadata::Response,
    now: u64,
) -> Result<OccurrenceReview, String> {
    if row.manager != "nodenv"
        || row.file != ".node-version"
        || row.name != "node"
        || row.package_name != "node"
        || row.datasource != "node-version"
        || row.dep_type.is_some()
        || row.current_digest.is_some()
    {
        return Err(INVALID.into());
    }
    let held = |reason| Ok(OccurrenceReview::held(row, reason));
    let Some(current_literal) = row.current_value.as_deref() else {
        return Err(INVALID.into());
    };
    let current = stable(current_literal).ok_or(INVALID)?;
    let current_label = format!("v{current}");
    if source.url() != Some("https://github.com/nodejs/node") {
        return held("held_nodenv_source_identity");
    }
    let release_metadata::Response::Observed {
        latest: release_metadata::Latest::ObservedAbsent,
        raw_releases,
        ..
    } = response
    else {
        return held("held_nodenv_metadata");
    };
    if raw_releases.is_empty()
        || raw_releases
            .iter()
            .any(|r| r.source_stable.is_none() || r.deprecated.is_some())
    {
        return held("held_nodenv_metadata");
    }
    let Some(current_row) = raw_releases.iter().find(|r| r.version == current_label) else {
        return held("held_nodenv_current_not_observed");
    };
    let dep = Dependency {
        manager: "nodenv".into(),
        datasource: "node-version".into(),
        file: row.file.clone(),
        name: row.name.clone(),
        current: current_literal.into(),
    };
    let pre = policy.policy.catalog.evaluate_occurrence(
        &dep,
        &row.name,
        None,
        None,
        coverage::Source::Observed(None),
    )?;
    let post =
        policy
            .policy
            .catalog
            .evaluate_occurrence(&dep, &row.name, None, None, source.source())?;
    if !release_metadata::source_defaults(&pre, policy.strategy)
        || !release_metadata::source_defaults(&post, policy.strategy)
        || pre.effective.contains_key("versioning")
        || post.effective.contains_key("versioning")
    {
        return held("held_nodenv_pre_lookup_policy");
    }
    let mut nonmajor = vec![];
    let mut major = vec![];
    for raw in raw_releases {
        let Some(rank) = release_metadata::node_rank(&raw.version) else {
            return held("held_nodenv_release_label");
        };
        if !release_metadata::node_exact_admitted(&current, &rank, current_row, raw, now) {
            continue;
        }
        let kind = if current.major != rank.major {
            "major"
        } else if current.minor != rank.minor {
            "minor"
        } else {
            "patch"
        };
        let Some((branch, effective_age)) = branch_fact(policy, row, &dep, source, kind, &rank)?
        else {
            return held("held_nodenv_candidate_policy");
        };
        let pending = condition::age_pending(now, raw.published, effective_age);
        let entry = Candidate {
            rank,
            label: raw.version.clone(),
            kind,
            pending,
            branch,
        };
        if kind == "major" {
            major.push(entry);
        } else {
            nonmajor.push(entry);
        }
    }
    let mut proposals = vec![];
    for (bucket, mut candidates) in [("non-major", nonmajor), ("major", major)] {
        candidates.sort_by(|a, b| a.rank.cmp(&b.rank));
        let pending = candidates.iter().map(|c| c.pending).collect::<Vec<_>>();
        let Some((chosen, winner_pending, alternatives)) =
            release_metadata::package_manager::source_bucket_selection(&pending)
        else {
            continue;
        };
        let target = &candidates[chosen];
        let mut p = Proposal::for_occurrence(
            row,
            source,
            Some(current_label.clone()),
            target.kind,
            target.branch.clone(),
        );
        p.bucket = Some(bucket);
        p.release = Some(target.label.clone());
        p.value = Some(target.rank.to_string());
        p.pending = winner_pending;
        p.pending_versions = alternatives
            .into_iter()
            .map(|i| candidates[i].label.clone())
            .collect();
        proposals.push(p);
    }
    Ok(OccurrenceReview::reviewed(
        row,
        Some(current_label),
        None,
        proposals,
    ))
}
