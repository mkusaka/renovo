//! Offline npm lock inventory. A maintenance update in Renovate may lack a
//! concrete lock target. Keep the two observations independent.
use super::{Window, inspect};
use crate::planner::document;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;

const INVALID: &str = "invalid or unsupported maintenance snapshot";
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: u8,
    config: String,
    files: Files,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Files {
    #[serde(rename = "package.json")]
    manifest: String,
    #[serde(default, rename = "package-lock.json")]
    npm: Presence,
    #[serde(default, rename = "pnpm-lock.yaml")]
    pnpm: Presence,
    #[serde(default, rename = "yarn.lock")]
    yarn: Presence,
    #[serde(default, rename = "pnpm-workspace.yaml")]
    workspace: Presence,
}

#[derive(Default)]
struct Presence(bool);

impl<'de> Deserialize<'de> for Presence {
    fn deserialize<D: serde::Deserializer<'de>>(data: D) -> Result<Self, D::Error> {
        let text = String::deserialize(data)?;
        if text.trim().is_empty() {
            return Err(serde::de::Error::custom(INVALID));
        }
        Ok(Self(true))
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Inventory {
    NoPackage,
    Workspace,
    MissingLock,
    MultipleLocks,
    ManagerConflict,
    Npm,
    Pnpm,
    Yarn,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct Targets {
    pub maintenance_window: Window,
    pub npm_maintenance_intent: bool,
    pub inventory: Inventory,
}

fn inventory(files: Files) -> Result<Inventory, &'static str> {
    let Value::Object(manifest) = document::parse_json(&files.manifest).ok_or(INVALID)? else {
        return Err(INVALID);
    };
    if manifest.contains_key("renovate") || manifest.contains_key("devEngines") {
        return Err(INVALID);
    }
    for key in ["name", "version"] {
        if manifest
            .get(key)
            .is_some_and(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
        {
            return Err(INVALID);
        }
    }
    let mut package = manifest.contains_key("name") || manifest.contains_key("version");
    for key in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
        "engines",
    ] {
        if let Some(v) = manifest.get(key) {
            let entries = v.as_object().ok_or(INVALID)?;
            if entries.values().any(|s| !s.is_string()) {
                return Err(INVALID);
            }
            package |= !entries.is_empty();
        }
    }
    if ["_id", "_args", "_from"]
        .iter()
        .any(|k| manifest.contains_key(*k))
    {
        return Err(INVALID);
    }
    if let Some(workspaces) = manifest.get("workspaces") {
        let members = workspaces.get("packages").unwrap_or(workspaces);
        if !members
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string))
        {
            return Err(INVALID);
        }
        package = true;
    }
    let manager = if let Some(value) = manifest.get("packageManager") {
        let (name, version) = value
            .as_str()
            .and_then(|s| s.split_once('@'))
            .ok_or(INVALID)?;
        if !matches!(name, "pnpm" | "npm" | "yarn") || semver::Version::parse(version).is_err() {
            return Err(INVALID);
        }
        Some(name)
    } else {
        None
    };
    if !package && manager.is_none() {
        if ["overrides", "pnpm", "resolutions", "volta"]
            .iter()
            .any(|k| manifest.contains_key(*k))
        {
            return Err(INVALID);
        }
        return Ok(Inventory::NoPackage);
    }
    if manifest.contains_key("workspaces") || files.workspace.0 {
        return Ok(Inventory::Workspace);
    }
    let (name, target) = match (files.npm.0, files.pnpm.0, files.yarn.0) {
        (false, false, false) => return Ok(Inventory::MissingLock),
        (true, false, false) => ("npm", Inventory::Npm),
        (false, true, false) => ("pnpm", Inventory::Pnpm),
        (false, false, true) => ("yarn", Inventory::Yarn),
        _ => return Ok(Inventory::MultipleLocks),
    };
    Ok(if manager.is_some_and(|s| s != name) {
        Inventory::ManagerConflict
    } else {
        target
    })
}

/// Read a single, root-only snapshot. The lock bodies are discarded after
/// checking presence. Never substitute this report for lock validation.
pub fn inspect_targets(reader: impl Read, now: u64) -> Result<Targets, &'static str> {
    let mut data = Vec::new();
    reader
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() as u64 > LIMIT {
        return Err(INVALID);
    }
    let input: Input = serde_json::from_slice(&data).map_err(|_| INVALID)?;
    if input.schema != 1 || input.files.manifest.len() > 1024 * 1024 {
        return Err(INVALID);
    }
    let maintenance_window = inspect(&input.config, now)?.maintenance_window;
    let inventory = inventory(input.files)?;
    Ok(Targets {
        maintenance_window,
        npm_maintenance_intent: maintenance_window != Window::Disabled
            && inventory != Inventory::NoPackage,
        inventory,
    })
}
