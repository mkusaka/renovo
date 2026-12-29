//! Offline configuration resolution. Preset names never grant network or file access.
mod groups;
use super::Config;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

fn preset(name: &str) -> Option<Value> {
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
        "schedule:daily" => json!({"schedule":["* 0-3 * * *"]}),
        "schedule:earlyMondays" | "schedule:weekly" => json!({"schedule":["* 0-3 * * 1"]}),
        "schedule:monthly" => json!({"schedule":["* 0-3 1 * *"]}),
        "schedule:nonOfficeHours" => json!({"schedule":["* 0-4,22-23 * * 1-5","* * * * 0,6"]}),
        "schedule:officeHours" => json!({"schedule":["* 8-17 * * 1-5"]}),
        "schedule:quarterly" => json!({"schedule":["* * 1 */3 *"]}),
        "schedule:weekdays" => json!({"schedule":["* * * * 1-5"]}),
        "schedule:weekends" => json!({"schedule":["* * * * 0,6"]}),
        "schedule:yearly" => json!({"schedule":["* * 1 */12 *"]}),
        ":timezone(UTC)" | ":timezone(Etc/UTC)" => json!({"timezone":"UTC"}),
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
            json!({"packageRules":[{"matchPackageNames":["@types/jest"],"groupName":"jest monorepo"}]})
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
        ":disableRenovate" => json!({"enabled":false}),
        ":enableRenovate" => json!({"enabled":true}),
        ":disableMajorUpdates" => json!({"major":{"enabled":false}}),
        ":separateMajorReleases" => json!({"separateMajorMinor":true}),
        ":combinePatchMinorReleases" => json!({"separateMinorPatch":false}),
        ":separatePatchReleases" => json!({"separateMinorPatch":true}),
        ":separateMultipleMajorReleases" => {
            json!({"separateMajorMinor":true,"separateMultipleMajor":true})
        }
        ":separateMultipleMinorReleases" => json!({"separateMultipleMinor":true}),
        ":ignoreUnstable" => json!({"ignoreUnstable":true}),
        _ => return groups::lookup(name),
    })
}

fn merge(target: &mut Map<String, Value>, source: Map<String, Value>) -> Result<(), String> {
    for (key, value) in source {
        if matches!(
            key.as_str(),
            "packageRules"
                | "customManagers"
                | "matchCategories"
                | "matchDatasources"
                | "matchDepNames"
                | "matchManagers"
                | "matchPackageNames"
                | "matchSourceUrls"
                | "matchUpdateTypes"
        ) {
            let Value::Array(rules) = value else {
                return Err("expected mergeable array".into());
            };
            let Value::Array(previous) = target.entry(key).or_insert_with(|| json!([])) else {
                return Err("invalid mergeable array".into());
            };
            if previous.len() + rules.len() > 4096 {
                return Err("too many configuration entries".into());
            }
            previous.extend(rules);
        } else if matches!(key.as_str(), "major" | "minor" | "patch") {
            let Value::Object(options) = value else {
                return Err("expected update-type options".into());
            };
            let Value::Object(previous) = target.entry(key).or_insert_with(|| json!({})) else {
                return Err("invalid update-type options".into());
            };
            previous.extend(options);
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
                    "group:monorepos" => {
                        return Err("full monorepo catalog is unsupported".into());
                    }
                    _ => {}
                }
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
        super::document::parse(text)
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
    if let Some(Value::Array(rules)) = output.get_mut("packageRules") {
        for rule in rules.iter_mut().filter(|v| v.get("extends").is_some()) {
            let resolved = resolver.resolve(rule.take())?;
            *rule = Value::Object(resolved);
        }
    }
    let config: Config = serde_json::from_value(Value::Object(output))
        .map_err(|e| format!("invalid config: {e}"))?;
    if config.package_rules.iter().any(|rule| {
        rule.versioning.is_some()
            && (rule.match_current_version.is_some() || rule.match_update_types.is_some())
    }) {
        return Err("versioning must be selected before classifying versions".into());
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
