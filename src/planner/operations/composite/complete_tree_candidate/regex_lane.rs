//! Exact original Pi custom regex source candidate and known replacement
//! intent. Replacement and ordinary groups coexist; the target archive
//! and runnable replacement workflow are not established here.
use super::super::{
    INVALID, Policy, Profile, Scope, SourceContext, age, branch_scope, candidate_groups,
    complete_tree_source::Entry, condition, coverage, groups, intent, ranges, release_metadata,
};
use super::{OccurrenceReview, Proposal, SourceBranch};
use crate::{Dependency, planner::time::Age};
use semver::Version;

pub(super) struct RegexPolicy {
    policy: Policy,
}
impl RegexPolicy {
    pub(super) fn new(profile: &Profile) -> Result<Self, String> {
        Ok(Self {
            policy: Policy::new(profile, Scope::SeparateBuckets)?,
        })
    }
}
struct Candidate {
    rank: Version,
    label: String,
    kind: &'static str,
    pending: bool,
    branch: SourceBranch,
}
fn policy_facts(
    policy: &Policy,
    row: &Entry,
    dep: &Dependency,
    source: &SourceContext,
    kind: &'static str,
    target: &Version,
) -> Result<Option<(SourceBranch, u64)>, String> {
    let cover =
        policy
            .catalog
            .evaluate_occurrence(dep, &row.name, None, Some(kind), source.source())?;
    if !cover.known_jactionlint_replacement()
        || !release_metadata::source_default_values(&cover, ranges::Strategy::Auto)
        || cover.effective.contains_key("versioning")
    {
        return Ok(None);
    }
    let merge = groups::merge_policy(&policy.review, &policy.group, dep, &row.name, None, kind)?;
    if intent::Flags::from_coverage(merge, &cover).is_none() {
        return Ok(None);
    }
    let mut group = candidate_groups::assign_occurrence(
        &policy.base,
        &policy.review.settings,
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
        || group.name.is_none() && !policy.catalog.known_absent_group_identity(&cover)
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
    let facts = if kind == "replacement" {
        if group.name.is_some() || group.slug.is_some() {
            return Ok(None);
        }
        SourceBranch {
            name: "renovate/jdx-jactionlint-replacement".into(),
            group_name: None,
            group_slug: None,
            automerge: merge.automerge,
            platform_automerge: merge.platform_automerge,
            automerge_type: merge.automerge_type,
            minimum_group_size: 1,
        }
    } else {
        let bucket = if kind == "major" {
            branch_scope::BranchBucket::Major
        } else {
            branch_scope::BranchBucket::NonMajor
        };
        let Some(branch) = branch_scope::render(
            bucket,
            // This lane admits exactly jdx/jactionlint; the pinned source
            // sanitizes that repository slash to a hyphen. Never extend
            // the generic npm-name canonicalizer for other identities.
            "jdx-jactionlint",
            group.name.as_deref(),
            group.slug.as_deref(),
            target.major,
        ) else {
            return Ok(None);
        };
        SourceBranch {
            name: branch.branch_name,
            group_name: branch.candidate_group_name,
            group_slug: branch.source_group_slug,
            automerge: merge.automerge,
            platform_automerge: merge.platform_automerge,
            automerge_type: merge.automerge_type,
            minimum_group_size: 1,
        }
    };
    let mut age = age::Decision::new("custom.regex", "github-releases", None, kind);
    age.apply_named(age::validated(&policy.review)?, dep, &row.name)?;
    let check = |k: &str, s: u64| {
        cover.effective.get(k).is_none_or(|v| {
            if v.is_null() {
                s == 0
            } else {
                serde_json::from_value::<Age>(v.clone()).is_ok_and(|a| a.0 == s)
            }
        })
    };
    if !check("minimumReleaseAge", age.age_seconds)
        || !check("minimumReleaseAgeBuffer", age.buffer_seconds)
        || cover
            .effective
            .get("internalChecksFilter")
            .is_some_and(|v| v.as_str() != Some("strict"))
    {
        return Ok(None);
    }
    Ok(Some((facts, age.effective_seconds)))
}
pub(super) fn review(
    policy: &RegexPolicy,
    row: &Entry,
    source: &SourceContext,
    response: &release_metadata::Response,
    now: u64,
) -> Result<OccurrenceReview, String> {
    if row.manager != "regex"
        || row.file != ".github/workflows/workflow-lint.yml"
        || row.name != "jdx/jactionlint"
        || row.package_name != row.name
        || row.datasource != "github-releases"
        || row.dep_type.is_some()
        || row.current_value.as_deref() != Some("v2.3.0")
        || row
            .replace_string
            .as_deref()
            .is_none_or(|text| !text.contains("JACTIONLINT_VERSION: v2.3.0"))
    {
        return Err(INVALID.into());
    }
    let held = |reason| Ok(OccurrenceReview::held(row, reason));
    if source.url() != Some("https://github.com/jdx/jactionlint") {
        return held("held_regex_source_identity");
    }
    let release_metadata::Response::Observed {
        latest: release_metadata::Latest::ObservedAbsent,
        raw_releases,
        ..
    } = response
    else {
        return held("held_regex_release_metadata");
    };
    let current_label = "v2.3.0";
    let current = release_metadata::node_rank(current_label).ok_or(INVALID)?;
    let Some(current_row) = raw_releases.iter().find(|r| r.version == current_label) else {
        return held("held_regex_current_not_observed");
    };
    let dep = Dependency {
        manager: "custom.regex".into(),
        datasource: "github-releases".into(),
        file: row.file.clone(),
        name: row.name.clone(),
        current: current_label.into(),
    };
    for context in [coverage::Source::Observed(None), source.source()] {
        let cover = policy
            .policy
            .catalog
            .evaluate_occurrence(&dep, &row.name, None, None, context)?;
        if !cover.known_jactionlint_replacement()
            || !release_metadata::source_default_values(&cover, ranges::Strategy::Auto)
            || cover.effective.contains_key("versioning")
        {
            return held("held_regex_ordered_replacement_rule");
        }
    }
    let mut nonmajor = vec![];
    let mut major = vec![];
    for raw in raw_releases {
        let Some(rank) = release_metadata::node_rank(&raw.version) else {
            return held("held_regex_release_label");
        };
        if !rank.pre.is_empty() {
            return held("held_regex_unsupported_prerelease_versioning");
        }
        if !release_metadata::stable_exact_admitted(&current, &rank, current_row, raw) {
            continue;
        }
        let kind = if current.major != rank.major {
            "major"
        } else if current.minor != rank.minor {
            "minor"
        } else {
            "patch"
        };
        let Some((branch, effective_age)) =
            policy_facts(&policy.policy, row, &dep, source, kind, &rank)?
        else {
            return held("held_regex_ordinary_candidate_policy");
        };
        let candidate = Candidate {
            rank,
            label: raw.version.clone(),
            kind,
            pending: condition::age_pending(now, raw.published, effective_age),
            branch,
        };
        if kind == "major" {
            major.push(candidate);
        } else {
            nonmajor.push(candidate);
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
        let candidate = &candidates[chosen];
        let mut p = Proposal::for_occurrence(
            row,
            source,
            Some(current_label.into()),
            candidate.kind,
            candidate.branch.clone(),
        );
        p.bucket = Some(bucket);
        p.release = Some(candidate.label.clone());
        p.value = Some(candidate.label.clone());
        p.pending = winner_pending;
        p.pending_versions = alternatives
            .into_iter()
            .map(|index| candidates[index].label.clone())
            .collect();
        proposals.push(p);
    }
    // In the exact raw preset, rule 648 template changes jactionlint to
    // arbitre and retains the v-prefixed explicit replacementVersion.
    // Source generates the intent even absent a target response, so no
    // fake target release/registry claim or executable mutation here.
    let replacement = release_metadata::node_rank("v3.0.0").ok_or(INVALID)?;
    let Some((facts, _)) = policy_facts(
        &policy.policy,
        row,
        &dep,
        source,
        "replacement",
        &replacement,
    )?
    else {
        return held("held_regex_replacement_candidate_policy");
    };
    let mut p = Proposal::for_occurrence(
        row,
        source,
        Some(current_label.into()),
        "replacement",
        facts,
    );
    p.new_name = Some(row.name.replace("jactionlint", "arbitre"));
    p.value = Some(format!("v{replacement}"));
    proposals.push(p);
    Ok(OccurrenceReview::reviewed(
        row,
        Some(current_label.into()),
        None,
        proposals,
    ))
}
