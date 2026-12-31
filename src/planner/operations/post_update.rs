//! Read-only worker option intent for an already reviewed ordinary npm group.
//! No post-update command, package-manager execution or artifact authority.
use super::{INVALID, groups, reviewed_group};
use crate::lockfile::Strict;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const MAX_LOCK: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
enum OptionKind {
    BundlerConservative,
    ComposerWithAll,
    ComposerNoMinimalChanges,
    DotnetWorkloadRestore,
    GomodMassage,
    GomodTidy,
    #[serde(rename = "gomodTidy1.17")]
    GomodTidyOneSeventeen,
    GomodTidyAll,
    GomodTidyE,
    GomodUpdateImportPaths,
    GomodSkipVendor,
    GomodVendor,
    GoGenerate,
    HelmUpdateSubChartArchives,
    KustomizeInflateHelmCharts,
    NpmDedupe,
    NpmInstallTwice,
    PnpmDedupe,
    YarnDedupeFewer,
    YarnDedupeHighest,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Runtime {
    YarnClassic,
    Pnpm,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    scope: reviewed_group::Request,
    lock: Lock,
    trusted: Trusted,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lock {
    base: String,
    path: String,
    contents: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    runtime: Runtime,
    runtime_version: String,
    allowed_options: Vec<OptionKind>,
}

struct Local {
    root: BTreeSet<OptionKind>,
    rules: Vec<BTreeSet<OptionKind>>,
}

fn capture(root: &Map<String, Value>) -> Option<Local> {
    groups::capture(root)?;
    let read = |scope: &Map<String, Value>| -> Option<BTreeSet<OptionKind>> {
        let Some(value) = scope.get("postUpdateOptions") else {
            return Some(BTreeSet::new());
        };
        value
            .as_array()?
            .iter()
            .map(|v| serde_json::from_value::<OptionKind>(v.clone()).ok())
            .collect()
    };
    let root_options = read(root)?;
    let mut rules = Vec::new();
    if let Some(items) = root.get("packageRules") {
        for item in items.as_array()? {
            rules.push(read(item.as_object()?)?);
        }
    }
    Some(Local {
        root: root_options,
        rules,
    })
}

fn pnpm_v9_header(contents: &str) -> bool {
    let mut lines = contents
        .lines()
        .take(8)
        .filter(|line| !line.trim().is_empty());
    let first = lines.next();
    let header = if first == Some("---") {
        lines.next()
    } else {
        first
    };
    matches!(
        header,
        Some("lockfileVersion: '9.0'" | "lockfileVersion: 9.0" | "lockfileVersion: \"9.0\"")
    )
}

fn validate_lock(
    scope: &reviewed_group::Request,
    lock: &Lock,
    trusted: &Trusted,
) -> Result<(), String> {
    if lock.base != scope.base()
        || trusted.base != scope.base()
        || lock.contents.len() > MAX_LOCK
        || format!("{:x}", Sha256::digest(lock.contents.as_bytes())) != lock.sha256
        || trusted.runtime_version.len() > 128
    {
        return Err(INVALID.into());
    }
    let version = Version::parse(&trusted.runtime_version).map_err(|_| INVALID)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || version.to_string() != trusted.runtime_version
    {
        return Err(INVALID.into());
    }
    // The runtime is a separate trusted observation; a repository may not
    // select a worker merely by naming a lockfile or packageManager.
    let runtime = match trusted.runtime {
        Runtime::YarnClassic
            if version.major == 1
                && lock.path == "yarn.lock"
                && lock
                    .contents
                    .lines()
                    .take(8)
                    .any(|line| line == "# yarn lockfile v1") =>
        {
            "yarn"
        }
        Runtime::Pnpm
            if version.major >= 9
                && lock.path == "pnpm-lock.yaml"
                && pnpm_v9_header(&lock.contents) =>
        {
            "pnpm"
        }
        _ => return Err(INVALID.into()),
    };
    let Strict(manifest) = serde_json::from_str(scope.manifest()).map_err(|_| INVALID)?;
    if let Some(declared) = manifest.get("packageManager")
        && declared.as_str().and_then(|value| value.split_once('@'))
            != Some((runtime, trusted.runtime_version.as_str()))
    {
        return Err(INVALID.into());
    }
    // Only identity, family and header are checked here. Complete lock
    // graph/artifact validation and actual runtime evidence remain separate.
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    NoOptions,
    MixedMemberOptions,
    Held,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    HeldByTrustedPolicy,
    NotApplicableToRuntime,
    WorkerUnimplemented,
}

#[derive(Debug, Serialize)]
struct Effect {
    option: OptionKind,
    status: Status,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    expected_base: String,
    branch_options: Vec<OptionKind>,
    member_options: Vec<Vec<OptionKind>>,
    outcome: Outcome,
    effects: Vec<Effect>,
    executable: bool,
}

impl OptionKind {
    fn applicable(self, runtime: Runtime) -> bool {
        matches!(
            (runtime, self),
            (
                Runtime::YarnClassic,
                Self::YarnDedupeHighest | Self::YarnDedupeFewer
            ) | (Runtime::Pnpm, Self::PnpmDedupe)
        )
    }
}

pub fn inspect(request: Request) -> Result<Report, String> {
    let members = reviewed_group::derive(
        &request.scope,
        capture,
        |review, local, dep, name, section, update_type| {
            let settings = &review.settings;
            let first = settings
                .package_rules
                .len()
                .checked_sub(local.rules.len())
                .ok_or(INVALID)?;
            let mut options = local.root.clone();
            for (rule, added) in settings.package_rules[first..].iter().zip(&local.rules) {
                if rule.matches(dep, None, name, Some(section))
                    && rule
                        .match_update_types
                        .as_ref()
                        .is_none_or(|set| set.matches(update_type))
                {
                    // The upstream worker checks array membership, including when
                    // matched rules append the same value more than once.
                    options.extend(added.iter().copied());
                }
            }
            Ok(options)
        },
    )?;
    validate_lock(&request.scope, &request.lock, &request.trusted)?;
    let mut allowed = BTreeSet::new();
    if request
        .trusted
        .allowed_options
        .iter()
        .any(|option| !allowed.insert(*option))
    {
        return Err(INVALID.into());
    }
    let first = members.first().ok_or(INVALID)?;
    let branch: Vec<_> = first.effect.iter().copied().collect();
    let mixed = members.iter().any(|member| member.effect != first.effect);
    let member_options = members
        .into_iter()
        .map(|member| member.effect.into_iter().collect())
        .collect();
    let (outcome, effects) = if mixed {
        (Outcome::MixedMemberOptions, Vec::new())
    } else if branch.is_empty() {
        (Outcome::NoOptions, Vec::new())
    } else {
        (
            Outcome::Held,
            branch
                .iter()
                .map(|&option| {
                    let status = if !allowed.contains(&option) {
                        Status::HeldByTrustedPolicy
                    } else if !option.applicable(request.trusted.runtime) {
                        Status::NotApplicableToRuntime
                    } else {
                        Status::WorkerUnimplemented
                    };
                    Effect { option, status }
                })
                .collect(),
        )
    };
    // Preserve the observed first sorted branch option set for conformance,
    // but never choose a worker using a subset/union or an unimplemented effect.
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        expected_base: request.scope.base().to_owned(),
        branch_options: branch,
        member_options,
        outcome,
        effects,
        executable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pinned_option_has_an_exact_typed_round_trip() {
        let mut kinds = BTreeSet::new();
        for &name in super::super::POST_UPDATE {
            let value = Value::String(name.to_owned());
            let kind: OptionKind = serde_json::from_value(value.clone()).unwrap();
            assert!(kinds.insert(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), value);
        }
    }
}
