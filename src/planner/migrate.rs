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
        rename(rule, "managers", "matchManagers")?;
        rename(rule, "datasources", "matchDatasources")?;
        rename(rule, "depTypeList", "matchDepTypes")?;
        rename(rule, "updateTypes", "matchUpdateTypes")?;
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

/// Opt in to the pinned Renovate release-age default in a standalone config.
/// Validate all supported scopes before emitting anything. Explicit root
/// values, including null, survive. This helper never runs on Git paths.
pub fn migrate_with_renovate_age_buffer(input: &str) -> Result<String, String> {
    let migrated = migrate(input)?;
    let parsed = super::config::read(&[&migrated], &BTreeMap::new())?;
    let kinds = [
        &parsed.major,
        &parsed.minor,
        &parsed.patch,
        &parsed.digest,
        &parsed.pin_digest,
    ];
    let mut max_age = parsed.minimum_release_age.unwrap_or_default().0;
    let mut max_buffer = parsed.minimum_release_age_buffer.map_or(1800, |b| b.0);
    for (age, buffer) in kinds
        .iter()
        .map(|k| (k.minimum_release_age, k.minimum_release_age_buffer))
        .chain(
            parsed
                .package_rules
                .iter()
                .map(|r| (r.minimum_release_age, r.minimum_release_age_buffer)),
        )
        .chain(
            parsed
                .managers
                .values()
                .map(|opts| (opts.minimum_release_age, opts.minimum_release_age_buffer)),
        )
    {
        max_age = max_age.max(age.unwrap_or_default().0);
        max_buffer = max_buffer.max(buffer.unwrap_or_default().0);
    }
    // No manifests are available here. Refuse even a potentially overflowing
    // pair of independent overrides, irrespective of their selector overlap.
    max_age
        .checked_add(max_buffer)
        .ok_or("release age overflow")?;
    let output = if max_age > 0 && parsed.minimum_release_age_buffer.is_none() {
        let mut root = super::document::parse(&migrated)?;
        root["minimumReleaseAgeBuffer"] = json!("30 minutes");
        serde_json::to_string_pretty(&root).map_err(|_| "configuration serialization failed")?
    } else {
        migrated
    };
    if output.len() > 1024 * 1024 {
        return Err("configuration exceeds budget".into());
    }
    Ok(output)
}

/// Adopt the npm manifest strategy used by the pinned Renovate default.
/// Never override an explicit effective root or manager strategy. Package
/// rules still apply last. No execution or lockfile permission is implied.
pub fn migrate_with_npm_auto(input: &str) -> Result<String, String> {
    let migrated = migrate(input)?;
    let parsed = super::config::read(&[&migrated], &BTreeMap::new())?;
    if parsed.range_strategy.is_some() || parsed.manager_range("npm").is_some() {
        return Ok(migrated);
    }
    let mut root = super::document::parse(&migrated)?;
    let object = root
        .as_object_mut()
        .ok_or("expected a configuration object")?;
    if object.contains_key("rangeStrategy") {
        return Err("ambiguous root range strategy".into());
    }
    let npm = object.entry("npm").or_insert_with(|| json!({}));
    insert(
        npm.as_object_mut().ok_or("expected npm options")?,
        "rangeStrategy",
        json!("auto"),
    )?;
    let out =
        serde_json::to_string_pretty(&root).map_err(|_| "configuration serialization failed")?;
    if out.len() > 1024 * 1024 {
        return Err("configuration exceeds budget".into());
    }
    super::config::read(&[&out], &BTreeMap::new())?;
    Ok(out)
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
                // Renovate uses a literal wildcard for the positive legacy
                // package pattern "*". It is not a regular expression.
                let matcher = if regex && (negative || raw != "*") {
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

// A successful edit changes exactly one literal key. Reparse every candidate
// with duplicate-key detection and compare the entire document. A matching
// occurrence inside a comment or string cannot remove the old root field.
// Cap attempts even when the input repeats a key throughout its comments.
fn rename_token(original: &str, before: &Value, after: &Value) -> Option<String> {
    let mut changes = [
        ("separateMajorReleases", "separateMajorMinor"),
        ("separatePatchReleases", "separateMinorPatch"),
        ("packages", "packageRules"),
    ]
    .into_iter()
    .filter(|&(old, new)| {
        before.get(old).is_some() && after.get(old).is_none() && before.get(old) == after.get(new)
    });
    let (old, new) = changes.next()?;
    if changes.next().is_some() {
        return None;
    }
    for (start, _) in original.match_indices(old).take(4) {
        let mut candidate = original.to_owned();
        candidate.replace_range(start..start + old.len(), new);
        if super::document::parse(&candidate).as_ref().ok() == Some(after) {
            return Some(candidate);
        }
    }
    None
}

fn manual_marker(source: &str) -> bool {
    let folded = source.to_ascii_lowercase();
    ["generated", "do not edit", "do not modify"]
        .iter()
        .any(|marker| folded.contains(marker))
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
    let before = super::document::parse(original)?;
    let after = super::document::parse(&migrated)?;
    if before == after {
        return Ok(Decision::Current);
    }
    let comments = super::config::check_depth(original)?;
    if comments && manual_marker(original) {
        return Ok(Decision::ReviewComments);
    }
    if let Some(candidate) = rename_token(original, &before, &after) {
        migrated = candidate;
    } else if comments {
        return Ok(Decision::ReviewComments);
    } else {
        migrated.push('\n');
    }
    if migrated.len() > 1024 * 1024 {
        return Err("configuration exceeds budget".into());
    }
    Ok(Decision::Ready(CheckedMigration(
        [(path.to_owned(), migrated)].into(),
    )))
}

// A permitted path and a matching Git tree alone cannot establish that an
// administrative change came from the migration planner. Reconstruct it from
// committed input and compare the entire proposal, including comments.
pub(crate) fn verify_staged(base: &str, files: &BTreeMap<String, String>) -> Result<(), String> {
    let Some(path) = files.keys().find(|path| config_path(path)) else {
        return Ok(());
    };
    if files.len() != 1 {
        return Err("migration must be staged separately".into());
    }
    match snapshot(path, base)?.decision {
        Decision::Ready(checked) if checked.files() == files => Ok(()),
        _ => Err("staged configuration differs from migration".into()),
    }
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
        Decision::ReviewComments => return Err("migration requires manual comment review".into()),
        Decision::Ready(checked) => checked,
    };
    crate::git::create_migration_branch(&revision, &checked, &originals)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_renames_preserve_bytes_outside_the_key() -> Result<(), String> {
        for (input, expected) in [
            (
                "{// why\r\n separateMajorReleases:true,\r\n}",
                "{// why\r\n separateMajorMinor:true,\r\n}",
            ),
            (
                r#"{'separatePatchReleases' /* preserved */ : false}"#,
                r#"{'separateMinorPatch' /* preserved */ : false}"#,
            ),
            (
                r#"{/* packages */"packages":[{matchPackageNames:['packages']}]}"#,
                r#"{/* packages */"packageRules":[{matchPackageNames:['packages']}]}"#,
            ),
            (
                r#"{groupName:'packages',packages:[],/* ü */}"#,
                r#"{groupName:'packages',packageRules:[],/* ü */}"#,
            ),
        ] {
            let Decision::Ready(checked) = inspect("renovate.json5", input)? else {
                return Err("expected a single-token edit".into());
            };
            assert_eq!(checked.files()["renovate.json5"], expected);
            assert_eq!(migrate(input)?, migrate(expected)?);
        }
        Ok(())
    }

    #[test]
    fn annotated_rewrites_fail_closed_outside_one_token() -> Result<(), String> {
        for input in [
            "{/* @GENERATED */separateMajorReleases:true}",
            "{/* Do not edit */packages:[]}",
            "{/* keep */separateMajorReleases:true,separatePatchReleases:false}",
            "{/* keep */packages:[{packageName:'a'}]}",
            "{/* keep */separateMajorReleases:true,stabilityDays:1}",
            "{/* packages packages packages packages */packages:[]}",
            "{/* keep */packageRules:[{matchPackageNames:['demo'],separatePatchReleases:false}]}",
        ] {
            assert!(matches!(
                inspect("renovate.json5", input)?,
                Decision::ReviewComments
            ));
        }
        Ok(())
    }
}
