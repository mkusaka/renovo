//! Literal pinned replacement manifest preview, without executable artifact or
//! branch identity. The destination comes only from the verified catalog.
use super::{Request, declaration_matches, inspect_scope, stable};
use crate::{
    Dependency,
    planner::operations::{
        INVALID, checked_with, groups,
        ranges::{self, Strategy},
    },
    providers::npm_replacement_preview::{self, Approach, Hold},
};
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Preview,
    NoPinnedReplacement,
    NoChange,
    HeldMissingVersion,
    HeldExistingAlias,
    HeldUnsupportedRange,
    HeldUnsupportedManifest,
    HeldCollision,
}

#[derive(Serialize)]
struct Candidate {
    replacement_name: String,
    replacement_version: String,
    approach: &'static str,
    declared_value: String,
    manifest: String,
    manifest_sha256: String,
}

#[derive(Serialize)]
pub struct PatchReport {
    schema: u8,
    full_config_supported: bool,
    expected_base: String,
    original_manifest_sha256: String,
    outcome: Outcome,
    ordinary_held: bool,
    candidate: Option<Candidate>,
    artifact_complete: bool,
    executable: bool,
}

fn capture(root: &Map<String, Value>) -> Option<(Approach, Vec<bool>)> {
    groups::capture(root)?;
    let approach = match root.get("replacementApproach") {
        None => Approach::Replace,
        Some(value) => match value.as_str()? {
            "replace" => Approach::Replace,
            "alias" => Approach::Alias,
            _ => return None,
        },
    };
    Some((approach, ranges::capture(root)?))
}

pub(super) fn value(current: &str, target: &str, strategy: Strategy) -> Option<String> {
    let version = stable(target)?;
    let prefix = match current.as_bytes().first() {
        Some(b'^') => "^",
        Some(b'~') => "~",
        _ => return Some(target.to_owned()),
    };
    if strategy == Strategy::Bump {
        return Some(format!("{prefix}{target}"));
    }
    if matches!(
        strategy,
        Strategy::Auto | Strategy::UpdateLockfile | Strategy::Widen
    ) && declaration_matches(current, &version)
    {
        return Some(current.to_owned());
    }
    if strategy == Strategy::Widen {
        return None;
    }
    // The pinned replacement utility runs pin through the npm replace
    // machinery, unlike the ordinary dev-dependency pin path.
    Some(if prefix == "^" {
        format!("^{target}")
    } else {
        format!("~{}.{}.0", version.major, version.minor)
    })
}

pub fn preview(request: Request) -> Result<PatchReport, String> {
    if request.observed.declarations.len() != 1 {
        return Err(INVALID.into());
    }
    let mut report = inspect_scope(&request)?;
    let decision = report.decisions.pop().ok_or(INVALID)?;
    let mut output = PatchReport {
        schema: 1,
        full_config_supported: false,
        expected_base: request.base.clone(),
        original_manifest_sha256: request.profile.manifest_sha256.clone(),
        outcome: Outcome::NoPinnedReplacement,
        ordinary_held: decision.ordinary_held,
        candidate: None,
        artifact_complete: false,
        executable: false,
    };
    let Some(replacement) = decision.replacement else {
        return Ok(output);
    };
    let Some(version) = replacement.version else {
        output.outcome = Outcome::HeldMissingVersion;
        return Ok(output);
    };
    let declaration = &request.observed.declarations[0];
    // The pinned updater's existing-alias replacement can keep the old
    // registry identity or nest npm aliases. Do not reproduce that result.
    let crate::lockfile::Strict(manifest) =
        serde_json::from_str(&request.profile.manifest).map_err(|_| INVALID)?;
    let raw_declaration = manifest
        .get(&declaration.dep_type)
        .and_then(|section| section.get(&declaration.dep_name))
        .and_then(Value::as_str)
        .ok_or(INVALID)?;
    if declaration.dep_name != declaration.package_name || raw_declaration.starts_with("npm:") {
        output.outcome = Outcome::HeldExistingAlias;
        return Ok(output);
    }
    if declaration.dep_type == "peerDependencies" {
        output.outcome = Outcome::HeldUnsupportedRange;
        return Ok(output);
    }
    let (review, (approach, explicit)) =
        checked_with(&request.profile.config, capture).ok_or(INVALID)?;
    let dep = Dependency {
        file: "package.json".into(),
        manager: "npm".into(),
        datasource: "npm".into(),
        name: declaration.package_name.clone(),
        current: declaration.current.clone(),
    };
    let (_, strategy) = ranges::decision(
        &review,
        &explicit,
        &dep,
        &declaration.dep_name,
        &declaration.dep_type,
    )?;
    let Some(new_value) = value(&declaration.current, &version, strategy) else {
        output.outcome = Outcome::HeldUnsupportedRange;
        return Ok(output);
    };
    if replacement.name == declaration.package_name && new_value == declaration.current {
        output.outcome = Outcome::NoChange;
        return Ok(output);
    }
    let manifest = match npm_replacement_preview::render(
        &request.profile.manifest,
        &declaration.dep_type,
        &declaration.dep_name,
        &declaration.current,
        &replacement.name,
        &new_value,
        approach,
    ) {
        Ok(value) => value,
        Err(Hold::Collision) => {
            output.outcome = Outcome::HeldCollision;
            return Ok(output);
        }
        Err(Hold::Unsupported) => {
            output.outcome = Outcome::HeldUnsupportedManifest;
            return Ok(output);
        }
        Err(Hold::Invalid) => return Err(INVALID.into()),
    };
    output.outcome = Outcome::Preview;
    output.candidate = Some(Candidate {
        replacement_name: replacement.name,
        replacement_version: version,
        approach: match approach {
            Approach::Replace => "replace",
            Approach::Alias => "alias",
        },
        declared_value: new_value,
        manifest_sha256: format!("{:x}", Sha256::digest(manifest.as_bytes())),
        manifest,
    });
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_range_projection_matches_the_pinned_utility() {
        for (current, target, strategy, expected) in [
            ("^5.0.0", "5.5.3", Strategy::UpdateLockfile, Some("^5.0.0")),
            ("~5.6.0", "5.5.3", Strategy::UpdateLockfile, Some("~5.5.0")),
            ("^5.0.0", "5.5.3", Strategy::Bump, Some("^5.5.3")),
            ("^4.12.0", "5.0.0", Strategy::Pin, Some("^5.0.0")),
            ("~4.12.0", "5.1.4", Strategy::Pin, Some("~5.1.0")),
            ("4.12.0", "5.0.0", Strategy::Pin, Some("5.0.0")),
            (
                "^0.18.0",
                "0.20.3",
                Strategy::UpdateLockfile,
                Some("^0.20.3"),
            ),
            ("^1.0.0", "2.0.0", Strategy::Widen, None),
            ("^1.0.0", "1.1.0", Strategy::Widen, Some("^1.0.0")),
        ] {
            assert_eq!(value(current, target, strategy).as_deref(), expected);
        }
    }
}
