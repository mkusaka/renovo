//! Occurrence-aware original complete-tree Actions source review.
//! No workflow rewrite, remote registry, digest grant or provider execution.
use super::{
    Catalog, INVALID, MAX_RELEASES, MAX_SECONDS, Profile, SourceContext, action_stage, age,
    checked_with,
    complete_tree_candidate::{OccurrenceReview, Proposal, SourceBranch},
    complete_tree_source::Entry,
    groups, intent,
    joint_source::{ActionRelease, ActionResponse},
    stable,
};
use crate::{
    Dependency,
    planner::{RangeStrategy, Versioning, time::Age},
};
use semver::Version;
use serde_json::Value;

pub(super) struct ActionPolicy {
    review: super::super::Review,
    local: groups::Local,
    catalog: Catalog,
    pi: bool,
}
impl ActionPolicy {
    /// Compile the exact profile policy once, then evaluate actual paths and
    /// occurrences without reparsing the 793/796-rule source catalog.
    pub(super) fn new(profile: &Profile) -> Result<Self, String> {
        profile.validate_basis()?;
        let catalog = Catalog::parse(&profile.config, &profile.rules)?;
        let (review, local) = checked_with(&profile.config, groups::capture).ok_or(INVALID)?;
        let cfg = &review.settings;
        if !catalog.bucket_defaults_only()
            || !catalog.branch_defaults_only()
            || !cfg.separate_major_minor.unwrap_or(true)
            || cfg.separate_minor_patch.unwrap_or(false)
            || cfg.separate_multiple_minor.unwrap_or(false)
            || cfg.separate_multiple_major.unwrap_or(false)
        {
            return Err(INVALID.into());
        }
        age::validated(&review)?;
        let pi = match super::coverage::original_lock_path(&profile.basis.config_sha256) {
            Some("pnpm-lock.yaml") if profile.basis.lock_path == "pnpm-lock.yaml" => true,
            Some("yarn.lock") if profile.basis.lock_path == "yarn.lock" => false,
            _ => return Err(INVALID.into()),
        };
        Ok(Self {
            review,
            local,
            catalog,
            pi,
        })
    }
}

pub(super) fn review_action(
    policy: &ActionPolicy,
    row: &Entry,
    source: &SourceContext,
    response: &ActionResponse,
    now: u64,
) -> Result<OccurrenceReview, String> {
    if row.manager != "github-actions"
        || row.dep_type != Some("action")
        || row.datasource != "github-tags"
        || row.package_name != row.name
        || row.extraction_skip.is_some()
        || !row.lookup_eligible
        || row.native_literal_offset.is_none()
        || row.file_replace_position.is_some()
        || row.executable
        || row.versioning.as_deref() != Some("github-actions")
        || now > MAX_SECONDS
    {
        return Err(INVALID.into());
    }
    if row.replace_string.is_none()
        || source.url() != Some(format!("https://github.com/{}", row.name).as_str())
    {
        return Ok(OccurrenceReview::held(row, "held_action_source_identity"));
    }
    let ActionResponse::Observed {
        observed_at,
        raw_releases,
    } = response
    else {
        return Ok(OccurrenceReview::held(
            row,
            "held_unobserved_action_response",
        ));
    };
    // The coordinator owns the same-basis maximum-age and shared key gates.
    // Never let unsupported raw input accidentally convert into a proposal.
    if *observed_at > now || raw_releases.len() > MAX_RELEASES {
        return Err(INVALID.into());
    }
    if policy.pi {
        if !matches!(
            row.file.as_str(),
            ".github/workflows/ci.yml"
                | ".github/workflows/publish.yml"
                | ".github/workflows/workflow-lint.yml"
        ) || !matches!(
            row.name.as_str(),
            "actions/checkout"
                | "pnpm/action-setup"
                | "actions/setup-node"
                | "zizmorcore/zizmor-action"
        ) {
            return Ok(OccurrenceReview::held(
                row,
                "held_unknown_action_occurrence",
            ));
        }
        return action_stage::review_pinned_occurrence(
            &policy.review,
            &policy.local,
            &policy.catalog,
            row,
            source,
            raw_releases,
            now,
        );
    }
    if row.file != ".github/workflows/build.yml"
        || row.ordinal != 0
        || row.name != "actions/checkout"
        || row.current_value.as_deref() != Some("v1")
        || row.current_digest.is_some()
    {
        return Ok(OccurrenceReview::held(
            row,
            "held_unknown_floating_action_occurrence",
        ));
    }
    floating_checkout(policy, row, source, raw_releases, now)
}

struct FloatingFacts {
    branch: SourceBranch,
    age: u64,
}
fn floating_facts(
    policy: &ActionPolicy,
    dep: &Dependency,
    source: &SourceContext,
    kind: &'static str,
    major: Option<u64>,
) -> Result<Option<FloatingFacts>, String> {
    let cover = policy
        .catalog
        .evaluate(dep, &dep.name, "action", kind, source.source())?;
    let cfg = age::validated(&policy.review)?;
    let mut age = age::Decision::new("github-actions", "github-tags", Some("action"), kind);
    age.apply_named(cfg, dep, &dep.name)?;
    let merge = groups::merge_policy(
        &policy.review,
        &policy.local,
        dep,
        &dep.name,
        Some("action"),
        kind,
    )?;
    let automerge = merge.automerge;
    let platform_automerge = merge.platform_automerge;
    let automerge_type = merge.automerge_type;
    let supported_flags = intent::Flags::from_coverage(merge, &cover).is_some();
    let native = cfg.policy(
        dep,
        kind,
        Some(&Version::new(1, 0, 0)),
        source.url(),
        Some("action"),
    );
    let checked_age = |key: &str, expected: u64| {
        cover.effective.get(key).is_none_or(|v| {
            if v.is_null() {
                expected == 0
            } else {
                serde_json::from_value::<Age>(v.clone()).is_ok_and(|value| value.0 == expected)
            }
        })
    };
    if !cover.candidate_complete
        || !supported_flags
        || !policy.catalog.known_absent_group_identity(&cover)
        || !native.enabled
        || native.minimum != 1
        || native.allowed.is_some()
        || !matches!(native.range_strategy, Some(RangeStrategy::Bump))
        || !matches!(
            cfg.versioning(dep, source.url(), Some("action")),
            Versioning::Semver | Versioning::GithubActions
        )
        || cover
            .effective
            .get("rangeStrategy")
            .is_some_and(|v| v.as_str() != Some("bump"))
        || cover
            .effective
            .get("enabled")
            .is_some_and(|v| v.as_bool() != Some(true))
        || cover
            .effective
            .get("internalChecksFilter")
            .is_some_and(|v| v.as_str() != Some("strict"))
        || !checked_age("minimumReleaseAge", age.age_seconds)
        || !checked_age("minimumReleaseAgeBuffer", age.buffer_seconds)
        || automerge
        || !platform_automerge
        || automerge_type != groups::MergeType::Pr
    {
        return Ok(None);
    }
    // The default pinDigest group is part of the pinned source option table,
    // applied before package rules. This exact profile has no overriding group.
    let (name, group_name, group_slug) = if kind == "pinDigest" {
        if cover.effective.get("pinDigests").and_then(Value::as_bool) != Some(true) {
            return Ok(None);
        }
        (
            "renovate/pin-dependencies".into(),
            Some("Pin Dependencies".into()),
            Some("pin-dependencies".into()),
        )
    } else {
        (
            format!("renovate/actions-checkout-{}.x", major.ok_or(INVALID)?),
            None,
            None,
        )
    };
    Ok(Some(FloatingFacts {
        branch: SourceBranch {
            name,
            group_name,
            group_slug,
            automerge,
            platform_automerge,
            automerge_type,
            minimum_group_size: 1,
        },
        age: age.effective_seconds,
    }))
}
fn valid_digest(value: &str) -> bool {
    value.len() == 40
        && value.bytes().any(|b| b != b'0')
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn floating_checkout(
    policy: &ActionPolicy,
    row: &Entry,
    source: &SourceContext,
    raw: &[ActionRelease],
    now: u64,
) -> Result<OccurrenceReview, String> {
    let dep = Dependency {
        manager: row.manager.into(),
        datasource: row.datasource.clone(),
        file: row.file.clone(),
        name: row.name.clone(),
        current: "v1".into(),
    };
    let mut tagged = Vec::with_capacity(raw.len());
    for r in raw {
        if !valid_digest(&r.digest) || r.published.is_some_and(|ts| ts > MAX_SECONDS) {
            return Err(INVALID.into());
        }
        let rank = if r.tag == "v1" {
            Version::new(1, 0, 0)
        } else {
            stable(r.tag.strip_prefix('v').ok_or(INVALID)?).ok_or(INVALID)?
        };
        tagged.push((rank, r));
    }
    tagged.sort_by(|a, b| a.0.cmp(&b.0));
    if tagged.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Ok(OccurrenceReview::held(
            row,
            "held_ambiguous_floating_tag_rank",
        ));
    }
    let Some((_, current)) = tagged.iter().find(|(_, r)| r.tag == "v1") else {
        return Ok(OccurrenceReview::held(
            row,
            "held_missing_current_action_tag",
        ));
    };
    let Some(pin) = floating_facts(policy, &dep, source, "pinDigest", None)? else {
        return Ok(OccurrenceReview::held(
            row,
            "held_unsupported_floating_action_policy",
        ));
    };
    // The actual source bump strategy chooses the existing v1 as lowest
    // matching tag. Same-major changes resolve back to the existing v1
    // literal; source suppresses that ordinary no-change proposal rather
    // than reducing precision. A different-major target has no shorter vN
    // root in this closed catalog and preserves the full observed tag.
    let candidates = tagged
        .iter()
        .filter(|(rank, _)| rank.major > 1 && rank.major - 1 <= 500)
        .collect::<Vec<_>>();
    let mut proposals = vec![];
    if !candidates.is_empty() {
        let Some(age_policy) =
            floating_facts(policy, &dep, source, "major", Some(candidates[0].0.major))?
        else {
            return Ok(OccurrenceReview::held(
                row,
                "held_unsupported_floating_action_policy",
            ));
        };
        let pending = candidates
            .iter()
            .map(|(_, r)| super::condition::age_pending(now, r.published, age_policy.age))
            .collect::<Vec<_>>();
        let (index, selected_pending) = action_stage::occurrence_bucket(&pending).ok_or(INVALID)?;
        let (target, r) = candidates[index];
        let mut branch = age_policy.branch;
        branch.name = format!("renovate/actions-checkout-{}.x", target.major);
        let mut p = Proposal::for_occurrence(row, source, Some("v1".into()), "major", branch);
        p.bucket = Some("major");
        p.release = Some(r.tag.clone());
        p.value = Some(r.tag.clone());
        p.digest = Some(r.digest.clone());
        p.pending = selected_pending;
        p.pending_versions = candidates
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                action_stage::occurrence_pending_alternative(
                    index,
                    selected_pending,
                    *i,
                    pending[*i],
                )
            })
            .map(|(_, (_, item))| item.tag.clone())
            .collect();
        proposals.push(p);
    }
    let mut p = Proposal::for_occurrence(row, source, Some("v1".into()), "pinDigest", pin.branch);
    p.value = Some("v1".into());
    p.digest = Some(current.digest.clone());
    p.pending = super::condition::age_pending(now, current.published, pin.age);
    proposals.push(p);
    Ok(OccurrenceReview::reviewed(
        row,
        Some("v1".into()),
        None,
        proposals,
    ))
}

/// Distinct Docker-backed action input observed in the fixed Pi workflow.
/// This is a source-candidate adapter only: source literal replacement for
/// the pinDigest case can fail and must remain a separate artifact hold.
pub(super) fn review_docker(
    policy: &ActionPolicy,
    row: &Entry,
    source: &SourceContext,
    response: &super::complete_tree_candidate::response::DockerResponse,
    now: u64,
) -> Result<OccurrenceReview, String> {
    use super::complete_tree_candidate::response::DockerResponse;
    use super::release_metadata::Latest;
    if !policy.pi
        || row.manager != "github-actions"
        || row.file != ".github/workflows/workflow-lint.yml"
        || row.ordinal != 8
        || row.dep_type != Some("uses-with")
        || row.datasource != "docker"
        || row.name != "ghcr.io/zizmorcore/zizmor"
        || row.package_name != row.name
        || row.current_value.as_deref() != Some("v1.30.0")
        || row.current_digest.is_some()
        || row.versioning.is_some()
        || row.native_literal_offset.is_none()
        || row.file_replace_position.is_some()
        || row.replace_string.is_some()
        || row.extraction_skip.is_some()
        || !row.lookup_eligible
        || row.executable
        || now > MAX_SECONDS
    {
        return Ok(OccurrenceReview::held(
            row,
            "held_unknown_docker_input_occurrence",
        ));
    }
    if source.url() != Some("https://github.com/zizmorcore/zizmor") {
        return Ok(OccurrenceReview::held(
            row,
            "held_docker_input_source_identity",
        ));
    }
    let DockerResponse::Observed {
        observed_at,
        latest,
        raw_releases,
    } = response
    else {
        return Ok(OccurrenceReview::held(
            row,
            "held_unobserved_docker_input_response",
        ));
    };
    if *observed_at > now || raw_releases.len() > MAX_RELEASES {
        return Err(INVALID.into());
    }
    // The exact observed source has no latest tag metadata. Other tag
    // policies, partial precision, suffix, prerelease and aliases hold.
    if !matches!(latest, Latest::ObservedAbsent) {
        return Ok(OccurrenceReview::held(
            row,
            "held_unreviewed_docker_latest_policy",
        ));
    }
    let current = Version::new(1, 30, 0);
    let mut tagged = Vec::with_capacity(raw_releases.len());
    for r in raw_releases {
        let Some(rank) = r.tag.strip_prefix('v').and_then(stable) else {
            return Ok(OccurrenceReview::held(row, "held_noncanonical_docker_tag"));
        };
        let digest = r.digest.strip_prefix("sha256:").ok_or(INVALID)?;
        if digest.len() != 64
            || !digest.bytes().any(|b| b != b'0')
            || !digest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || r.published.is_some_and(|ts| ts > MAX_SECONDS)
        {
            return Err(INVALID.into());
        }
        tagged.push((rank, r));
    }
    tagged.sort_by(|a, b| a.0.cmp(&b.0));
    if tagged.windows(2).any(|p| p[0].0 == p[1].0) {
        return Ok(OccurrenceReview::held(
            row,
            "held_ambiguous_docker_tag_rank",
        ));
    }
    let Some((_, current_tag)) = tagged.iter().find(|(_, r)| r.tag == "v1.30.0") else {
        return Ok(OccurrenceReview::held(
            row,
            "held_missing_current_docker_tag",
        ));
    };
    let dep = Dependency {
        manager: row.manager.into(),
        datasource: row.datasource.clone(),
        file: row.file.clone(),
        name: row.name.clone(),
        current: "v1.30.0".into(),
    };
    let mut facts = std::collections::BTreeMap::new();
    for kind in ["patch", "minor", "major", "pinDigest"] {
        let Some(fact) = docker_facts(policy, &dep, source, kind, &current)? else {
            return Ok(OccurrenceReview::held(
                row,
                "held_unsupported_docker_input_policy",
            ));
        };
        facts.insert(kind, fact);
    }
    let mut proposals = vec![];
    for major in [false, true] {
        let candidates = tagged
            .iter()
            .filter(|(r, _)| {
                r > &current
                    && r.major - current.major <= 500
                    && (r.major != current.major) == major
            })
            .collect::<Vec<_>>();
        let kind_of = |r: &Version| {
            if r.major != current.major {
                "major"
            } else if r.minor != current.minor {
                "minor"
            } else {
                "patch"
            }
        };
        let pending = candidates
            .iter()
            .map(|(rank, r)| {
                super::condition::age_pending(now, r.published, facts[kind_of(rank)].age)
            })
            .collect::<Vec<_>>();
        let Some((index, selected_pending)) = action_stage::occurrence_bucket(&pending) else {
            continue;
        };
        let (target, r) = candidates[index];
        let kind = kind_of(target);
        let mut branch = facts[kind].branch.clone();
        if major {
            branch.name = format!("renovate/ghcr.io-zizmorcore-zizmor-{}.x", target.major);
        }
        let mut p = Proposal::for_occurrence(row, source, Some("v1.30.0".into()), kind, branch);
        p.bucket = Some(if major { "major" } else { "non-major" });
        p.release = Some(r.tag.clone());
        p.value = Some(r.tag.clone());
        p.digest = Some(r.digest.clone());
        p.pending = selected_pending;
        p.pending_versions = candidates
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                action_stage::occurrence_pending_alternative(
                    index,
                    selected_pending,
                    *i,
                    pending[*i],
                )
            })
            .map(|(_, (_, r))| r.tag.clone())
            .collect();
        proposals.push(p);
    }
    let pin = &facts["pinDigest"];
    let mut p = Proposal::for_occurrence(
        row,
        source,
        Some("v1.30.0".into()),
        "pinDigest",
        pin.branch.clone(),
    );
    p.value = Some("v1.30.0".into());
    p.digest = Some(current_tag.digest.clone());
    p.pending = super::condition::age_pending(now, current_tag.published, pin.age);
    proposals.push(p);
    Ok(OccurrenceReview::reviewed(
        row,
        Some("v1.30.0".into()),
        None,
        proposals,
    ))
}

fn docker_facts(
    policy: &ActionPolicy,
    dep: &Dependency,
    source: &SourceContext,
    kind: &'static str,
    current: &Version,
) -> Result<Option<FloatingFacts>, String> {
    const GROUP: &str = "github-actions non-major updates";
    const SLUG: &str = "github-actions-non-major-updates";
    let grouped = kind != "major";
    let cover = policy
        .catalog
        .evaluate(dep, &dep.name, "uses-with", kind, source.source())?;
    let cfg = age::validated(&policy.review)?;
    let mut age = age::Decision::new("github-actions", "docker", Some("uses-with"), kind);
    age.apply_named(cfg, dep, &dep.name)?;
    let merge = groups::merge_policy(
        &policy.review,
        &policy.local,
        dep,
        &dep.name,
        Some("uses-with"),
        kind,
    )?;
    let automerge = merge.automerge;
    let platform_automerge = merge.platform_automerge;
    let automerge_type = merge.automerge_type;
    let supported_flags = intent::Flags::from_coverage(merge, &cover).is_some();
    let native = cfg.policy(dep, kind, Some(current), source.url(), Some("uses-with"));
    let checked_age = |key: &str, expected: u64| {
        cover.effective.get(key).is_none_or(|v| {
            if v.is_null() {
                expected == 0
            } else {
                serde_json::from_value::<Age>(v.clone()).is_ok_and(|value| value.0 == expected)
            }
        })
    };
    let group = cover.effective.get("groupName").and_then(Value::as_str);
    if !cover.candidate_complete
        || !supported_flags
        || group != grouped.then_some(GROUP)
        || !cover.effective.get("groupSlug").is_none_or(Value::is_null)
        || (!grouped && !policy.catalog.known_absent_group_identity(&cover))
        || !native.enabled
        || native.minimum != 1
        || native.allowed.is_some()
        || !matches!(native.range_strategy, None | Some(RangeStrategy::Auto))
        || !matches!(
            cfg.versioning(dep, source.url(), Some("uses-with")),
            Versioning::Semver | Versioning::Docker
        )
        || cover
            .effective
            .get("rangeStrategy")
            .is_some_and(|v| v.as_str() != Some("auto"))
        || cover
            .effective
            .get("enabled")
            .is_some_and(|v| v.as_bool() != Some(true))
        || cover
            .effective
            .get("internalChecksFilter")
            .is_some_and(|v| v.as_str() != Some("strict"))
        || cover.effective.get("pinDigests").and_then(Value::as_bool) != Some(true)
        || !checked_age("minimumReleaseAge", age.age_seconds)
        || !checked_age("minimumReleaseAgeBuffer", age.buffer_seconds)
        || age.effective_seconds != 606_600
        || !automerge
        || platform_automerge
        || automerge_type != groups::MergeType::Pr
    {
        return Ok(None);
    }
    Ok(Some(FloatingFacts {
        branch: SourceBranch {
            name: if grouped {
                format!("renovate/{SLUG}")
            } else {
                "renovate/ghcr.io-zizmorcore-zizmor-major".into()
            },
            group_name: grouped.then(|| GROUP.into()),
            group_slug: grouped.then(|| SLUG.into()),
            automerge,
            platform_automerge,
            automerge_type,
            minimum_group_size: 1,
        },
        age: age.effective_seconds,
    }))
}
