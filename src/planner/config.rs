//! Offline configuration resolution. Preset names never grant network or file access.
mod custom;
mod ecosystems;
mod file_patterns;
mod groups;
mod managers;
mod monorepos;
mod recommended;
use super::Config;
pub(super) use file_patterns::normalize as normalize_patterns;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

// These standalone presets predate slug suffixes in local plan labels.
// Retain their upstream identities even when showing a short label.
fn legacy_slug(name: &str) -> Option<&'static str> {
    Some(match name {
        "group:all" => "all",
        "group:allNonMajor" => "all-minor-patch",
        "group:apiPlatform" => "api-platform",
        "group:glimmer" => "glimmer",
        "group:goOpenapi" => "go-openapi",
        "group:illuminate" => "illuminate",
        "group:primer" => "primer",
        "group:stylelint" => "stylelint",
        "group:symfony" => "symfony",
        _ => return None,
    })
}

fn preset(name: &str) -> Option<Value> {
    let mut value = definition(name)?;
    if let Some(slug) = legacy_slug(name) {
        value["packageRules"][0]["groupSlug"] = json!(slug);
        if name == "group:all" {
            value["groupSlug"] = json!(slug);
        }
    }
    Some(value)
}

fn definition(name: &str) -> Option<Value> {
    if let Some(zone) = name
        .strip_prefix(":timezone(")
        .and_then(|v| v.strip_suffix(')'))
    {
        super::time::Zone::parse(zone)?;
        return Some(json!({"timezone": zone}));
    }
    if let Some(package) = name
        .strip_prefix(":doNotPinPackage(")
        .and_then(|s| s.strip_suffix(')'))
    {
        // Only a single literal package identity is accepted. Do not
        // interpolate matcher syntax or parse additional preset arguments.
        if !crate::lockfile::package_name(package) {
            return None;
        }
        return Some(json!({"packageRules":[{
            "matchPackageNames":[package],"rangeStrategy":"replace"
        }]}));
    }
    if let Some(args) = name
        .strip_prefix(":group(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let (selector, label) = args.split_once(',')?;
        if selector.trim().is_empty() || label.trim().is_empty() || label.contains(',') {
            return None;
        }
        return Some(
            json!({"packageRules":[{"extends":[selector.trim()],"groupName":label.trim()}]}),
        );
    }
    Some(match name {
        "renovo:recommendedGroups" => return recommended::projection(),
        ":npm" | ":gomod" | ":meteor" => json!({(name.strip_prefix(':')?):{"enabled":true}}),
        ":docker" => json!({"docker-compose":{"enabled":true},"dockerfile":{"enabled":true}}),
        ":enablePreCommit" => json!({"pre-commit":{"enabled":true}}),
        ":includeNodeModules" => json!({"ignorePaths":[]}),
        "docker:disable" => json!({
            "circleci":{"enabled":false},
            "docker-compose":{"enabled":false},
            "dockerfile":{"enabled":false}
        }),
        "docker:disableMajor" | "docker:enableMajor" => json!({"packageRules":[{
            "matchDatasources":["docker"],"matchUpdateTypes":["major"],
            "enabled":name == "docker:enableMajor"
        }]}),
        "helpers:disableTypesNodeMajor" => json!({"packageRules":[{
            "matchPackageNames":["@types/node"],"matchUpdateTypes":["major"],"enabled":false
        }]}),
        "customManagers:biomeVersions" => json!({"customManagers":[{
            "customType":"jsonata","datasourceTemplate":"npm","depNameTemplate":"@biomejs/biome",
            "fileFormat":"json","matchStrings":[crate::custom::BIOME_EXPRESSION],
            "managerFilePatterns":["**/biome.json","**/.biome.json","**/biome.jsonc","**/.biome.jsonc"]
        }]}),
        key if key.starts_with("customManagers:") => {
            return custom::lookup(key.strip_prefix("customManagers:")?);
        }
        "schedule:daily" => json!({"schedule":["* 0-3 * * *"]}),
        "schedule:earlyMondays" => json!({"schedule":["* 0-3 * * 1"]}),
        "schedule:weekly" => json!({"extends":["schedule:earlyMondays"]}),
        "schedule:monthly" => json!({"schedule":["* 0-3 1 * *"]}),
        "schedule:nonOfficeHours" => json!({"schedule":["* 0-4,22-23 * * 1-5","* * * * 0,6"]}),
        "schedule:officeHours" => json!({"schedule":["* 8-17 * * 1-5"]}),
        "schedule:quarterly" => json!({"schedule":["* * 1 */3 *"]}),
        "schedule:weekdays" => json!({"schedule":["* * * * 1-5"]}),
        "schedule:weekends" => json!({"schedule":["* * * * 0,6"]}),
        "schedule:yearly" => json!({"schedule":["* * 1 */12 *"]}),
        "packages:angularJs" => {
            json!({"matchPackageNames":["angular","angular-animate","angular-scroll","angular-sanitize"]})
        }
        "packages:atlaskit" => json!({"matchPackageNames":["@atlaskit/**"]}),
        "packages:eslint" => {
            json!({"matchPackageNames":["*/eslint-plugin","@babel/eslint-parser","@eslint/**","@eslint-community/**","@stylistic/eslint-plugin**","@types/eslint","@types/eslint__**","@typescript-eslint/**","babel-eslint","eslint**","typescript-eslint"]})
        }
        "packages:react" => {
            json!({"matchDatasources":["npm"],"matchPackageNames":["@types/react**","react**"]})
        }
        "packages:stylelint" => json!({"matchPackageNames":["stylelint**"]}),
        "packages:vite" => {
            json!({"matchDatasources":["npm"],"matchPackageNames":["vite","**vite-plugin**","@vitejs/**"]})
        }
        "group:atlaskit" => {
            json!({"packageRules":[{"extends":["packages:atlaskit"],"groupName":"Atlassian Atlaskit packages"}]})
        }
        "group:stylelint" => {
            json!({"packageRules":[{"extends":["packages:stylelint"],"groupName":"stylelint packages","separateMajorMinor":false}]})
        }
        "group:vite" => {
            json!({"packageRules":[{"extends":["packages:vite"],"groupName":"Vite packages"}]})
        }
        "group:react" => {
            json!({"packageRules":[{"matchPackageNames":["@types/react","@types/react-dom","@types/react-is"],"groupName":"react monorepo"}]})
        }
        "group:puppeteer" => {
            json!({"packageRules":[{"matchDatasources":["npm"],"matchPackageNames":["puppeteer","puppeteer-core"],"groupName":"Puppeteer"}]})
        }
        "group:jestPlusTypes" => {
            json!({"packageRules":[{"matchPackageNames":["@types/jest"],"groupName":"jest monorepo","matchUpdateTypes":["digest","patch","minor","major"]}]})
        }
        "group:all" => json!({
            "groupName":"all dependencies","separateMajorMinor":false,
            "packageRules":[{"matchPackageNames":["*"],"groupName":"all dependencies"}]
        }),
        "group:allNonMajor" => json!({"packageRules":[{
            "matchPackageNames":["*"],"matchUpdateTypes":["minor","patch"],
            "groupName":"all non-major dependencies"
        }]}),
        "group:githubArtifactActions" => json!({"packageRules":[{
            "matchManagers":["github-actions"],
            "matchPackageNames":["actions/download-artifact","actions/upload-artifact"],
            "matchUpdateTypes":["major"],"groupName":"GitHub Artifact Actions"
        }]}),
        ":ignoreModulesAndTests" => {
            // Keep the pinned path lists in order. NuGet retains test folders.
            let common = [
                "**/node_modules/**",
                "**/bower_components/**",
                "**/vendor/**",
                "**/examples/**",
            ];
            let tests = ["**/__tests__/**", "**/test/**", "**/tests/**"];
            let fixtures = [
                "**/__fixtures__/**",
                "**/.mise/locks/**",
                "**/.config/mise/locks/**",
            ];
            let paths = [common.as_slice(), &tests, &fixtures].concat();
            let nuget = [common.as_slice(), &fixtures].concat();
            json!({"ignorePaths":paths,"nuget":{"ignorePaths":nuget}})
        }
        ":preserveSemverRanges" => {
            json!({"packageRules":[{"matchPackageNames":["*"],"rangeStrategy":"replace"}]})
        }
        ":disableRenovate" => json!({"enabled":false}),
        ":enableRenovate" => json!({"enabled":true}),
        ":disableDigestUpdates" => json!({"digest":{"enabled":false}}),
        ":disableMajorUpdates" => json!({"major":{"enabled":false}}),
        // Preserve the upstream scope. Unknown dependency sections must fail
        // through the same manifest checks as explicit matchDepTypes rules.
        ":disableDevDependencies" => json!({"packageRules":[{
            "matchDepTypes":["devDependencies","dev-dependencies","dev"],"enabled":false
        }]}),
        ":disablePeerDependencies" => json!({"packageRules":[{
            "matchDepTypes":["peerDependencies"],"enabled":false
        }]}),
        ":widenPeerDependencies" => json!({"packageRules":[{
            "matchDepTypes":["peerDependencies"],"rangeStrategy":"widen"
        }]}),
        ":separateMajorReleases" => json!({"separateMajorMinor":true}),
        ":combinePatchMinorReleases" => json!({"separateMinorPatch":false}),
        ":separatePatchReleases" => json!({"separateMinorPatch":true}),
        ":separateMultipleMajorReleases" => {
            json!({"separateMajorMinor":true,"separateMultipleMajor":true})
        }
        ":separateMultipleMinorReleases" => json!({"separateMultipleMinor":true}),
        ":ignoreUnstable" => json!({"ignoreUnstable":true}),
        _ => {
            return groups::lookup(name)
                .or_else(|| ecosystems::lookup(name.strip_prefix("group:")?));
        }
    })
}

// The pinned schema only allows scalar shorthand on some list options.
// Normalize before inheritance to avoid replacing a selector with a string.
fn append(target: &mut Map<String, Value>, key: String, value: Value) -> Result<(), String> {
    let objects = matches!(key.as_str(), "packageRules" | "customManagers");
    let entries = match value {
        Value::Array(list) => list,
        Value::String(_) if !objects && key != "ignoreDeps" && key != "matchJsonata" => vec![value],
        _ => return Err("expected mergeable array".into()),
    };
    if entries.iter().any(|e| {
        if objects {
            !e.is_object()
        } else {
            !e.is_string()
        }
    }) {
        return Err("invalid mergeable array entry".into());
    }
    let Value::Array(previous) = target.entry(key).or_insert_with(|| json!([])) else {
        return Err("invalid mergeable array".into());
    };
    if previous.len() + entries.len() > 4096 {
        return Err("too many configuration entries".into());
    }
    previous.extend(entries);
    Ok(())
}

// Validate shapes before replacement so a later layer cannot mask malformed
// values. The typed Config and Rule decoders check scope and compile matchers.
fn validate_replacement(key: &str, value: &Value) -> Result<(), String> {
    let valid = match key {
        "enabledManagers" | "ignorePaths" | "includePaths" | "matchFileNames" => value
            .as_array()
            .is_some_and(|v| v.len() <= 4096 && v.iter().all(Value::is_string)),
        "schedule" => {
            value.is_string()
                || value
                    .as_array()
                    .is_some_and(|v| v.iter().all(Value::is_string))
        }
        "groupSingleUpdates" | "updateInternalDeps" => value.is_boolean(),
        "rangeStrategy" => matches!(value.as_str(), Some("auto" | "replace" | "bump" | "pin")),
        "matchCurrentAge" | "matchCurrentVersion" | "matchCurrentValue" | "versioning" => {
            value.is_string()
        }
        "enabled"
        | "separateMajorMinor"
        | "separateMultipleMajor"
        | "separateMultipleMinor"
        | "separateMinorPatch"
        | "ignoreUnstable" => value.is_null() || value.is_boolean(),
        "minimumReleaseAgeBehaviour" => value.as_str() == Some("timestamp-required"),
        "minimumReleaseAge" | "minimumReleaseAgeBuffer" => {
            value.is_null() || serde_json::from_value::<super::Age>(value.clone()).is_ok()
        }
        "timezone" => {
            value.is_null() || value.as_str().and_then(super::time::Zone::parse).is_some()
        }
        "groupName" | "groupSlug" | "allowedVersions" | "$schema" => {
            value.is_null() || value.is_string()
        }
        "minimumGroupSize" => value.is_null() || value.is_u64(),
        _ => false,
    };
    valid
        .then_some(())
        .ok_or_else(|| "unsupported option or invalid option shape".into())
}

// branchifyUpgrades treats a literal empty groupName as an explicit reset.
// Keep the key so it clears inherited labels. Whitespace and templates are
// truthy before rendering and must retain their original identities.
fn normalize_label(key: &str, value: &mut Value) {
    if key == "groupName" && value.as_str() == Some("") {
        *value = Value::Null;
    }
}

pub(super) fn manager_key(name: &str) -> bool {
    managers::IDS.binary_search(&name).is_ok()
}

fn merge(target: &mut Map<String, Value>, source: Map<String, Value>) -> Result<(), String> {
    for (key, mut value) in source {
        match key.as_str() {
            "packageRules" | "customManagers" | "description" | "ignoreDeps" | "matchJsonata"
            | "matchCategories" | "matchDatasources" | "matchDepNames" | "matchDepTypes"
            | "matchManagers" | "matchPackageNames" | "matchSourceUrls" | "matchUpdateTypes" => {
                append(target, key, value)?
            }
            name if manager_key(name) => {
                let npm_like = matches!(name, "npm" | "bun");
                let npm = name == "npm";
                let Value::Object(options) = value else {
                    return Err("invalid manager options".into());
                };
                // Retain even an empty object so Rule rejects misplaced blocks.
                let Value::Object(previous) = target.entry(key).or_insert_with(|| json!({})) else {
                    return Err("invalid manager options".into());
                };
                for (field, entry) in options {
                    match field.as_str() {
                        "ignoreDeps" => append(previous, field, entry)?,
                        "enabled" if entry.is_boolean() => {
                            previous.insert(field, entry);
                        }
                        "rangeStrategy" if !npm_like || entry.as_str() == Some("pin") => {
                            return Err("unsupported manager range strategy".into());
                        }
                        "updateInternalDeps" if !npm => {
                            return Err("unsupported manager option".into());
                        }
                        "timezone" if entry.is_string() => {
                            validate_replacement(&field, &entry)?;
                            previous.insert(field, entry);
                        }
                        "schedule" if entry.is_null() => {
                            // An explicit manager null clears the inherited window.
                            previous.insert(field, json!([]));
                        }
                        "includePaths"
                        | "ignorePaths"
                        | "rangeStrategy"
                        | "updateInternalDeps"
                        | "groupSingleUpdates"
                        | "schedule"
                        | "minimumReleaseAge"
                        | "minimumReleaseAgeBuffer" => {
                            validate_replacement(&field, &entry)?;
                            previous.insert(field, entry);
                        }
                        _ => return Err("unsupported manager option".into()),
                    }
                }
            }
            "major" | "minor" | "patch" | "digest" | "pinDigest" => {
                let Value::Object(mut options) = value else {
                    return Err("expected update-type options".into());
                };
                let semver_kind = matches!(key.as_str(), "major" | "minor" | "patch");
                let Value::Object(previous) = target.entry(key).or_insert_with(|| json!({})) else {
                    return Err("invalid update-type options".into());
                };
                for (field, entry) in &mut options {
                    if semver_kind
                        && (matches!(field.as_str(), "groupSingleUpdates" | "schedule")
                            || (field == "minimumGroupSize" && entry.is_u64()))
                    {
                        validate_replacement(field, entry)?;
                        continue;
                    }
                    if !matches!(
                        field.as_str(),
                        "enabled"
                            | "groupName"
                            | "groupSlug"
                            | "minimumReleaseAge"
                            | "minimumReleaseAgeBehaviour"
                            | "minimumReleaseAgeBuffer"
                    ) {
                        return Err("unsupported update-type option".into());
                    }
                    validate_replacement(field, entry)?;
                    normalize_label(field, entry);
                }
                previous.extend(options);
            }
            "matchCurrentAge" | "matchCurrentValue" | "matchCurrentVersion"
                if target.contains_key(&key) =>
            {
                // Upstream marks these strings mergeable, but recursive merging
                // produces an object rather than a usable selector.
                return Err("ambiguous inherited current-version matcher".into());
            }
            _ => {
                validate_replacement(&key, &value)?;
                normalize_label(&key, &mut value);
                target.insert(key, value);
            }
        }
    }
    Ok(())
}

struct Resolver<'a> {
    inventory: Option<monorepos::Inventory>,
    recommended_groups: bool,
    // Resolved rules append in traversal order. Keep provenance out of
    // the user-facing schema so callers cannot forge a preset marker.
    short_labels: Vec<bool>,
    catalog: &'a BTreeMap<String, String>,
    active: Vec<String>,
    remaining: usize,
    budget: usize,
}

impl Resolver<'_> {
    fn builtin(&mut self, name: &str) -> Result<Option<Value>, String> {
        if let Some(value) = preset(name) {
            return Ok(Some(value));
        }
        if !(name.starts_with("monorepo:")
            || name.starts_with("group:") && name.ends_with("Monorepo"))
        {
            return Ok(None);
        }
        let Some(raw) = self.catalog.get("group:monorepos") else {
            return Ok(None);
        };
        // All individual references in this resolution share the same
        // immutable input. Charge its bytes exactly once and retain the
        // typed inventory only until the configuration is normalized.
        if self.inventory.is_none() {
            self.charge(raw)?;
            self.inventory = Some(monorepos::Inventory::verified(raw)?);
        }
        Ok(self
            .inventory
            .as_ref()
            .and_then(|catalog| catalog.individual(name)))
    }

    fn resolve(&mut self, data: Value) -> Result<Map<String, Value>, String> {
        self.scoped(data, &BTreeSet::new(), false)
    }

    fn scoped(
        &mut self,
        data: Value,
        inherited: &BTreeSet<String>,
        in_rule: bool,
    ) -> Result<Map<String, Value>, String> {
        let Value::Object(mut local) = data else {
            return Err("expected configuration object".into());
        };
        // Keep this read-only projection a literal, local package rule.
        // Reject an invalid layer even if a later rule would overwrite it.
        let node = local.get("versioning").and_then(Value::as_str) == Some("node-locked-pin");
        let pin = local.get("rangeStrategy").and_then(Value::as_str) == Some("pin");
        if node || pin {
            let literal = |key: &str, expected: &str| {
                local.get(key).is_some_and(|value| {
                    value.as_str() == Some(expected)
                        || value.as_array().is_some_and(|items| {
                            items.len() == 1 && items[0].as_str() == Some(expected)
                        })
                })
            };
            if !in_rule
                || !node
                || !pin
                || local.contains_key("extends")
                || !self.active.is_empty()
                || local.keys().any(|key| {
                    key.starts_with("match")
                        && !matches!(
                            key.as_str(),
                            "matchManagers"
                                | "matchDatasources"
                                | "matchPackageNames"
                                | "matchDepTypes"
                        )
                })
                || !literal("matchManagers", "npm")
                || !literal("matchDatasources", "npm")
                || !literal("matchPackageNames", "@types/node")
                || !literal("matchDepTypes", "devDependencies")
            {
                return Err(
                    "node-locked-pin requires an exact local @types/node dev package rule".into(),
                );
            }
        }
        // Upstream propagates the first nonempty list down the preset
        // tree, without merging a child's list into an inherited one.
        let own = match local.remove("ignorePresets") {
            None => BTreeSet::new(),
            Some(Value::String(name)) => BTreeSet::from([name]),
            Some(Value::Array(items)) if items.len() <= 128 => items
                .into_iter()
                .map(|v| match v {
                    Value::String(name) => Ok(name),
                    _ => Err("invalid ignored preset"),
                })
                .collect::<Result<_, _>>()?,
            _ => return Err("invalid ignored preset list".into()),
        };
        if own
            .iter()
            .any(|name| name.trim().is_empty() || name.contains("{{"))
        {
            return Err("invalid ignored preset".into());
        }
        let ignored = if inherited.is_empty() {
            &own
        } else {
            inherited
        };
        let mut output = Map::new();
        if let Some(parents) = local.remove("extends") {
            let names: Vec<String> =
                serde_json::from_value(parents).map_err(|_| "expected preset list")?;
            for name in names {
                match name.as_str() {
                    "config:recommended"
                    | "config:best-practices"
                    | "config:js-app"
                    | "config:js-lib"
                    | "group:recommended" => {
                        return Err(
                            "unsupported preset bundle requires additional upstream policies"
                                .into(),
                        );
                    }
                    _ => {}
                }
                if self.remaining == 0 {
                    return Err("too many preset expansions".into());
                }
                self.remaining -= 1;
                // The pinned parent contributes only a commit message topic.
                // Count its edge in this grouping projection without exposing
                // an empty standalone preset or opening a catalog lookup.
                if name == "group:nodeJs"
                    && self
                        .active
                        .last()
                        .is_some_and(|id| id == "group:nodeJsWithTypes")
                {
                    continue;
                }
                if ignored.contains(&name) {
                    if !self.catalog.contains_key(&name) && self.builtin(&name)?.is_none() {
                        return Err("unknown offline preset".into());
                    }
                    continue;
                }
                if !ignored.is_empty()
                    && matches!(
                        name.as_str(),
                        "renovo:recommendedGroups" | "group:monorepos"
                    )
                {
                    return Err("cannot exclude presets inside a flattened projection".into());
                }
                if self.active.contains(&name) {
                    return Err("cyclic preset inheritance".into());
                }
                if self.active.len() >= 16 {
                    return Err("too many preset expansions".into());
                }
                self.recommended_groups |= name == "renovo:recommendedGroups";
                let parent = if let Some(value) = self.builtin(&name)? {
                    value
                } else {
                    let source = self.catalog.get(&name).ok_or("unknown offline preset")?;
                    if name == "group:monorepos" {
                        self.charge(source)?;
                        monorepos::expand(source)?
                    } else {
                        self.parse(source)?
                    }
                };
                self.active.push(name);
                let resolved = self.scoped(parent, ignored, in_rule)?;
                self.active.pop();
                merge(&mut output, resolved)?;
            }
        }
        if let Some(Value::Array(rules)) = local.get_mut("packageRules") {
            if in_rule || rules.len() > 4096 {
                return Err("invalid nested package rules".into());
            }
            for rule in rules {
                // The pinned npm manager resolves auto to widen only for peers.
                // Keep root/manager strategies unchanged and validate the final
                // selector after resolving any inherited matchDepTypes entries.
                let widen = rule.get("rangeStrategy").and_then(Value::as_str) == Some("widen");
                if widen {
                    rule["rangeStrategy"] = json!("auto");
                }
                let filtered = rule.get("extends").is_some()
                    && (!ignored.is_empty() || rule.get("ignorePresets").is_some());
                let mut resolved = self.scoped(rule.take(), ignored, true)?;
                if filtered
                    && !resolved.iter().any(|(key, value)| {
                        key.starts_with("match")
                            && !value.is_null()
                            && !value.as_array().is_some_and(Vec::is_empty)
                    })
                {
                    return Err("ignored presets require a remaining rule selector".into());
                }
                if let Some(Value::Array(expressions)) = resolved.get("matchJsonata")
                    && let Some((kinds, remaining)) =
                        super::jsonata::split_update_types(expressions)
                {
                    if resolved.contains_key("matchUpdateTypes") {
                        return Err("ambiguous update type filters".into());
                    }
                    if remaining.is_empty() {
                        resolved.remove("matchJsonata");
                    } else {
                        resolved.insert("matchJsonata".into(), json!(remaining));
                    }
                    resolved.insert("matchUpdateTypes".into(), json!(kinds));
                }
                if let Some(pattern) = resolved.get_mut("matchCurrentValue") {
                    normalize_patterns(std::slice::from_mut(pattern))
                        .map_err(|_| "unsupported matchCurrentValue extglob")?;
                }
                if let Some(Value::Array(patterns)) = resolved.get_mut("matchFileNames") {
                    normalize_patterns(patterns)?;
                }
                // These selectors share Renovate's minimatch list semantics.
                // Lower after merging so inherited negations retain their scope.
                for key in [
                    "matchUpdateTypes",
                    "matchCategories",
                    "matchSourceUrls",
                    "matchPackageNames",
                    "matchDepNames",
                    "matchManagers",
                    "matchDatasources",
                    "matchDepTypes",
                ] {
                    if let Some(Value::Array(patterns)) = resolved.get_mut(key) {
                        normalize_patterns(patterns)
                            .map_err(|_| format!("unsupported {key} extglob"))?;
                    }
                }
                if widen
                    && !matches!(
                        resolved.get("matchDepTypes").and_then(Value::as_array).map(Vec::as_slice),
                        Some([section]) if section == "peerDependencies"
                    )
                {
                    return Err("widen requires only peerDependencies".into());
                }
                // A literal such as depName='sourceUrl' needs no source
                // metadata. Only actual field uses restrict rule effects.
                let needs_source_label = match resolved.get("matchJsonata") {
                    Some(raw @ Value::Array(expressions))
                        if expressions.iter().any(|item| {
                            item.as_str().is_some_and(|text| text.contains("sourceUrl"))
                        }) =>
                    {
                        let parsed: super::jsonata::Expressions =
                            serde::Deserialize::deserialize(raw)
                                .map_err(|_| "invalid source expression")?;
                        parsed.uses_source()
                    }
                    _ => false,
                };
                // These fields cannot decide how to resolve a version or
                // authorize an update.
                if (needs_source_label || resolved.contains_key("matchCurrentAge"))
                    && (!(resolved.contains_key("groupName") || resolved.contains_key("groupSlug"))
                        || resolved.keys().any(|key| {
                            !key.starts_with("match")
                                && !matches!(
                                    key.as_str(),
                                    "groupName" | "groupSlug" | "description"
                                )
                        }))
                {
                    return Err("selector supports grouping effects only".into());
                }
                self.short_labels.push(
                    self.active
                        .last()
                        .is_some_and(|name| legacy_slug(name).is_some()),
                );
                *rule = Value::Object(resolved);
            }
        }
        merge(&mut output, local)?;
        Ok(output)
    }

    fn charge(&mut self, text: &str) -> Result<(), String> {
        self.budget = self
            .budget
            .checked_sub(text.len())
            .ok_or("configuration exceeds budget")?;
        Ok(())
    }

    fn parse(&mut self, text: &str) -> Result<Value, String> {
        self.charge(text)?;
        super::document::parse(text)
    }
}

fn normalize(
    layers: &[&str],
    catalog: &BTreeMap<String, String>,
) -> Result<(Value, bool, Vec<bool>), String> {
    normalize_with(layers, catalog, |_| {})
}

fn normalize_with(
    layers: &[&str],
    catalog: &BTreeMap<String, String>,
    mut transform_layer: impl FnMut(&mut Value),
) -> Result<(Value, bool, Vec<bool>), String> {
    let mut resolver = Resolver {
        inventory: None,
        recommended_groups: false,
        short_labels: Vec::new(),
        catalog,
        active: Vec::new(),
        remaining: 128,
        budget: 1024 * 1024,
    };
    let mut output = Map::new();
    for text in layers {
        let mut data = resolver.parse(text)?;
        transform_layer(&mut data);
        merge(&mut output, resolver.resolve(data)?)?;
    }
    // Root and manager empty arrays explicitly clear inherited filters.
    // In particular, ignorePaths: [] disables the default directories.
    Ok((
        Value::Object(output),
        resolver.recommended_groups,
        resolver.short_labels,
    ))
}

// This projection is only used by the read-only inspection endpoint.
// Never register either full preset name in the executable resolver.
pub(super) fn recommended_groups(catalog: String) -> Result<Config, String> {
    use sha2::{Digest, Sha256};
    const PROJECTION: &str = r#"{
        "extends":["group:monorepos","renovo:recommendedGroups"],
        "packageRules":[
            {"groupName":"commander","matchDatasources":["npm"],"matchPackageNames":["@commander-js/extra-typings","commander"],"matchUpdateTypes":["major"]},
            {"groupName":"SimpleWebAuthn","matchDatasources":["npm"],"matchPackageNames":["@simplewebauthn/browser","@simplewebauthn/server"],"matchUpdateTypes":["major"]}
        ]
    }"#;
    let presets = BTreeMap::from([("group:monorepos".into(), catalog)]);
    let (value, _, _) = normalize(&[PROJECTION], &presets)?;
    let raw = serde_json::to_vec(&value).map_err(|_| "invalid group projection")?;
    // Pinned resolveConfigPresets output, keeping groupName rules only,
    // removing descriptions and sorting object keys. Array order is policy.
    if format!("{:x}", Sha256::digest(raw))
        != "50422a2058ab15c9d6bd8e671fef3fdc94bf879dde64a7ce71a3c6098d86b225"
    {
        return Err("recommended group projection drift".into());
    }
    serde_json::from_value(value).map_err(|_| "invalid group projection".into())
}

pub(super) fn read(layers: &[&str], catalog: &BTreeMap<String, String>) -> Result<Config, String> {
    read_with(layers, catalog, |_| {})
}

pub(super) fn read_with(
    layers: &[&str],
    catalog: &BTreeMap<String, String>,
    transform_layer: impl FnMut(&mut Value),
) -> Result<Config, String> {
    let (mut value, projected, short_labels) = normalize_with(layers, catalog, transform_layer)?;
    // Extract only the known root manager keys. The derived decoder must
    // still reject unknown fields, including a serialized "managers" map.
    let root = value
        .as_object_mut()
        .ok_or("expected configuration object")?;
    let mut scoped = BTreeMap::new();
    for &name in managers::IDS {
        if let Some(raw) = root.remove(name) {
            let options = serde_json::from_value(raw).map_err(|_| "invalid manager options")?;
            scoped.insert(name, options);
        }
    }
    let root_versioning_explicit = root.contains_key("versioning");
    let mut config: Config =
        serde_json::from_value(value).map_err(|e| format!("invalid config: {e}"))?;
    if config.package_rules.len() != short_labels.len() {
        return Err("inconsistent package rule provenance".into());
    }
    for (rule, short) in config.package_rules.iter_mut().zip(short_labels) {
        if short && let super::Setting::Explicit(Some(slug)) = &mut rule.group_slug {
            slug.short_label = true;
        }
    }
    config.managers = scoped;
    config.projected_groups = projected;
    config.root_versioning_explicit = root_versioning_explicit;
    if config.package_rules.iter().any(|rule| {
        rule.versioning.is_some()
            && (rule.match_current_version.is_some() || rule.match_update_types.is_some())
    }) {
        return Err("versioning must be selected before classifying versions".into());
    }
    if config
        .package_rules
        .iter()
        .any(|rule| rule.range_strategy.is_some() && rule.match_update_types.is_some())
    {
        return Err("rangeStrategy cannot be combined with matchUpdateTypes".into());
    }
    if config
        .package_rules
        .iter()
        .any(|rule| rule.ignore_deps.is_some() && rule.match_update_types.is_some())
    {
        return Err("ignoreDeps cannot be combined with matchUpdateTypes".into());
    }
    Ok(config)
}

// Bound recursion before the recursive JSON5 parser runs. Delimiters in literals
// and comments do not contribute to depth. Syntax validation stays with JSON5.
// Also signal comments to callers that require lossless annotations.
pub(super) fn check_depth(source: &str) -> Result<bool, String> {
    let mut comments = false;
    let mut depth = 0_u8;
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '[' => {
                depth += 1;
                if depth > 32 {
                    return Err("configuration nesting limit exceeded".into());
                }
            }
            '}' | ']' => depth = depth.saturating_sub(1),
            '"' | '\'' => {
                while let Some(c) = chars.next() {
                    if c == ch {
                        break;
                    }
                    if c == '\\' {
                        chars.next();
                    }
                }
            }
            '/' if chars.next_if_eq(&'/').is_some() => {
                comments = true;
                for c in chars.by_ref() {
                    if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                        break;
                    }
                }
            }
            '/' if chars.next_if_eq(&'*').is_some() => {
                comments = true;
                while let Some(c) = chars.next() {
                    if c == '*' && chars.next_if_eq(&'/').is_some() {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(comments)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_layer_transform_preserves_input_byte_and_depth_limits() -> Result<(), String> {
        let catalog = BTreeMap::new();
        let root = "{minimumReleaseAgeBehaviour:'timestamp-optional'}";
        let mut at_limit = String::from(root);
        at_limit.extend(std::iter::repeat_n(' ', 1024 * 1024 - root.len()));
        let mut calls = 0;
        let mut transform = |layer: &mut Value| {
            assert_eq!(layer["minimumReleaseAgeBehaviour"], "timestamp-optional");
            layer["minimumReleaseAgeBehaviour"] = json!("timestamp-required");
            calls += 1;
        };
        read_with(&[&at_limit], &catalog, &mut transform)?;

        let mut oversized = at_limit;
        oversized.push(' ');
        assert_eq!(
            read_with(&[&oversized], &catalog, &mut transform)
                .err()
                .as_deref(),
            Some("configuration exceeds budget")
        );

        let nested = format!(
            "{{minimumReleaseAgeBehaviour:'timestamp-optional',description:{}null{}}}",
            "[".repeat(32),
            "]".repeat(32)
        );
        assert_eq!(
            read_with(&[&nested], &catalog, &mut transform)
                .err()
                .as_deref(),
            Some("configuration nesting limit exceeded")
        );
        assert_eq!(calls, 1);
        Ok(())
    }

    #[test]
    fn manager_presets_merge_their_own_switch_only() -> Result<(), String> {
        let base = "{npm:{enabled:false,ignoreDeps:['local']},nuget:{enabled:false}}";
        let toggles = "{extends:[':npm',':gomod',':docker',':meteor',':enablePreCommit']}";
        let catalog = BTreeMap::new();
        let policy = read(&[base, toggles], &catalog)?;
        for name in [
            "npm",
            "gomod",
            "dockerfile",
            "docker-compose",
            "meteor",
            "pre-commit",
        ] {
            assert_eq!(policy.managers[name].enabled, Some(true), "{name}");
        }
        assert_eq!(policy.managers["nuget"].enabled, Some(false));
        assert_eq!(policy.managers["npm"].ignore_deps, ["local"]);
        let reversed = read(&[toggles, base], &catalog)?;
        assert_eq!(reversed.managers["npm"].enabled, Some(false));
        let reset = normalize(&["{extends:[':includeNodeModules']}"], &catalog)?.0;
        assert_eq!(reset["ignorePaths"], json!([]));
        Ok(())
    }

    #[test]
    fn docker_disable_has_asymmetric_manager_scope() -> Result<(), String> {
        let catalog = BTreeMap::new();
        let base = "{circleci:{enabled:true,ignoreDeps:['internal']},npm:{enabled:true}}";
        for (source, docker, circleci) in [
            ("{extends:[':docker','docker:disable']}", false, false),
            ("{extends:['docker:disable',':docker']}", true, false),
            (
                "{extends:['docker:disable'],circleci:{enabled:true}}",
                false,
                true,
            ),
        ] {
            let policy = read(&[base, source], &catalog)?;
            for name in ["dockerfile", "docker-compose"] {
                assert_eq!(policy.managers[name].enabled, Some(docker));
            }
            assert_eq!(policy.managers["circleci"].enabled, Some(circleci));
            assert_eq!(policy.managers["circleci"].ignore_deps, ["internal"]);
            assert_eq!(policy.managers["npm"].enabled, Some(true));
        }
        Ok(())
    }

    #[test]
    fn node_group_keeps_its_parent_edge_within_the_projection() -> Result<(), String> {
        let parent = "group:nodeJs";
        let child = "group:nodeJsWithTypes";
        let catalog = BTreeMap::new();
        assert!(read(&["{extends:['group:nodeJs']}"], &catalog).is_err());
        for ignored in [vec![], vec![parent]] {
            let policy = json!({"extends":[child], "ignorePresets":ignored}).to_string();
            assert_eq!(read(&[&policy], &catalog)?.package_rules.len(), 2);
        }
        let scoped = BTreeMap::from([(parent.into(), "{enabled:false}".into())]);
        let source = "{extends:['group:nodeJsWithTypes']}";
        assert_eq!(read(&[source], &scoped)?.enabled, None);
        let at_limit = json!({"extends":vec![child;64]}).to_string();
        assert_eq!(normalize(&[&at_limit], &catalog)?.2.len(), 128);
        let over = json!({"extends":vec![child;65]}).to_string();
        assert!(normalize(&[&over], &catalog).is_err());
        Ok(())
    }

    #[test]
    fn short_labels_preserve_all_nine_standalone_slug_identities() -> Result<(), String> {
        for (preset, datasource, package, slug) in [
            ("all", "npm", "a", "all"),
            ("allNonMajor", "npm", "a", "all-minor-patch"),
            ("primer", "npm", "@primer/react", "primer"),
            (
                "apiPlatform",
                "packagist",
                "api-platform/core",
                "api-platform",
            ),
            ("glimmer", "npm", "@glimmer/component", "glimmer"),
            (
                "goOpenapi",
                "go",
                "github.com/go-openapi/spec",
                "go-openapi",
            ),
            ("illuminate", "packagist", "illuminate/db", "illuminate"),
            ("stylelint", "npm", "stylelint", "stylelint"),
            ("symfony", "packagist", "symfony/console", "symfony"),
        ] {
            let catalog = BTreeMap::from([(
                "org:group".into(),
                json!({
                    "extends":[format!("group:{preset}")]
                })
                .to_string(),
            )]);
            let config = read(
                &[
                    "{packageRules:[{matchPackageNames:['before'],groupName:'before',groupSlug:'before'}]}",
                    "{extends:['org:group'],packageRules:[{matchPackageNames:['after'],groupName:'after',groupSlug:'after'}]}",
                ],
                &catalog,
            )?;
            let dep = crate::Dependency {
                manager: match datasource {
                    "go" => "gomod",
                    "packagist" => "composer",
                    _ => "npm",
                }
                .into(),
                datasource: datasource.into(),
                name: package.into(),
                current: "1.0.0".into(),
                file: String::new(),
            };
            let policy = config.policy(&dep, "patch", None, None, None);
            let key = policy.named_key(&dep, "patch", package, None)?;
            assert_eq!(key.slug.as_deref(), Some(slug), "{preset}");
            assert_eq!(policy.key(&dep, "patch")?.slug, None);
            let origins = config
                .package_rules
                .iter()
                .map(|rule| {
                    rule.group_slug
                        .resolve(None)
                        .is_some_and(|value| value.short_label)
                })
                .collect::<Vec<_>>();
            assert_eq!(origins, [false, true, false], "{preset}");
        }
        Ok(())
    }

    #[test]
    fn pinned_package_selectors_preserve_inheritance_and_order() -> Result<(), String> {
        use sha2::{Digest, Sha256};
        let ids = [
            "angularJs",
            "apollographql",
            "atlaskit",
            "emberTemplateLint",
            "eslint",
            "gatsby",
            "googleapis",
            "jsTest",
            "jsUnitTest",
            "linters",
            "mapbox",
            "phpLinters",
            "phpUnitTest",
            "postcss",
            "react",
            "stylelint",
            "test",
            "tslint",
            "unitTest",
            "vite",
            "vitePlus",
        ];
        let mut selectors = BTreeMap::new();
        for id in ids {
            let name = format!("packages:{id}");
            selectors.insert(name.clone(), preset(&name).ok_or("missing selector")?);
        }
        // scripts/group_catalog_oracle.py hashes the pinned module before expansion.
        let data = serde_json::to_vec(&selectors).map_err(|_| "invalid selector")?;
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            "98f86661b3276c899bb1bb7af2c0035c0e5857f6296015ea146b8b8b7e2e9fd0"
        );
        let filtered = "{ignorePresets:['packages:unitTest'],packageRules:[
            {extends:['packages:test'],matchPackageNames:['local'],groupName:'tests'}]}";
        let (value, _, _) = normalize(&[filtered], &BTreeMap::new())?;
        assert_eq!(
            value["packageRules"][0]["matchPackageNames"],
            json!(["local"])
        );
        Ok(())
    }

    #[test]
    fn alternatives_keep_package_and_local_names_distinct() -> Result<(), String> {
        let catalog = BTreeMap::from([(
            "local:shared".into(),
            "{matchPackageNames:['@scope/@(core|tools)'],matchManagers:'@(NPM|bun)'}".into(),
        )]);
        let source = "{
            packageRules:[{
                extends:['local:shared'],
                matchPackageNames:'!@scope/@(tools|docs)',
                matchDepNames:'alias-@(one|two)',
                matchDatasources:'@(npm|crate)',
                matchDepTypes:'@(dependencies|devDependencies)',
                enabled:false
            }]
        }";
        let config = read(&[source], &catalog)?;
        let rule = &config.package_rules[0];
        let mut dep = crate::Dependency {
            current: "1.0.0".into(),
            datasource: "npm".into(),
            file: "package.json".into(),
            manager: "npm".into(),
            name: "@scope/core".into(),
        };
        assert!(rule.matches(&dep, None, "alias-one", Some("dependencies")));
        assert!(!rule.matches(&dep, None, "alias-three", Some("dependencies")));
        assert!(!rule.matches(&dep, None, "alias-two", Some("peerDependencies")));
        assert!(!rule.matches(&dep, None, "alias-one", None));
        dep.name = "@scope/tools".into();
        assert!(!rule.matches(&dep, None, "alias-one", Some("dependencies")));
        Ok(())
    }

    #[test]
    fn alternatives_on_source_hosts_and_categories_require_both_facts() -> Result<(), String> {
        let source = r#"{
            packageRules:[{
                matchCategories:'@(JS|rust)',
                matchSourceUrls:['https://@(github.com|gitlab.com)/example/@(core|tools)',
                                 '!https://github.com/example/tools'],
                groupName:'selected'
            }]
        }"#;
        let config = read(&[source], &BTreeMap::new())?;
        let rule = &config.package_rules[0];
        let mut dep = crate::Dependency {
            current: "1.0.0".into(),
            datasource: "npm".into(),
            file: "package.json".into(),
            manager: "npm".into(),
            name: "demo".into(),
        };
        let matches = |dep: &crate::Dependency, url| rule.matches(dep, url, "demo", None);
        assert!(matches(&dep, Some("https://github.com/example/core")));
        assert!(matches(&dep, Some("https://gitlab.com/example/tools")));
        assert!(!matches(&dep, Some("https://github.com/example/tools")));
        assert!(!matches(
            &dep,
            Some("https://github.com/example/core/other")
        ));
        assert!(!matches(&dep, None));
        dep.manager = "dockerfile".into();
        assert!(!matches(&dep, Some("https://github.com/example/core")));
        Ok(())
    }

    #[test]
    fn current_value_alternatives_match_the_declaration_before_resolution() -> Result<(), String> {
        for (pattern, selected) in [
            ("@(1.0.0|2.0.0)", [true, true, false]),
            ("!@(1.0.0|2.0.0)", [false, false, true]),
            ("1.@(0|1).0", [true, false, false]),
            ("v@(1.0.0|2.0.0)", [false, false, true]),
        ] {
            let source = json!({"packageRules":[{"matchCurrentValue":pattern,"enabled":false}]});
            let config = read(&[&source.to_string()], &BTreeMap::new())?;
            let matcher = config.package_rules[0]
                .match_current_value
                .as_ref()
                .unwrap();
            assert_eq!(
                ["1.0.0", "2.0.0", "v1.0.0"].map(|text| matcher.matches(text)),
                selected
            );
        }
        Ok(())
    }

    #[test]
    fn unsupported_selector_alternatives_fail_during_resolution() {
        for key in [
            "matchCurrentValue",
            "matchCategories",
            "matchSourceUrls",
            "matchPackageNames",
            "matchDepNames",
            "matchManagers",
            "matchDatasources",
            "matchDepTypes",
        ] {
            for pattern in ["@(a|)", "@(a|b*)", "@(a|@(b|c))"] {
                let source = json!({"packageRules":[{(key):pattern, "enabled":false}]});
                assert!(read(&[&source.to_string()], &BTreeMap::new()).is_err());
            }
        }
    }

    // Captured from mergeChildConfig and resolveConfigPresets at the inventory
    // revision. Keep duplicate datasource selectors to detect accidental dedup.
    #[test]
    fn merged_shapes_match_pinned_renovate() -> Result<(), String> {
        let mut resolver = Resolver {
            inventory: None,
            recommended_groups: false,
            short_labels: Vec::new(),
            catalog: &BTreeMap::new(),
            active: vec![],
            remaining: 128,
            budget: 1024 * 1024,
        };
        let selectors = resolver.resolve(json!({"extends":["packages:react","packages:vite"]}))?;
        assert_eq!(
            Value::Object(selectors),
            json!({
                "matchDatasources":["npm","npm"],
                "matchPackageNames":["@types/react**","react**","vite","**vite-plugin**","@vitejs/**"]
            })
        );

        let mut root=resolver.resolve(json!({
            "ignoreDeps":["alpha"],"enabledManagers":["npm"],"includePaths":["a"],
            "ignorePaths":["b"],"schedule":["* 1 * * *"],"major":{"enabled":false,"groupName":"first"}
        }))?;
        merge(
            &mut root,
            resolver.resolve(json!({
                "ignoreDeps":["beta"],"enabledManagers":["cargo"],"includePaths":["c"],
                "ignorePaths":["d"],"schedule":["* 2 * * *"],"major":{"groupName":"last"}
            }))?,
        )?;
        assert_eq!(
            Value::Object(root),
            json!({
                "ignoreDeps":["alpha","beta"],"enabledManagers":["cargo"],"includePaths":["c"],
                "ignorePaths":["d"],"schedule":["* 2 * * *"],"major":{"enabled":false,"groupName":"last"}
            })
        );

        let mut rule=resolver.resolve(json!({"description":"parent","matchFileNames":["first"],"matchPackageNames":"a","matchManagers":"cargo"}))?;
        merge(&mut rule, resolver.resolve(json!({"description":["child"],"matchFileNames":["last"],"matchPackageNames":["b"],"matchManagers":["npm"]}))?)?;
        assert_eq!(
            Value::Object(rule),
            json!({"description":["parent","child"],"matchFileNames":["last"],"matchPackageNames":["a","b"],"matchManagers":["cargo","npm"]})
        );
        Ok(())
    }
}

#[cfg(test)]
mod path_tests {
    use crate::{Dependency, planner::plan_with_diagnostics};
    use std::collections::BTreeMap;

    // Pinned resolveConfigPresets + getManagerConfig + getFilteredFileList.
    // Missing releases make it observable whether the planner reached lookup.
    fn retained(extra: &str, manager: &str, path: &str) -> Result<bool, String> {
        let config = format!("{{extends:[':ignoreModulesAndTests'],{extra}}}");
        let dep = Dependency {
            manager: manager.into(),
            datasource: if manager == "cargo" { "crate" } else { "nuget" }.into(),
            name: "example".into(),
            current: "1.0.0".into(),
            file: format!("{path}/manifest"),
        };
        let (_, warnings) = plan_with_diagnostics(&config, &[dep], &BTreeMap::new())?;
        Ok(!warnings.is_empty())
    }

    #[test]
    fn recommended_ignore_paths_keep_nuget_tests_only_by_manager() -> Result<(), String> {
        for manager in ["cargo", "nuget", "paket"] {
            for path in [
                "node_modules",
                "bower_components",
                "vendor",
                "examples",
                "__fixtures__",
                ".mise/locks",
                ".config/mise/locks",
                "nested/vendor",
                "nested/.config/mise/locks",
            ] {
                assert!(!retained("", manager, path)?, "{manager} {path}");
            }
            for path in ["__tests__", "test", "tests", ".hidden/tests"] {
                assert_eq!(
                    retained("", manager, path)?,
                    manager == "nuget",
                    "{manager} {path}"
                );
            }
            for path in ["TESTS", "Test", "testing", "anothervendor", "src", "fuzz"] {
                assert!(retained("", manager, path)?, "{manager} {path}");
            }
        }
        Ok(())
    }

    #[test]
    fn explicit_paths_override_the_corresponding_scope_only() -> Result<(), String> {
        assert!(retained("ignorePaths:[]", "cargo", "vendor")?);
        assert!(!retained("ignorePaths:[]", "nuget", "vendor")?);
        assert!(!retained("nuget:{ignorePaths:[]}", "cargo", "vendor")?);
        assert!(retained("nuget:{ignorePaths:[]}", "nuget", "vendor")?);
        assert!(!retained("nuget:{ignorePaths:['src/**']}", "nuget", "src")?);
        assert!(retained("nuget:{ignorePaths:['src/**']}", "cargo", "src")?);
        for bad in [
            "nuget:{ignorePaths:[false]}",
            "nuget:{enabled:'false'}",
            "nuget:{enabled:null}",
            "nuget:[]",
        ] {
            assert!(retained(bad, "cargo", "src").is_err());
        }
        Ok(())
    }

    #[test]
    fn manager_toggle_is_local_and_cannot_override_the_allowlist() -> Result<(), String> {
        assert!(!retained("nuget:{enabled:false}", "nuget", "src")?);
        assert!(retained("nuget:{enabled:false}", "cargo", "src")?);
        assert!(retained("nuget:{enabled:true}", "nuget", "src")?);
        assert!(!retained(
            "enabledManagers:['cargo'],nuget:{enabled:true}",
            "nuget",
            "src"
        )?);
        Ok(())
    }
}

#[cfg(test)]
mod scoped_ignore_tests {
    use crate::{Dependency, planner::plan_with_sources};
    use std::collections::BTreeMap;

    const CONFIG: &str = r#"{
        ignoreDeps:['root'],
        packageRules:[
          {matchManagers:['npm'],matchDatasources:['npm'],ignoreDeps:['widget','tool*']},
          {matchSourceUrls:['https://github.com/org/**','!https://github.com/org/skip'],ignoreDeps:['helper']},
          {matchManagers:['custom.regex'],ignoreDeps:['manual']},
          {matchManagers:['npm'],ignoreDeps:[],enabled:true}
        ]
    }"#;

    #[test]
    fn pinned_pre_lookup_rules_skip_only_exact_names() -> Result<(), String> {
        // Observed by applying the pinned pre-lookup rules and checking
        // membership in the merged ignoreDeps list as fetch.lookup does.
        for (manager, name, source, ignored) in [
            ("npm", "widget", None, true),
            ("npm", "Widget", None, false),
            ("npm", "tools", None, false),
            ("bun", "widget", None, false),
            ("npm", "helper", Some("https://github.com/org/repo"), true),
            ("npm", "helper", Some("https://github.com/org/skip"), false),
            ("npm", "helper", None, false),
            ("custom.regex", "manual", None, true),
            ("npm", "manual", None, false),
            ("npm", "root", None, true),
        ] {
            let dep = Dependency {
                manager: manager.into(),
                datasource: "npm".into(),
                name: name.into(),
                current: "1.0.0".into(),
                file: "manifest".into(),
            };
            let sources = BTreeMap::from([(format!("npm:{name}"), source.map(String::from))]);
            let (groups, warnings) = plan_with_sources(
                &[CONFIG],
                &BTreeMap::new(),
                &[dep],
                &BTreeMap::new(),
                None,
                Some(&sources),
            )?;
            assert!(groups.is_empty());
            assert_eq!(warnings.is_empty(), ignored, "{manager} {name} {source:?}");
        }
        Ok(())
    }

    #[test]
    fn nested_ignore_lists_append_before_group_blocking() -> Result<(), String> {
        let catalog = BTreeMap::from([(
            "org:base".into(),
            "{matchManagers:['cargo'],ignoreDeps:['a']}".into(),
        )]);
        let deps = ["a", "b", "c"].map(|name| Dependency {
            name: name.into(),
            manager: "cargo".into(),
            datasource: "crate".into(),
            current: "1.0.0".into(),
            file: "Cargo.toml".into(),
        });
        let releases = BTreeMap::from([("crate:c".into(), vec!["1.1.0".into()])]);
        let config = "{groupName:'rust',packageRules:[{extends:['org:base'],ignoreDeps:['b']}]}";
        let (groups, warnings) =
            plan_with_sources(&[config], &catalog, &deps, &releases, None, None)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 1);
        assert_eq!(groups[0].updates[0].dep.name, "c");
        for invalid in [
            "{packageRules:[{matchUpdateTypes:['major'],ignoreDeps:['c']}]}",
            "{packageRules:[{matchManagers:['cargo'],ignoreDeps:'c'}]}",
        ] {
            assert!(plan_with_sources(&[invalid], &catalog, &deps, &releases, None, None).is_err());
        }
        Ok(())
    }
}
