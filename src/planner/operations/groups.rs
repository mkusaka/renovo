//! Observe groupName presence and merge flags on the fixed policy probes.
//! No branch membership, approval, check status or executable intent is emitted.
use super::{INVALID, KINDS, PROBES, checked_with, probe};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Serialize)]
pub struct Decision {
    pub manager: &'static str,
    pub datasource: &'static str,
    pub dep_type: Option<&'static str>,
    pub update_type: &'static str,
    pub grouped: bool,
    pub automerge: bool,
    pub platform_automerge: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u8,
    pub full_config_supported: bool,
    pub decisions: Vec<Decision>,
}

// Preserve omission separately from false. The enclosing review checks
// field types and refuses invalid booleans before returning observations.
#[derive(Clone, Copy)]
struct Flags {
    auto: Option<bool>,
    platform: Option<bool>,
    merge_type: Option<MergeType>,
}

impl Flags {
    fn read(scope: &Map<String, Value>) -> Self {
        Self {
            auto: scope.get("automerge").and_then(Value::as_bool),
            platform: scope.get("platformAutomerge").and_then(Value::as_bool),
            merge_type: match scope.get("automergeType").and_then(Value::as_str) {
                Some("branch") => Some(MergeType::Branch),
                Some("pr") => Some(MergeType::Pr),
                Some("pr-comment") => Some(MergeType::PrComment),
                Some("label") => Some(MergeType::Label),
                _ => None,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum MergeType {
    Branch,
    Pr,
    PrComment,
    Label,
}

#[derive(Clone, Copy)]
pub(super) struct MergePolicy {
    pub(super) automerge: bool,
    pub(super) platform_automerge: bool,
    pub(super) automerge_type: MergeType,
}

pub(super) struct Local {
    root: Flags,
    rules: Vec<Flags>,
}

pub(super) fn capture(root: &Map<String, Value>) -> Option<Local> {
    // The pinned best-practices baseline has no group for synthetic 'tool'.
    // Allow only the two observed companion presets. Neither sets merge
    // flags. Their groupName selectors go through the native planner.
    if !root.get("extends")?.as_array()?.iter().all(|v| {
        matches!(
            v.as_str(),
            Some("group:allNonMajor" | "group:definitelyTyped")
        )
    }) || KINDS.iter().any(|key| root.contains_key(*key))
        || root.contains_key("ignoreDeps")
    {
        return None;
    }
    let mut rules = Vec::new();
    if let Some(items) = root.get("packageRules") {
        let items = items.as_array()?;
        if items.len() > 4096 {
            return None;
        }
        for item in items {
            let rule = item.as_object()?;
            // No file, source, currentVersion or category metadata is present
            // in the pinned probes. Nested rule presets are outside this lane.
            if [
                "extends",
                "matchSourceUrls",
                "matchCategories",
                "matchCurrentAge",
                "matchCurrentVersion",
                "matchFileNames",
                "ignoreDeps",
            ]
            .iter()
            .any(|key| rule.contains_key(*key))
                || rule
                    .get("matchJsonata")
                    .is_some_and(|value| !super::super::jsonata::supports_policy_probe(value))
            {
                return None;
            }
            rules.push(Flags::read(rule));
        }
    }
    Some(Local {
        root: Flags::read(root),
        rules,
    })
}

// Native normalization prepends root preset rules without reordering
// the local packageRules. Rule-level extends are forbidden by capture.
pub(super) fn merge_policy(
    review: &super::Review,
    local: &Local,
    dep: &crate::Dependency,
    dep_name: &str,
    dep_type: Option<&str>,
    update_type: &str,
) -> Result<MergePolicy, &'static str> {
    let config = &review.settings;
    let first = config
        .package_rules
        .len()
        .checked_sub(local.rules.len())
        .ok_or(INVALID)?;
    let mut policy = MergePolicy {
        automerge: local.root.auto.unwrap_or(false),
        platform_automerge: local.root.platform.unwrap_or(true),
        automerge_type: local.root.merge_type.unwrap_or(MergeType::Pr),
    };
    for (rule, flags) in config.package_rules[first..].iter().zip(&local.rules) {
        if rule.matches(dep, None, dep_name, dep_type)
            && rule
                .match_update_types
                .as_ref()
                .is_none_or(|set| set.matches(update_type))
        {
            policy.automerge = flags.auto.unwrap_or(policy.automerge);
            policy.platform_automerge = flags.platform.unwrap_or(policy.platform_automerge);
            policy.automerge_type = flags.merge_type.unwrap_or(policy.automerge_type);
        }
    }
    Ok(policy)
}

/// Inspect the fixed matrix using the pinned defaults for local merge
/// overrides. A true flag never grants a permission to merge or publish.
pub fn inspect(source: &str) -> Result<Report, String> {
    let (review, local) = checked_with(source, capture).ok_or(INVALID)?;
    let config = &review.settings;
    let mut decisions = Vec::with_capacity(PROBES.len() * KINDS.len());
    for (manager, datasource, dep_type) in PROBES {
        let dep = probe(manager, datasource);
        for update_type in KINDS {
            let policy = config.policy(&dep, update_type, None, None, dep_type);
            if !policy.enabled {
                return Err(INVALID.into());
            }
            let merge = merge_policy(&review, &local, &dep, &dep.name, dep_type, update_type)?;
            decisions.push(Decision {
                manager,
                datasource,
                dep_type,
                update_type,
                grouped: policy.group.is_some(),
                automerge: merge.automerge,
                platform_automerge: merge.platform_automerge,
            });
        }
    }
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        decisions,
    })
}

#[cfg(test)]
mod tests {
    use super::inspect;

    #[test]
    fn two_pinned_profiles_have_distinct_group_and_merge_flags() -> Result<(), String> {
        let base = inspect("{extends:['config:best-practices']}")?;
        assert!(
            base.decisions
                .iter()
                .all(|d| !d.grouped && !d.automerge && d.platform_automerge)
        );
        let npm = inspect(
            "{extends:['config:best-practices','group:allNonMajor','group:definitelyTyped']}",
        )?;
        let tools = inspect(
            r#"{
            extends:['config:best-practices'],automerge:true,platformAutomerge:false,
            packageRules:[
                {matchManagers:['npm','custom.regex'],matchUpdateTypes:['minor','patch'],groupName:'private-marker'},
                {matchManagers:['github-actions'],matchUpdateTypes:['minor','patch','digest','pinDigest'],groupName:'Actions'}
            ]
        }"#,
        )?;
        assert_eq!(tools.decisions.len(), 20);
        assert_eq!(npm.decisions.len(), 20);
        assert!(!tools.full_config_supported);
        assert!(
            !serde_json::to_string(&tools)
                .map_err(|e| e.to_string())?
                .contains("private-marker")
        );
        for (left, right) in npm.decisions.iter().zip(tools.decisions) {
            let ordinary = matches!(left.update_type, "minor" | "patch");
            assert_eq!(left.grouped, ordinary);
            assert_eq!(
                right.grouped,
                ordinary
                    || (right.manager == "github-actions"
                        && matches!(right.update_type, "digest" | "pinDigest"))
            );
            assert!(!left.automerge && left.platform_automerge);
            assert!(right.automerge && !right.platform_automerge);
        }
        Ok(())
    }

    #[test]
    fn ordered_flags_resolve_independently_with_prepended_preset_rules() -> Result<(), String> {
        let report = inspect(
            r#"{
            extends:['config:best-practices','group:allNonMajor'],automerge:true,
            packageRules:[
                {matchManagers:['npm'],platformAutomerge:false,automerge:false},
                {matchDepTypes:['devDependencies'],matchUpdateTypes:['patch'],automerge:true,groupName:null}
            ]
        }"#,
        )?;
        for row in report.decisions {
            let dev_patch = row.dep_type == Some("devDependencies") && row.update_type == "patch";
            assert_eq!(row.automerge, row.manager != "npm" || dev_patch);
            assert_eq!(row.platform_automerge, row.manager != "npm");
            assert_eq!(
                row.grouped,
                matches!(row.update_type, "minor" | "patch") && !dev_patch
            );
        }
        Ok(())
    }

    #[test]
    fn empty_group_overrides_clear_only_the_matching_probe() -> Result<(), String> {
        let report = inspect(
            r#"{
            extends:['config:best-practices','group:allNonMajor'],
            groupName:'',
            packageRules:[
                {matchManagers:['npm'],groupName:''},
                {matchDepTypes:['devDependencies'],matchUpdateTypes:['patch'],groupName:' '},
                {matchManagers:['github-actions'],matchUpdateTypes:['digest'],groupName:'{{manager}}'}
            ]
        }"#,
        )?;
        for row in report.decisions {
            let expected = if row.manager == "npm" {
                row.dep_type == Some("devDependencies") && row.update_type == "patch"
            } else {
                matches!(row.update_type, "minor" | "patch")
                    || (row.manager == "github-actions" && row.update_type == "digest")
            };
            assert_eq!(row.grouped, expected);
        }
        Ok(())
    }

    #[test]
    fn jsonata_uses_only_present_probe_fields() -> Result<(), String> {
        let raw = r#"{
            extends:['config:best-practices'],
            packageRules:[
                {matchJsonata:["manager = 'npm' and updateType = 'patch'"],
                 groupName:'tools', automerge:true, minimumReleaseAge:'2 days'}
            ]
        }"#;
        let groups = inspect(raw)?;
        let ages = super::super::age::inspect(raw)?;
        for (row, age) in groups.decisions.iter().zip(&ages.decisions) {
            let selected = row.manager == "npm" && row.update_type == "patch";
            assert_eq!(row.grouped, selected);
            assert_eq!(row.automerge, selected);
            assert_eq!(age.age_seconds == 172800, selected);
        }
        for missing in [
            "isPatch",
            "packageFile = 'package.json'",
            "depType = 'action'",
            "isPatch and manager = 'npm'",
        ] {
            let bad = raw.replace("manager = 'npm' and updateType = 'patch'", missing);
            assert!(inspect(&bad).is_err());
            assert!(super::super::age::inspect(&bad).is_err());
        }
        Ok(())
    }

    #[test]
    fn missing_metadata_and_unmodeled_layers_do_not_default_to_permission() {
        for extra in [
            "automerge:1",
            "minor:{groupName:'unobserved'}",
            "packageRules:[{matchManagers:['npm'],enabled:false}]",
            "packageRules:[{matchFileNames:['**'],automerge:true}]",
            "packageRules:[{matchSourceUrls:['*'],groupName:'unknown'}]",
            "packageRules:[{extends:['packages:react'],automerge:true}]",
        ] {
            let raw = format!("{{extends:['config:best-practices'],{extra}}}");
            assert!(inspect(&raw).is_err());
        }
        assert!(inspect("{extends:['config:best-practices','group:all']}").is_err());
    }
}
