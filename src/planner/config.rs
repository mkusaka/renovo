//! Offline configuration resolution. Preset names never grant network or file access.
use super::Config;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

fn preset(name: &str) -> Option<Value> {
    Some(match name {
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
        ":disableRenovate" => json!({"enabled":false}),
        ":enableRenovate" => json!({"enabled":true}),
        ":disableMajorUpdates" => json!({"major":{"enabled":false}}),
        ":separateMajorReleases" => json!({"separateMajorMinor":true}),
        ":combinePatchMinorReleases" => json!({"separateMinorPatch":false}),
        ":separatePatchReleases" => json!({"separateMinorPatch":true}),
        ":ignoreUnstable" => json!({"ignoreUnstable":true}),
        _ => return None,
    })
}

fn merge(target: &mut Map<String, Value>, source: Map<String, Value>) -> Result<(), String> {
    for (key, value) in source {
        if key == "packageRules" {
            let Value::Array(rules) = value else {
                return Err("expected packageRules array".into());
            };
            let Value::Array(previous) = target.entry(key).or_insert_with(|| json!([])) else {
                return Err("invalid packageRules".into());
            };
            if previous.len() + rules.len() > 4096 {
                return Err("too many package rules".into());
            }
            previous.extend(rules);
        } else {
            target.insert(key, value);
        }
    }
    Ok(())
}

struct Resolver<'a> {
    catalog: &'a BTreeMap<String, String>,
    active: Vec<String>,
    remaining: usize,
    budget: usize,
}

impl Resolver<'_> {
    fn resolve(&mut self, data: Value) -> Result<Map<String, Value>, String> {
        let Value::Object(mut local) = data else {
            return Err("expected configuration object".into());
        };
        let mut output = Map::new();
        if let Some(parents) = local.remove("extends") {
            let names: Vec<String> =
                serde_json::from_value(parents).map_err(|_| "expected preset list")?;
            for name in names {
                if self.active.contains(&name) {
                    return Err("cyclic preset inheritance".into());
                }
                if self.active.len() >= 16 || self.remaining == 0 {
                    return Err("too many preset expansions".into());
                }
                self.remaining -= 1;
                let parent = if let Some(value) = preset(&name) {
                    value
                } else {
                    let source = self.catalog.get(&name).ok_or("unknown offline preset")?;
                    self.parse(source)?
                };
                self.active.push(name);
                let resolved = self.resolve(parent)?;
                self.active.pop();
                merge(&mut output, resolved)?;
            }
        }
        merge(&mut output, local)?;
        Ok(output)
    }

    fn parse(&mut self, text: &str) -> Result<Value, String> {
        self.budget = self
            .budget
            .checked_sub(text.len())
            .ok_or("configuration exceeds budget")?;
        json5::from_str(text).map_err(|_| "invalid JSON5 configuration".into())
    }
}

pub(super) fn read(layers: &[&str], catalog: &BTreeMap<String, String>) -> Result<Config, String> {
    let mut resolver = Resolver {
        catalog,
        active: Vec::new(),
        remaining: 128,
        budget: 1024 * 1024,
    };
    let mut output = Map::new();
    for text in layers {
        let data = resolver.parse(text)?;
        merge(&mut output, resolver.resolve(data)?)?;
    }
    serde_json::from_value(Value::Object(output)).map_err(|e| format!("invalid config: {e}"))
}
