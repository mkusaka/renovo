//! Exact original npm literal replacement applicability. Keep source lookup
//! proposal, destination/branch identity, ordinary co-occurrence and actual
//! artifact/operator authority separate. No release lookup, manifest edit,
//! lock refresh or provider action is performed.
mod condition;
use super::{
    Catalog, INVALID, MAX_DECLARATIONS, MAX_SECONDS, Origin, Profile, ReviewBasis, SourceContext,
    branch_scope, checked_with, fingerprint, groups, prefix, ranges, stable,
};
use crate::{
    Dependency,
    lockfile::Strict,
    planner::{
        operations::replacements::full_profile::{self, FullCatalog, Selection},
        validate_source,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    profile: Profile,
    observed: Observed,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    origin: Origin,
    now: u64,
    declarations: Vec<Observation>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    dep_type: String,
    dep_name: String,
    current_version: String,
    source: SourceContext,
}

impl Observed {
    fn normalize(&mut self) -> Result<(), String> {
        if self.now > MAX_SECONDS || self.declarations.len() > MAX_DECLARATIONS {
            return Err(INVALID.into());
        }
        for row in &self.declarations {
            if !matches!(
                row.dep_type.as_str(),
                "dependencies" | "devDependencies" | "packageManager"
            ) || row.dep_name.len() > 214
                || stable(&row.current_version).is_none()
            {
                return Err(INVALID.into());
            }
            if let Some(url) = row.source.url() {
                validate_source(url)?;
            }
        }
        self.declarations
            .sort_by(|a, b| (&a.dep_type, &a.dep_name).cmp(&(&b.dep_type, &b.dep_name)));
        if self.declarations.windows(2).any(|pair| {
            (&pair[0].dep_type, &pair[0].dep_name) == (&pair[1].dep_type, &pair[1].dep_name)
        }) {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct Entry {
    dep_type: &'static str,
    dep_name: String,
    package_name: String,
    current: String,
    alias: bool,
}

impl Entry {
    fn in_scope(&self) -> bool {
        matches!(
            self.dep_type,
            "dependencies" | "devDependencies" | "packageManager"
        )
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    OutsideOrdinaryCurrentScope,
    HeldAliasedGraph,
    HeldMissingObservation,
    HeldUnobservedSource,
    NoPinnedReplacement,
    PinnedReplacementReviewed,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Hold {
    SameOldDeclarationOrdinaryConflict,
    ExistingDestination,
    MultipleOldDeclarationsShareDestination,
    VersionUnspecified,
    UnsupportedDeclaredValue,
    UnreviewedBranchIdentity,
    ReplacementBranchNameCollision,
    PackageManagerReplacementNotReviewed,
    IncompleteReviewedScope,
}

#[derive(Debug, Serialize)]
struct Proposal {
    selection: Selection,
    configured_range_strategy: ranges::Strategy,
    effective_range_strategy: ranges::Strategy,
    source_approach: &'static str,
    declared_value: Option<String>,
    source_lookup_proposal: Option<bool>,
    destination_already_present: bool,
    source_visible_after_destination_check: Option<bool>,
    bounded_source_branch_name: Option<String>,
    destination_shared_by_multiple_old_declarations: bool,
    ordinary_eligibility_not_evaluated: bool,
    source_ordinary_can_coexist: bool,
    actual_target_metadata_verified: bool,
    full_source_lookup_reachability_verified: bool,
    authorization_holds: Vec<Hold>,
    executable: bool,
}

#[derive(Debug, Serialize)]
struct Row {
    entry: Entry,
    actual_locked_version: Option<String>,
    source_status: &'static str,
    source_url: Option<String>,
    source_sha256: Option<String>,
    status: Status,
    possible_literal_full_rule_indices: Vec<usize>,
    replacement: Option<Proposal>,
    native_authorized: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    observation_sha256: String,
    origin: Origin,
    now: u64,
    scope: &'static str,
    finite_pinned_rule_scope_complete: bool,
    finite_source_literal_proposal_scope_complete: bool,
    old_lock_graph_checked: bool,
    alias_graph_hold: bool,
    literal_replacement_catalog_sha256: &'static str,
    actual_datasource_replacement_metadata_verified: bool,
    ordinary_selection_verified: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    artifact_complete: bool,
    executable: bool,
    outside_engine_keys: Vec<String>,
    declarations: Vec<Row>,
}

fn manifest_entries(profile: &Profile, manifest: &Value) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    ranges::visit(&profile.manifest, |section, name, package, current| {
        let alias = section != "packageManager"
            && manifest[section][name]
                .as_str()
                .is_some_and(|raw| raw.starts_with("npm:"));
        entries.push(Entry {
            dep_type: section,
            dep_name: name.into(),
            package_name: package.into(),
            current: current.into(),
            alias,
        });
        Ok(())
    })?;
    if entries.len() > MAX_DECLARATIONS {
        return Err(INVALID.into());
    }
    Ok(entries)
}

fn proposal(
    policy: &super::super::Review,
    explicit: &[bool],
    catalog: &Catalog,
    entry: &Entry,
    observed: &Observation,
    selection: Selection,
    destination_already_present: bool,
) -> Result<Proposal, String> {
    let dep = Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        file: "package.json".into(),
        name: entry.package_name.clone(),
        current: entry.current.clone(),
    };
    let (configured, effective) =
        ranges::decision(policy, explicit, &dep, &entry.dep_name, entry.dep_type)?;
    let declared =
        full_profile::declared_value(&entry.current, selection.version.as_deref(), effective);
    let proposed = declared.as_ref().map(|value| {
        condition::lookup_proposes(
            selection.name == entry.package_name,
            value == &entry.current,
        )
    });
    let visible = proposed
        .map(|yes| condition::visible_after_destination_check(yes, destination_already_present));
    let coverage = catalog.evaluate(
        &dep,
        &entry.dep_name,
        entry.dep_type,
        "replacement",
        observed.source.source(),
    )?;
    let branch_name = if visible == Some(true)
        && catalog.branch_defaults_only()
        && catalog.known_absent_group_identity(&coverage)
    {
        branch_scope::replacement_branch(&entry.dep_name)
    } else {
        None
    };
    let mut holds = vec![Hold::SameOldDeclarationOrdinaryConflict];
    if destination_already_present {
        holds.push(Hold::ExistingDestination);
    }
    if selection.version.is_none() {
        holds.push(Hold::VersionUnspecified);
    }
    if declared.is_none() {
        holds.push(Hold::UnsupportedDeclaredValue);
    }
    if visible == Some(true) && branch_name.is_none() {
        holds.push(Hold::UnreviewedBranchIdentity);
    }
    if entry.dep_type == "packageManager" {
        holds.push(Hold::PackageManagerReplacementNotReviewed);
    }
    Ok(Proposal {
        selection,
        configured_range_strategy: configured,
        effective_range_strategy: effective,
        source_approach: "replace",
        declared_value: declared,
        source_lookup_proposal: proposed,
        destination_already_present,
        source_visible_after_destination_check: visible,
        bounded_source_branch_name: branch_name,
        destination_shared_by_multiple_old_declarations: false,
        ordinary_eligibility_not_evaluated: true,
        source_ordinary_can_coexist: true,
        actual_target_metadata_verified: false,
        full_source_lookup_reachability_verified: false,
        authorization_holds: holds,
        executable: false,
    })
}

pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1 || request.observed.basis != profile.basis {
        return Err(INVALID.into());
    }
    request.observed.normalize()?;
    profile.validate_basis()?;
    if super::coverage::original_lock_path(&profile.basis.config_sha256)
        != Some(profile.basis.lock_path.as_str())
    {
        return Err(INVALID.into());
    }
    let catalog_rows = Catalog::verified_rows(&profile.config, &profile.rules)?;
    let literal = FullCatalog::parse_verified(&catalog_rows)?;
    let (review, explicit) = checked_with(&profile.config, |root| {
        groups::capture(root)?;
        ranges::capture(root)
    })
    .ok_or(INVALID)?;
    let Strict(manifest) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    let entries = manifest_entries(profile, &manifest)?;
    let aliases = entries.iter().any(|entry| entry.alias);
    // The old bounded graph verifier does not establish aliased importer
    // roots. Show a structural hold before claiming a locked identity for
    // ANY declaration, including a sibling destination. Never fake a lock.
    let lock = if aliases {
        None
    } else {
        Some(profile.lock_index()?)
    };
    let observed = &request.observed;
    let mut wanted: BTreeMap<_, _> = observed
        .declarations
        .iter()
        .map(|row| ((row.dep_type.clone(), row.dep_name.clone()), row))
        .collect();
    let siblings: Vec<_> = entries
        .iter()
        .map(|entry| {
            (
                entry.dep_type,
                entry.dep_name.clone(),
                entry.package_name.clone(),
            )
        })
        .collect();
    let mut result = Vec::new();
    let mut scope_complete = !aliases;
    let mut compiled_coverage = None;
    for entry in entries {
        let observation = wanted.remove(&(entry.dep_type.to_owned(), entry.dep_name.clone()));
        let mut row = Row {
            entry,
            actual_locked_version: None,
            source_status: "not_reviewed",
            source_url: None,
            source_sha256: None,
            status: Status::OutsideOrdinaryCurrentScope,
            possible_literal_full_rule_indices: Vec::new(),
            replacement: None,
            native_authorized: false,
        };
        if !row.entry.in_scope() {
            if observation.is_some() {
                return Err(INVALID.into());
            }
            result.push(row);
            continue;
        }
        let Some(lock) = &lock else {
            row.status = Status::HeldAliasedGraph;
            result.push(row);
            continue;
        };
        let (op, bare) = prefix(&row.entry.current);
        let locked = if row.entry.dep_type == "packageManager" || op.is_empty() {
            stable(bare).map(|_| bare)
        } else {
            lock.label(&row.entry.dep_name, &row.entry.current)
        }
        .ok_or(INVALID)?;
        let version = stable(locked).ok_or(INVALID)?;
        row.actual_locked_version = Some(locked.into());
        let Some(observation) = observation else {
            row.status = Status::HeldMissingObservation;
            scope_complete = false;
            result.push(row);
            continue;
        };
        if observation.current_version != locked {
            return Err(INVALID.into());
        }
        row.source_status = observation.source.status();
        row.source_url = observation.source.url().map(str::to_owned);
        row.source_sha256 = Some(fingerprint(&observation.source)?);
        if matches!(&observation.source, SourceContext::Unobserved) {
            row.status = Status::HeldUnobservedSource;
            scope_complete = false;
            result.push(row);
            continue;
        }
        row.possible_literal_full_rule_indices =
            literal.possible_full_indices(&row.entry.package_name);
        let Some(selection) = literal.lookup(&row.entry.package_name, &row.entry.current, &version)
        else {
            row.status = Status::NoPinnedReplacement;
            result.push(row);
            continue;
        };
        let occupied = siblings.iter().any(|(section, name, package)| {
            (*section, name.as_str()) != (row.entry.dep_type, row.entry.dep_name.as_str())
                && (name == &selection.name || package == &selection.name)
        });
        // Compile full candidate matchers lazily only to review branch
        // grouping when a literal replacement is actually selected.
        if compiled_coverage.is_none() {
            compiled_coverage = Some(Catalog::compile_verified_rows(&catalog_rows)?);
        }
        let coverage = compiled_coverage.as_ref().ok_or(INVALID)?;
        row.replacement = Some(proposal(
            &review,
            &explicit,
            coverage,
            &row.entry,
            observation,
            selection,
            occupied,
        )?);
        row.status = Status::PinnedReplacementReviewed;
        result.push(row);
    }
    if !wanted.is_empty() {
        return Err(INVALID.into());
    }
    let mut destinations = BTreeMap::<String, usize>::new();
    let mut branches = BTreeMap::<String, usize>::new();
    for row in &result {
        if let Some(p) = &row.replacement {
            if p.source_lookup_proposal == Some(true) {
                *destinations.entry(p.selection.name.clone()).or_default() += 1;
            }
            if let Some(name) = &p.bounded_source_branch_name {
                *branches.entry(name.clone()).or_default() += 1;
            }
        }
    }
    let mut proposals_complete = scope_complete;
    for row in &mut result {
        if let Some(p) = &mut row.replacement {
            if condition::shared_destination(
                destinations.get(&p.selection.name).copied().unwrap_or(0),
            ) {
                p.destination_shared_by_multiple_old_declarations = true;
                p.authorization_holds
                    .push(Hold::MultipleOldDeclarationsShareDestination);
            }
            if p.bounded_source_branch_name.as_ref().is_some_and(|name| {
                condition::shared_destination(branches.get(name).copied().unwrap_or(0))
            }) {
                p.bounded_source_branch_name = None;
                p.authorization_holds
                    .push(Hold::ReplacementBranchNameCollision);
            }
            if !scope_complete {
                p.authorization_holds.push(Hold::IncompleteReviewedScope);
            }
            if p.source_lookup_proposal.is_none()
                || p.source_visible_after_destination_check == Some(true)
                    && p.bounded_source_branch_name.is_none()
            {
                proposals_complete = false;
            }
        }
    }
    let outside_engine_keys = manifest
        .get("engines")
        .and_then(Value::as_object)
        .map(|engines| engines.keys().cloned().collect())
        .unwrap_or_default();
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        observation_sha256: fingerprint(observed)?,
        origin: observed.origin,
        now: observed.now,
        scope: "pinned_literal_replacement_stage",
        finite_pinned_rule_scope_complete: scope_complete,
        finite_source_literal_proposal_scope_complete: proposals_complete,
        old_lock_graph_checked: lock.is_some(),
        alias_graph_hold: aliases,
        literal_replacement_catalog_sha256: literal.catalog_sha256(),
        actual_datasource_replacement_metadata_verified: false,
        ordinary_selection_verified: false,
        full_config_supported: false,
        full_repository_plan: false,
        artifact_complete: false,
        executable: false,
        outside_engine_keys,
        declarations: result,
    })
}
