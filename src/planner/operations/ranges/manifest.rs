//! Read-only range policy counts for direct root npm declarations.
use super::{INVALID, SECTIONS, Strategy, capture, checked_with, decision, probe};
use crate::lockfile::{Strict, package_name};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestRequest {
    pub schema: u8,
    pub config: String,
    pub manifest: String,
}

#[derive(Debug, Serialize)]
pub struct Count {
    pub dep_type: &'static str,
    pub configured: Strategy,
    pub strategy: Strategy,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct ManifestReport {
    pub schema: u8,
    pub full_config_supported: bool,
    pub declarations: usize,
    pub counts: Vec<Count>,
}

fn stable(value: &str) -> bool {
    semver::Version::parse(value).is_ok_and(|v| v.pre.is_empty() && v.build.is_empty())
}

pub fn inspect_manifest(request: ManifestRequest) -> Result<ManifestReport, String> {
    if request.schema != 1 || request.config.len() > 1_048_576 || request.manifest.len() > 1_048_576
    {
        return Err(INVALID.into());
    }
    let (review, explicit) = checked_with(&request.config, capture).ok_or(INVALID)?;
    evaluate(&review, &explicit, &request.manifest, |_| {})
}

pub(in crate::planner::operations) fn visit(
    manifest: &str,
    mut visit_entry: impl FnMut(&'static str, &str, &str, &str) -> Result<(), String>,
) -> Result<usize, String> {
    if manifest.len() > 1_048_576 {
        return Err(INVALID.into());
    }
    let Strict(value) = serde_json::from_str(manifest).map_err(|_| INVALID)?;
    let root = value.as_object().ok_or(INVALID)?;
    if [
        "workspaces",
        "overrides",
        "resolutions",
        "devEngines",
        "bundledDependencies",
        "bundleDependencies",
        "catalog",
        "catalogs",
        "pnpm",
    ]
    .iter()
    .any(|key| root.contains_key(*key))
    {
        return Err(INVALID.into());
    }
    let mut declarations = 0;
    let mut record =
        |section: &'static str, name: &str, package: &str, current: &str| -> Result<(), String> {
            declarations += 1;
            if declarations > 4096
                || !package_name(name)
                || !package_name(package)
                || current.len() > 128
            {
                return Err(INVALID.into());
            }
            visit_entry(section, name, package, current)
        };
    for section in SECTIONS {
        let Some(entries) = root.get(section) else {
            continue;
        };
        for (name, raw) in entries.as_object().ok_or(INVALID)? {
            let value = raw.as_str().ok_or(INVALID)?;
            let (package, current) = if let Some(alias) = value.strip_prefix("npm:") {
                alias.rsplit_once('@').ok_or(INVALID)?
            } else {
                (name.as_str(), value)
            };
            if !(stable(current.strip_prefix(['^', '~']).unwrap_or(current))
                || (section == "peerDependencies" && current == "*" && current == value))
            {
                return Err(INVALID.into());
            }
            record(section, name, package, current)?;
        }
    }
    if let Some(manager) = root.get("packageManager") {
        let (name, current) = manager
            .as_str()
            .and_then(|v| v.split_once('@'))
            .ok_or(INVALID)?;
        if !matches!(name, "pnpm" | "npm") || !stable(current) {
            return Err(INVALID.into());
        }
        record("packageManager", name, name, current)?;
    }
    Ok(declarations)
}

pub(super) fn evaluate(
    review: &super::super::Review,
    explicit: &[bool],
    manifest: &str,
    mut skip: impl FnMut(&str),
) -> Result<ManifestReport, String> {
    let mut counts = BTreeMap::new();
    let mut dep = probe("npm", "npm");
    dep.file = "package.json".into();
    let declarations = visit(manifest, |section, name, package, current| {
        dep.name.clear();
        dep.name.push_str(package);
        dep.current.clear();
        dep.current.push_str(current);
        let (configured, strategy) = decision(review, explicit, &dep, name, section)?;
        if section == "devDependencies" && strategy != Strategy::Pin {
            skip(name);
        }
        *counts
            .entry((section, configured, strategy))
            .or_insert(0usize) += 1;
        Ok(())
    })?;
    Ok(ManifestReport {
        schema: 1,
        full_config_supported: false,
        declarations,
        counts: counts
            .into_iter()
            .map(|((dep_type, configured, strategy), count)| Count {
                dep_type,
                configured,
                strategy,
                count,
            })
            .collect(),
    })
}
