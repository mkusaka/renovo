//! Compare ordinary npm candidate policy against supplied manifest declarations.
//! This never selects a release, resolves a lock, authorizes a merge or emits a patch.
mod merge;
use super::{INVALID, age, checked_with, groups, ranges};
use crate::Dependency;
pub(crate) use merge::{MergeFlags, derive_merge_flags};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_CANDIDATES: usize = 4096;
const MAX_EXACT_SECONDS: u64 = ((1u64 << 53) - 1) / 1000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    config: String,
    manifest: String,
    candidates: Vec<Candidate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    dep_type: String,
    dep_name: String,
    target: String,
    publication_age_seconds: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    decisions: Vec<Decision>,
}

#[derive(Debug, Serialize)]
struct Decision {
    dep_type: &'static str,
    update_type: &'static str,
    configured_range_strategy: ranges::Strategy,
    range_strategy: ranges::Strategy,
    effective_seconds: u64,
    has_timestamp: bool,
    age_pending: bool,
    automerge: bool,
    platform_automerge: bool,
    automerge_type: groups::MergeType,
}

// Compare the supplied stable target with the literal lower bound; this is
// deliberately not a replacement for a reviewed lock or resolver observation.
pub(super) fn kind(current: &str, target: &str) -> Option<&'static str> {
    let current = Version::parse(current.strip_prefix(['^', '~']).unwrap_or(current)).ok()?;
    let target = Version::parse(target).ok()?;
    if !current.pre.is_empty()
        || !current.build.is_empty()
        || !target.pre.is_empty()
        || !target.build.is_empty()
        || [
            current.major,
            current.minor,
            current.patch,
            target.major,
            target.minor,
            target.patch,
        ]
        .into_iter()
        .any(|component| component > (1u64 << 53) - 1)
        || target <= current
    {
        return None;
    }
    Some(if target.major != current.major {
        "major"
    } else if target.minor != current.minor {
        "minor"
    } else {
        "patch"
    })
}

pub fn inspect(request: Request) -> Result<Report, String> {
    if request.schema != 1
        || request.candidates.is_empty()
        || request.candidates.len() > MAX_CANDIDATES
    {
        return Err(INVALID.into());
    }
    let (review, (local, explicit)) = checked_with(&request.config, |root| {
        Some((groups::capture(root)?, ranges::capture(root)?))
    })
    .ok_or(INVALID)?;
    let cfg = age::validated(&review)?;
    let mut wanted = BTreeMap::<(&str, &str), Vec<_>>::new();
    for (index, item) in request.candidates.iter().enumerate() {
        if item.target.len() > 128
            || item.dep_name.len() > 214
            || item
                .publication_age_seconds
                .is_some_and(|seconds| seconds.unsigned_abs() > MAX_EXACT_SECONDS)
        {
            return Err(INVALID.into());
        }
        wanted
            .entry((&item.dep_type, &item.dep_name))
            .or_default()
            .push((index, item));
    }

    // Validate the entire manifest, including declarations not selected for
    // a query. A skipped malformed sibling must not make a report appear usable.
    let mut decisions = (0..request.candidates.len())
        .map(|_| None)
        .collect::<Vec<_>>();
    ranges::visit(&request.manifest, |dep_type, dep_name, package, current| {
        let Some(items) = wanted.get(&(dep_type, dep_name)) else {
            return Ok(());
        };
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: package.into(),
            current: current.into(),
            file: "package.json".into(),
        };
        for &(index, item) in items {
            let update_type = kind(current, &item.target).ok_or(INVALID)?;
            let mut age = age::Decision::new("npm", "npm", Some(dep_type), update_type);
            age.apply_named(cfg, &dep, dep_name)?;
            let policy =
                groups::merge_policy(&review, &local, &dep, dep_name, Some(dep_type), update_type)?;
            let (configured_range_strategy, range_strategy) =
                ranges::decision(&review, &explicit, &dep, dep_name, dep_type)?;
            let pending = age.effective_seconds > 0
                && item.publication_age_seconds.is_none_or(|seconds| {
                    u64::try_from(seconds).map_or(true, |seconds| seconds < age.effective_seconds)
                });
            decisions[index] = Some(Decision {
                dep_type,
                update_type,
                configured_range_strategy,
                range_strategy,
                effective_seconds: age.effective_seconds,
                has_timestamp: item.publication_age_seconds.is_some(),
                age_pending: pending,
                automerge: policy.automerge,
                platform_automerge: policy.platform_automerge,
                automerge_type: policy.automerge_type,
            });
        }
        Ok(())
    })?;
    // Unknown, absent or omitted candidates cannot quietly disappear.
    let decisions = decisions
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(INVALID)?;
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        decisions,
    })
}
