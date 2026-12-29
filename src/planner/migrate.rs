//! Explicit, offline migration of selected legacy Renovate options.
//! Never log migrated data. Only repository operations invoke Git.
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

type Object = Map<String, Value>;

/// Return sorted, pretty-printed JSON. Preserve unrelated fields, not JSON5 comments.
/// Conflicting old and new keys fail rather than silently choosing precedence.
pub fn migrate(config: &str) -> Result<String, String> {
    if config.len() > 1024 * 1024 {
        return Err("configuration exceeds budget".into());
    }
    let mut root = super::document::parse(config)?;
    let object = root
        .as_object_mut()
        .ok_or("expected a configuration object")?;
    migrate_options(object)?;
    rename(object, "regexManagers", "customManagers")?;
    rename(object, "baseBranches", "baseBranchPatterns")?;
    rename(object, "packages", "packageRules")?;
    for item in array(object, "packageRules")? {
        let rule = item.as_object_mut().ok_or("expected package rule object")?;
        migrate_options(rule)?;
        migrate_rule(rule)?;
    }
    for item in array(object, "customManagers")? {
        let manager = item
            .as_object_mut()
            .ok_or("expected custom manager object")?;
        manager
            .entry("customType")
            .or_insert_with(|| json!("regex"));
        if let Some(patterns) = manager.remove("fileMatch") {
            let names = strings(patterns)?
                .into_iter()
                .map(|p| Value::String(format!("/{p}/")))
                .collect();
            insert(manager, "managerFilePatterns", Value::Array(names))?;
        }
    }
    serde_json::to_string_pretty(&root).map_err(|_| "configuration serialization failed".into())
}

fn insert(object: &mut Object, key: &str, value: Value) -> Result<(), String> {
    if object.contains_key(key) {
        return Err(format!("conflicting option: {key}"));
    }
    object.insert(key.into(), value);
    Ok(())
}

fn rename(object: &mut Object, old: &str, new: &str) -> Result<(), String> {
    if let Some(value) = object.remove(old) {
        insert(object, new, value)?;
    }
    Ok(())
}

fn array<'a>(object: &'a mut Object, key: &str) -> Result<&'a mut [Value], String> {
    match object.get_mut(key) {
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err(format!("expected array: {key}")),
        None => Ok(&mut []),
    }
}

fn strings(value: Value) -> Result<Vec<String>, String> {
    match value {
        Value::String(s) => Ok(vec![s]),
        Value::Array(list) if !list.is_empty() => list
            .into_iter()
            .map(|item| match item {
                Value::String(s) => Ok(s),
                _ => Err("expected string in matcher".into()),
            })
            .collect(),
        _ => Err("expected a string or non-empty string list".into()),
    }
}

fn migrate_options(object: &mut Object) -> Result<(), String> {
    rename(object, "separateMajorReleases", "separateMajorMinor")?;
    rename(object, "separatePatchReleases", "separateMinorPatch")?;
    if let Some(age) = object.remove("stabilityDays") {
        let days = age
            .as_u64()
            .ok_or("expected non-negative integer stabilityDays")?;
        let converted = match days {
            0 => Value::Null,
            1 => json!("1 day"),
            _ => json!(format!("{days} days")),
        };
        insert(object, "minimumReleaseAge", converted)?;
    }
    for key in ["enabledManagers", "matchManagers", "matchDatasources"] {
        for item in array(object, key)? {
            let Value::String(name) = item else {
                return Err("expected a string identifier".into());
            };
            let new = match (key, name.as_str()) {
                ("enabledManagers", "yarn") => "npm",
                ("enabledManagers" | "matchManagers", "regex") => "custom.regex",
                ("enabledManagers" | "matchManagers", "renovate-config-presets") => {
                    "renovate-config"
                }
                ("matchDatasources", "adoptium-java") => "java-version",
                ("matchDatasources", "dotnet") => "dotnet-version",
                ("matchDatasources", "node") => "node-version",
                _ => continue,
            };
            *name = new.to_owned();
        }
    }
    Ok(())
}

fn migrate_rule(rule: &mut Object) -> Result<(), String> {
    rename(rule, "packageName", "packageNames")?;
    rename(rule, "packagePattern", "packagePatterns")?;
    let mut names = Vec::new();
    for (key, negative, regex) in [
        ("packageNames", false, false),
        ("packagePatterns", false, true),
        ("excludePackageNames", true, false),
        ("excludePackagePatterns", true, true),
    ] {
        if let Some(value) = rule.remove(key) {
            for raw in strings(value)? {
                if raw.is_empty() || (!regex && raw.starts_with('!')) {
                    return Err("ambiguous package matcher".into());
                }
                let prefix = if negative { "!" } else { "" };
                let matcher = if regex {
                    format!("{prefix}/{raw}/")
                } else {
                    format!("{prefix}{raw}")
                };
                names.push(Value::String(matcher));
            }
        }
    }
    if !names.is_empty() {
        insert(rule, "matchPackageNames", Value::Array(names))?;
    }
    Ok(())
}

/// Only the migration validator can construct a set of replacement bytes.
pub(crate) struct CheckedMigration(BTreeMap<String, String>);

impl CheckedMigration {
    pub(crate) fn files(&self) -> &BTreeMap<String, String> {
        &self.0
    }
}

fn config_path(path: &str) -> bool {
    if path == ".renovaterc" {
        return true;
    }
    matches!(
        path.rsplit_once('.'),
        Some((
            "renovate" | ".github/renovate" | ".gitlab/renovate" | ".renovaterc",
            "json" | "json5" | "jsonc"
        ))
    )
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Current,
    Ready,
    ReviewComments,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
pub struct Check {
    pub revision: String,
    pub status: Status,
}

enum Decision {
    Current,
    ReviewComments,
    Ready(CheckedMigration),
}

fn inspect(path: &str, original: &str) -> Result<Decision, String> {
    let mut migrated = migrate(original)?;
    if migrate(&migrated)? != migrated {
        return Err("unstable migration".into());
    }
    super::plan_with_sources(
        &[&migrated],
        &BTreeMap::new(),
        &[],
        &BTreeMap::new(),
        None,
        Some(&BTreeMap::new()),
    )
    .map_err(|_| "unsupported migrated configuration")?;
    if super::document::parse(original)? == super::document::parse(&migrated)? {
        return Ok(Decision::Current);
    }
    if super::config::check_depth(original)? {
        return Ok(Decision::ReviewComments);
    }
    migrated.push('\n');
    if migrated.len() > 1024 * 1024 {
        return Err("configuration exceeds budget".into());
    }
    Ok(Decision::Ready(CheckedMigration(
        [(path.to_owned(), migrated)].into(),
    )))
}

struct Snapshot {
    revision: String,
    originals: BTreeMap<String, String>,
    decision: Decision,
}

fn snapshot(path: &str, expected_revision: &str) -> Result<Snapshot, String> {
    if !config_path(path) {
        return Err("unsupported migration path".into());
    }
    let (revision, originals) = crate::git::capture(&[path.to_owned()])?;
    if revision != expected_revision {
        return Err("stale migration revision".into());
    }
    let decision = inspect(path, originals.get(path).ok_or("missing migration input")?)?;
    Ok(Snapshot {
        revision,
        originals,
        decision,
    })
}

/// Inspect a committed config without writing objects, refs, or checkout files.
/// The result contains no configuration values and never authorizes a later write.
pub fn check(path: &str, expected_revision: &str) -> Result<Check, String> {
    let Snapshot {
        revision, decision, ..
    } = snapshot(path, expected_revision)?;
    let status = match decision {
        Decision::Current => Status::Current,
        Decision::Ready(_) => Status::Ready,
        Decision::ReviewComments => Status::ReviewComments,
    };
    Ok(Check { revision, status })
}

/// Create an explicit local review branch from one regular, committed config.
/// Never accept replacement bytes, a branch name, or an uncommitted original.
pub fn create_branch(path: &str, expected_revision: &str) -> Result<crate::git::Published, String> {
    let Snapshot {
        revision,
        originals,
        decision,
    } = snapshot(path, expected_revision)?;
    let checked = match decision {
        Decision::Current => return Err("configuration already current".into()),
        Decision::ReviewComments => return Err("migration would discard comments".into()),
        Decision::Ready(checked) => checked,
    };
    crate::git::create_migration_branch(&revision, &checked, &originals)
}
