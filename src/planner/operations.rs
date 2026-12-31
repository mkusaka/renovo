//! Inspect explicit operating policy without producing an executable config.
//! The leading bundle remains unresolved. Counts are local declarations,
//! never effective settings, permissions, or a request to publish anything.
pub mod abandonment;
pub mod age;
pub mod candidate_groups;
pub mod candidates;
pub mod commit_table;
pub mod composite;
pub mod groups;
pub mod limits;
pub mod post_update;
pub mod ranges;
pub mod replacements;
mod reviewed_group;
use super::{Config, config, document};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "invalid or unsupported best-practices assessment";

const PROBES: [(&str, &str, Option<&str>); 4] = [
    ("npm", "npm", Some("dependencies")),
    ("npm", "npm", Some("devDependencies")),
    ("github-actions", "github-tags", Some("action")),
    ("custom.regex", "npm", None),
];
const KINDS: [&str; 5] = ["major", "minor", "patch", "digest", "pinDigest"];

fn probe(manager: &str, datasource: &str) -> crate::Dependency {
    crate::Dependency {
        manager: manager.into(),
        datasource: datasource.into(),
        name: "tool".into(),
        current: "1.2.3".into(),
        file: String::new(),
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u8,
    pub root_overrides: usize,
    pub rule_overrides: usize,
    pub custom_managers: usize,
    pub full_config_supported: bool,
    pub holds: BTreeSet<&'static str>,
}

// Restricted to names in the pinned Renovate postUpdateOptions list.
// They are assessed as data and are never dispatched to a package manager.
const POST_UPDATE: &[&str] = &[
    "bundlerConservative",
    "composerWithAll",
    "composerNoMinimalChanges",
    "dotnetWorkloadRestore",
    "gomodMassage",
    "gomodTidy",
    "gomodTidy1.17",
    "gomodTidyAll",
    "gomodTidyE",
    "gomodUpdateImportPaths",
    "gomodSkipVendor",
    "gomodVendor",
    "goGenerate",
    "helmUpdateSubChartArchives",
    "kustomizeInflateHelmCharts",
    "npmDedupe",
    "npmInstallTwice",
    "pnpmDedupe",
    "yarnDedupeFewer",
    "yarnDedupeHighest",
];

fn dashboard(value: &Value) -> bool {
    // Legacy boolean, or the enabled-only subset of the object form.
    value.is_boolean()
        || value
            .as_object()
            .is_some_and(|obj| obj.len() == 1 && obj.get("enabled").is_some_and(Value::is_boolean))
}

fn operations(
    scope: &mut Map<String, Value>,
    root: bool,
    holds: &mut BTreeSet<&'static str>,
) -> Option<usize> {
    let mut keys = Vec::new();
    for (key, value) in scope.iter() {
        let (valid, hold) = match key.as_str() {
            "automerge" | "platformAutomerge" => (value.is_boolean(), "automerge"),
            "automergeType" => (
                matches!(
                    value.as_str(),
                    Some("pr" | "branch" | "pr-comment" | "label")
                ),
                "automerge",
            ),
            "commitBodyTable" => (value.is_boolean(), "commit_body"),
            "abandonmentThreshold" => (abandonment::duration(value).is_some(), "abandonment"),
            "replacementApproach" => (
                root && matches!(value.as_str(), Some("replace" | "alias")),
                "replacement",
            ),
            "prConcurrentLimit" | "prHourlyLimit" => (
                value.as_u64().is_some_and(|n| u32::try_from(n).is_ok()),
                "pr_limits",
            ),
            "dependencyDashboard" => (root && dashboard(value), "dashboard"),
            "dependencyDashboardApproval" => (root && value.is_boolean(), "dashboard"),
            "postUpdateOptions" => (
                value.as_array().is_some_and(|entries| {
                    entries.iter().all(|item| {
                        item.as_str()
                            .is_some_and(|name| POST_UPDATE.contains(&name))
                    })
                }),
                "post_update",
            ),
            _ => continue,
        };
        if !valid {
            return None;
        }
        holds.insert(hold);
        keys.push(key.clone());
    }
    for key in &keys {
        scope.remove(key);
    }
    Some(keys.len())
}

/// Only a leading config:best-practices is recognized for inspection.
/// Reject unrecognized effects, malformed values and unsupported residual
/// planner settings without including any caller-controlled text in errors.
pub fn assess(config: &str) -> Result<Report, String> {
    checked(config)
        .map(|v| v.report)
        .ok_or_else(|| INVALID.to_owned())
}

// Private to this read-only assessment. Never expose filtered planner settings.
struct Review {
    report: Report,
    settings: Config,
    age_probes_supported: bool,
}

fn checked(source: &str) -> Option<Review> {
    checked_with(source, |_| Some(())).map(|(review, ())| review)
}

// Capture probe-specific observations before classifying operational fields.
// Nothing is returned unless both operational and residual validation succeed.
fn checked_with<T>(
    source: &str,
    capture: fn(&Map<String, Value>) -> Option<T>,
) -> Option<(Review, T)> {
    checked_with_projection(source, |root| capture(root))
}

// A probe may interpret selected fields independently before applying the
// same operational and residual validation as the other read-only reviews.
fn checked_with_projection<T>(
    source: &str,
    capture: impl FnOnce(&mut Map<String, Value>) -> Option<T>,
) -> Option<(Review, T)> {
    if source.len() > 1024 * 1024 {
        return None;
    }
    let Value::Object(mut root) = document::parse(source).ok()? else {
        return None;
    };
    // Fixed probes describe the intact upstream bundle only.
    if root.contains_key("ignorePresets") {
        return None;
    }
    let presets = root.get_mut("extends")?.as_array_mut()?;
    if presets.first()?.as_str()? != "config:best-practices" {
        return None;
    }
    presets.remove(0);
    let observations = capture(&mut root)?;
    let mut holds = BTreeSet::from(["best_practices"]);
    let root_overrides = operations(&mut root, true, &mut holds)?;
    let mut rule_overrides = 0;
    let mut age_probes_supported = true;
    if let Some(rules) = root.get_mut("packageRules") {
        let rules = rules.as_array_mut()?;
        if rules.len() > 4096 {
            return None;
        }
        for item in rules {
            let rule = item.as_object_mut()?;
            if rule.contains_key("ignorePresets") {
                return None;
            }
            if !rule.iter().any(|(key, value)| {
                (key.starts_with("match") || key == "extends")
                    && !value.is_null()
                    && !value.as_array().is_some_and(Vec::is_empty)
            }) {
                return None;
            }
            rule_overrides += operations(rule, false, &mut holds)?;
            age_probes_supported &= age::supports(rule);
        }
    }
    let custom_managers = match root.get("customManagers") {
        Some(managers) => managers.as_array()?.len(),
        None => 0,
    };
    // Validate everything we did not classify, including later and rule
    // presets. The private review cannot be serialized or used as a snapshot.
    let remainder = Value::Object(root).to_string();
    let settings = config::read(&[&remainder], &BTreeMap::new()).ok()?;
    let report = Report {
        schema: 1,
        root_overrides,
        rule_overrides,
        custom_managers,
        full_config_supported: false,
        holds,
    };
    Some((
        Review {
            report,
            settings,
            age_probes_supported,
        },
        observations,
    ))
}

#[cfg(test)]
mod tests {
    use super::{INVALID, assess};
    use serde_json::json;

    #[test]
    fn counts_local_keys_without_revealing_policy_or_granting_authority() -> Result<(), String> {
        let raw = r#"{
            extends:['config:best-practices','group:allNonMajor','group:definitelyTyped'],
            minimumReleaseAge:'7days',rangeStrategy:'bump',
            prConcurrentLimit:0,prHourlyLimit:0,commitBodyTable:true,
            dependencyDashboard:true,postUpdateOptions:['yarnDedupeHighest'],
            packageRules:[
                {matchPackageNames:['private-marker'],automerge:false,automergeType:'pr'},
                {matchManagers:['npm'],platformAutomerge:true,automerge:true},
            ]
        }"#;
        let result = serde_json::to_value(assess(raw)?).map_err(|e| e.to_string())?;
        assert_eq!(
            result,
            json!({
                "schema":1, "root_overrides":5, "rule_overrides":4, "custom_managers":0,
                "full_config_supported":false,
                "holds":["automerge","best_practices","commit_body","dashboard","post_update","pr_limits"]
            })
        );
        assert!(super::config::read(&[raw], &Default::default()).is_err());
        Ok(())
    }

    #[test]
    fn explicit_zero_and_disabled_options_still_hold() -> Result<(), String> {
        let value = assess(
            r#"{
            extends:['config:best-practices'],dependencyDashboard:{enabled:false},
            customManagers:[{customType:'regex',managerFilePatterns:['/version/'],
                matchStrings:['tag=(?<currentValue>[0-9.]+)'],depNameTemplate:'widget',datasourceTemplate:'npm'}],
            packageRules:[{matchManagers:['custom.regex'],prHourlyLimit:0,postUpdateOptions:[]}]
        }"#,
        )?;
        assert_eq!(
            (
                value.root_overrides,
                value.rule_overrides,
                value.custom_managers
            ),
            (1, 2, 1)
        );
        assert_eq!(
            value.holds.into_iter().collect::<Vec<_>>(),
            ["best_practices", "dashboard", "post_update", "pr_limits"]
        );
        let bare = assess("{extends:['config:best-practices']}")?;
        assert!(!bare.full_config_supported);
        assert_eq!(bare.holds.len(), 1);
        Ok(())
    }

    #[test]
    fn invalid_effects_scopes_and_residual_settings_are_rejected_without_echo() {
        for bad in [
            "automerge:1",
            "automerge:null",
            "platformAutomerge:'true'",
            "automergeType:'private-marker'",
            "commitBodyTable:[]",
            "replacementApproach:'unknown'",
            "packageRules:[{matchManagers:['npm'],replacementApproach:'alias'}]",
            "prHourlyLimit:-1",
            "prConcurrentLimit:1.5",
            "prConcurrentLimit:4294967296",
            "dependencyDashboard:{enabled:true,title:'private-marker'}",
            "dependencyDashboard:1",
            "dependencyDashboardApproval:null",
            "dependencyDashboardApproval:1",
            "packageRules:[{matchManagers:['npm'],dependencyDashboardApproval:true}]",
            "postUpdateOptions:[1]",
            "postUpdateOptions:['private-marker']",
            "postUpdateOptions:'npmDedupe'",
            "packageRules:[{matchManagers:['npm'],dependencyDashboard:false}]",
            "packageRules:[{matchManagers:['npm'],automergeType:false}]",
            "packageRules:[{automerge:true}]",
            "packageRules:[null]",
            "packageRules:'private-marker'",
            "customManagers:[{}]",
            "npm:{automerge:true}",
            "postUpgradeTasks:{}",
            "automerge:true,automerge:false",
            "rangeStrategy:'private-marker'",
            "packageRules:[{matchManagers:['npm'],postUpgradeTasks:{}}]",
        ] {
            let raw = format!("{{extends:['config:best-practices'],{bad}}}");
            assert_eq!(assess(&raw).err().as_deref(), Some(INVALID), "{bad}");
        }
        for raw in [
            "{}",
            "[]",
            "{",
            "{extends:'config:best-practices'}",
            "{extends:['group:all','config:best-practices']}",
            "{extends:['config:best-practices','config:best-practices']}",
            "{extends:['config:best-practices','private-marker']}",
        ] {
            assert_eq!(assess(raw).err().as_deref(), Some(INVALID));
        }
    }
}
