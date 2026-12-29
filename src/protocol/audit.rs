//! Read-only provider upgrade rehearsal. Only native values enter the planner.
use super::{Native, Provider};
use crate::{custom::CustomManagers, planner, publish};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;
const INVALID: &str = "invalid provider snapshot";
const DIFFERENT: &str = "provider comparison failed";

pub struct Snapshot<'a> {
    pub files: &'a Files,
    pub config: &'a str,
    pub presets: &'a Files,
    pub releases: &'a BTreeMap<String, Vec<String>>,
    pub time: Option<&'a planner::TimeContext>,
    pub sources: Option<&'a BTreeMap<String, Option<String>>>,
}

#[derive(serde::Serialize)]
pub struct Report {
    pub schema: u8,
    pub manifests: usize,
    pub dependencies: usize,
    pub groups: usize,
    pub edits: usize,
    pub custom_dependencies: usize,
}

/// Compare ordered extraction and every intermediate edit. The peer never
/// receives the configuration, presets, release index or publishing policy.
pub fn compare(peer: &impl Provider, snapshot: Snapshot<'_>) -> Result<Report, &'static str> {
    let Snapshot {
        files,
        config,
        presets,
        releases,
        time,
        sources,
    } = snapshot;
    if !(1..=256).contains(&files.len()) || files.keys().any(|path| !crate::git::valid_path(path)) {
        return Err(INVALID);
    }
    let custom = CustomManagers::parse_layers(&[config], presets).map_err(|_| INVALID)?;
    let mut deps = Vec::new();
    let mut local = 0;
    // Protocol v1 only sees a single manifest. Remember which normalized
    // entries came from npm so edits use the same wire identity as extraction.
    let mut rebound = Vec::new();
    for (path, source) in files {
        let extra = custom.extract(path, source).map_err(|_| INVALID)?;
        local += extra.len();
        deps.extend(extra);
        let mut expected = Native.extract(path, source).map_err(|_| INVALID)?;
        if peer.extract(path, source).map_err(|_| DIFFERENT)? != expected {
            return Err(DIFFERENT);
        }
        if crate::providers::bun_scope(path, files) {
            for (index, dep) in expected.iter_mut().enumerate() {
                if dep.manager == "npm" {
                    rebound.push(deps.len() + index);
                    crate::providers::bind_bun(dep);
                }
            }
        }
        deps.extend(expected);
    }
    let (groups, warnings) = planner::plan_with_files(
        &[config],
        presets,
        &deps,
        releases,
        time,
        sources,
        Some(files),
    )
    .map_err(|_| INVALID)?;
    if !warnings.is_empty()
        || !crate::workspace::discover_for_plan(files, &groups)
            .map_err(|_| INVALID)?
            .warnings
            .is_empty()
    {
        return Err("incomplete provider comparison");
    }
    let rebound = rebound
        .into_iter()
        .map(|index| {
            let dep = &deps[index];
            (dep.file.as_str(), dep.name.as_str(), dep.current.as_str())
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut edits = 0;
    for group in &groups {
        publish::reconstruct_observed(group, files, &custom, |current, update, native| {
            let dep = &update.dep;
            let mut raw;
            let wire = if dep.manager == "bun"
                && rebound.contains(&(dep.file.as_str(), dep.name.as_str(), dep.current.as_str()))
            {
                raw = update.clone();
                raw.dep.manager = "npm".into();
                &raw
            } else {
                update
            };
            if edits >= 1024 || peer.edit(current, wire)? != native {
                return Err(DIFFERENT.into());
            }
            edits += 1;
            Ok(())
        })
        .map_err(|_| DIFFERENT)?;
    }
    Ok(Report {
        schema: 1,
        manifests: files.len(),
        dependencies: deps.len() - local,
        groups: groups.len(),
        edits,
        custom_dependencies: local,
    })
}
