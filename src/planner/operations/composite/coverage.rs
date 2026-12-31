//! Conservative applicability over the complete pinned raw-profile rule array.
//! A selector we cannot evaluate is unknown, not a negative match. Identity
//! transforms and unsupported candidate effects prevent a complete projection.
use crate::{
    Dependency,
    planner::{Rule, config, validate_source},
    unique_json::Unique,
};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "invalid pinned best-practices applicability catalog";
const ESLINT_CONFIG: &str = "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a";
const ESLINT_RULES: &str = "f2fecc2b3601c8bd9bfd5e1f73036742fe2448d4644be8bf5a7abb797c65daa2";
const PI_CONFIG: &str = "a88d1e8e8b83750afa5a7bf69fb8b5cb819a47f466256966a27b085584627144";
const PI_RULES: &str = "100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9";

pub(super) const MAX_CATALOG: usize = 1024 * 1024;
fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

#[derive(Clone, Copy)]
pub(super) enum Source<'a> {
    Unobserved,
    Observed(Option<&'a str>),
}

impl<'a> Source<'a> {
    fn url(self) -> Option<&'a str> {
        match self {
            Self::Unobserved => None,
            Self::Observed(value) => value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Applicability {
    No,
    Yes,
    Unknown,
}

struct Selector {
    key: String,
    compiled: Option<usize>,
}

struct CatalogRule {
    selectors: Vec<Selector>,
    effects: BTreeMap<String, Value>,
}

pub(super) struct Catalog {
    rules: Vec<CatalogRule>,
    selectors: Vec<Rule>,
}

fn known_selector(key: &str) -> bool {
    matches!(
        key,
        "matchManagers"
            | "matchDatasources"
            | "matchPackageNames"
            | "matchDepNames"
            | "matchDepTypes"
            | "matchSourceUrls"
            | "matchCategories"
            | "matchCurrentValue"
            | "matchUpdateTypes"
    )
}

fn candidate_component(key: &str) -> bool {
    matches!(
        key,
        "groupName"
            | "groupSlug"
            | "minimumReleaseAge"
            | "minimumReleaseAgeBuffer"
            | "rangeStrategy"
            | "internalChecksFilter"
            | "enabled"
            | "ignoreUnstable"
    )
}

fn separate_component(key: &str) -> bool {
    matches!(
        key,
        "automerge"
            | "automergeType"
            | "platformAutomerge"
            | "dependencyDashboard"
            | "dependencyDashboardApproval"
            | "commitBodyTable"
            | "abandonmentThreshold"
            | "prConcurrentLimit"
            | "prHourlyLimit"
            | "postUpdateOptions"
            | "pinDigests"
            | "lockFileMaintenance"
            | "configMigration"
    )
}

fn presentation(key: &str) -> bool {
    matches!(
        key,
        "semanticCommitType"
            | "prBodyColumns"
            | "prBodyDefinitions"
            | "prBodyNotes"
            | "changelogUrl"
            | "commitMessageTopic"
    )
}

pub(super) fn original_lock_path(config_sha256: &str) -> Option<&'static str> {
    match config_sha256 {
        ESLINT_CONFIG => Some("yarn.lock"),
        PI_CONFIG => Some("pnpm-lock.yaml"),
        _ => None,
    }
}

/// The two exact original profiles are reviewed source evidence. A caller
/// cannot supply arbitrary rule text and label it the pinned complete preset.
#[derive(Clone, Copy)]
struct EvaluationStage {
    raw_pin: bool,
    is_bump: bool,
}

impl Catalog {
    pub(super) fn parse(raw_config: &str, raw_rules: &str) -> Result<Self, String> {
        Self::compile(&Self::verified_rows(raw_config, raw_rules)?)
    }

    // A fixed source stage may establish rule non-applicability without
    // compiling every ordinary dependency matcher. Share exact raw digest,
    // duplicate-key and ordered catalog validation before either path.
    pub(super) fn verified_rows(raw_config: &str, raw_rules: &str) -> Result<Vec<Value>, String> {
        if raw_rules.len() > MAX_CATALOG {
            return Err(INVALID.into());
        }
        let (known_digest, count) = match digest(raw_config).as_str() {
            ESLINT_CONFIG => (ESLINT_RULES, 793),
            PI_CONFIG => (PI_RULES, 796),
            _ => return Err("unreviewed full best-practices profile catalog".into()),
        };
        if digest(raw_rules) != known_digest {
            return Err(INVALID.into());
        }
        let Unique(value) = serde_json::from_str::<Unique<true>>(raw_rules).map_err(|_| INVALID)?;
        let Value::Array(rows) = value else {
            return Err(INVALID.into());
        };
        if rows.len() != count {
            return Err(INVALID.into());
        }
        Ok(rows)
    }

    pub(super) fn compile_verified_rows(rows: &[Value]) -> Result<Self, String> {
        Self::compile(rows)
    }

    pub(super) fn known_absent_group_identity(&self, coverage: &Coverage) -> bool {
        let fields = ["groupName", "groupSlug"];
        !fields.iter().any(|key| {
            coverage
                .effective
                .get(*key)
                .is_some_and(|value| !value.is_null())
        }) && !coverage.conditional_rules.iter().any(|row| {
            fields
                .iter()
                .any(|key| self.rules[row.index].effects.contains_key(*key))
        })
    }

    fn compile(rows: &[Value]) -> Result<Self, String> {
        let mut rules = Vec::with_capacity(rows.len());
        let mut cache = BTreeMap::<String, Option<usize>>::new();
        let mut selectors = Vec::new();
        for row in rows {
            let object = row.as_object().ok_or(INVALID)?;
            let mut current = CatalogRule {
                selectors: Vec::new(),
                effects: BTreeMap::new(),
            };
            for (key, value) in object {
                if key.starts_with("match") || key.starts_with("exclude") {
                    let compiled = if known_selector(key) {
                        let predicate = json!({"packageRules":[{(key): value}]}).to_string();
                        *cache.entry(predicate.clone()).or_insert_with(|| {
                            // Use the shared native selector decoder. Older or
                            // unmodeled syntax remains unknown, never false.
                            let config = config::read(&[&predicate], &BTreeMap::new()).ok()?;
                            let [rule]: [Rule; 1] = config.package_rules.try_into().ok()?;
                            let index = selectors.len();
                            selectors.push(rule);
                            Some(index)
                        })
                    } else {
                        None
                    };
                    current.selectors.push(Selector {
                        key: key.clone(),
                        compiled,
                    });
                } else if key != "description" {
                    current.effects.insert(key.clone(), value.clone());
                }
            }
            rules.push(current);
        }
        Ok(Self { rules, selectors })
    }

    /// No source rule can change the exact reviewed default branch naming,
    /// grouping mode or raw group/approval constraints.
    pub(super) fn branch_defaults_only(&self) -> bool {
        self.rules.iter().all(|rule| {
            !rule.effects.keys().any(|effect| {
                matches!(
                    effect.as_str(),
                    "branchName"
                        | "branchTopic"
                        | "branchPrefix"
                        | "additionalBranchPrefix"
                        | "group"
                        | "groupSingleUpdates"
                        | "minimumGroupSize"
                        | "sharedVariableName"
                        | "hashedBranchLength"
                        | "branchNameStrict"
                        | "dependencyDashboardApproval"
                        | "prCreation"
                )
            })
        })
    }

    pub(super) fn bucket_defaults_only(&self) -> bool {
        self.rules.iter().all(|rule| {
            !rule.effects.keys().any(|effect| {
                matches!(
                    effect.as_str(),
                    "separateMajorMinor"
                        | "separateMinorPatch"
                        | "separateMultipleMinor"
                        | "separateMultipleMajor"
                )
            })
        })
    }

    pub(super) fn evaluate(
        &self,
        dep: &Dependency,
        local_name: &str,
        section: &str,
        kind: &str,
        source: Source<'_>,
    ) -> Result<Coverage, String> {
        self.evaluate_stage(
            dep,
            local_name,
            Some(section),
            Some(kind),
            source,
            EvaluationStage {
                raw_pin: false,
                is_bump: false,
            },
        )
    }

    /// Raw pre-lookup/source stage has no UpdateType. Its reviewed Node
    /// exception is only the exact pinned npm @types/node versioning rule;
    /// ordinary composite selection never inherits that exception.
    pub(super) fn evaluate_raw_pin(
        &self,
        dep: &Dependency,
        local_name: &str,
        section: &str,
        kind: Option<&str>,
        source: Source<'_>,
    ) -> Result<Coverage, String> {
        self.evaluate_stage(
            dep,
            local_name,
            Some(section),
            kind,
            source,
            EvaluationStage {
                raw_pin: true,
                is_bump: false,
            },
        )
    }

    /// Actual source generateUpdate can mark an advancing primary kind as
    /// an in-range bump. UpdateTypesMatcher then checks primary OR bump
    /// at the emitted-update stage, after lookup internal age checks.
    pub(super) fn evaluate_emitted_bump(
        &self,
        dep: &Dependency,
        local_name: &str,
        section: &str,
        kind: &str,
        source: Source<'_>,
    ) -> Result<Coverage, String> {
        self.evaluate_stage(
            dep,
            local_name,
            Some(section),
            Some(kind),
            source,
            EvaluationStage {
                raw_pin: false,
                is_bump: true,
            },
        )
    }

    /// Full-tree occurrence source may have no depType (nodenv/custom
    /// regex). That is an absent matcher field, not an empty string.
    pub(super) fn evaluate_occurrence(
        &self,
        dep: &Dependency,
        local_name: &str,
        section: Option<&str>,
        kind: Option<&str>,
        source: Source<'_>,
    ) -> Result<Coverage, String> {
        self.evaluate_stage(
            dep,
            local_name,
            section,
            kind,
            source,
            EvaluationStage {
                raw_pin: false,
                is_bump: false,
            },
        )
    }

    fn evaluate_stage(
        &self,
        dep: &Dependency,
        local_name: &str,
        section: Option<&str>,
        kind: Option<&str>,
        source: Source<'_>,
        stage: EvaluationStage,
    ) -> Result<Coverage, String> {
        if let Some(url) = source.url() {
            validate_source(url)?;
        }
        let mut coverage = Coverage::default();
        for (index, rule) in self.rules.iter().enumerate() {
            let mut applied = Applicability::Yes;
            let mut missing = Vec::new();
            for selector in &rule.selectors {
                // The source returns false for any matchUpdateTypes rule
                // if updateType is not yet known (before lookup).
                if selector.key == "matchUpdateTypes" && kind.is_none() {
                    applied = Applicability::No;
                    break;
                }
                if selector.key == "matchSourceUrls" {
                    match source {
                        Source::Unobserved => {
                            applied = Applicability::Unknown;
                            missing.push(selector.key.clone());
                            continue;
                        }
                        Source::Observed(None) => {
                            // The pinned source matcher returns false before
                            // evaluating any pattern when sourceUrl is absent.
                            applied = Applicability::No;
                            break;
                        }
                        Source::Observed(Some(_)) => {}
                    }
                }
                let Some(compiled) = selector.compiled else {
                    applied = Applicability::Unknown;
                    missing.push(selector.key.clone());
                    continue;
                };
                let predicate = &self.selectors[compiled];
                if !predicate.matches(dep, source.url(), local_name, section)
                    || predicate.match_update_types.as_ref().is_some_and(|set| {
                        kind.is_none_or(|kind| {
                            !(set.matches(kind) || stage.is_bump && set.matches("bump"))
                        })
                    })
                {
                    applied = Applicability::No;
                    break;
                }
            }
            if applied == Applicability::No {
                continue;
            }
            let mut candidate_uncertain = false;
            if applied == Applicability::Yes {
                coverage.matched_rules.push(index);
            } else {
                coverage.conditional_rules.push(ConditionalRule {
                    index,
                    unknown_selectors: missing,
                });
            }
            for (key, value) in &rule.effects {
                if applied == Applicability::Yes {
                    coverage.effective.insert(key.clone(), value.clone());
                }
                let exact_node_versioning = stage.raw_pin
                    && key == "versioning"
                    && value.as_str() == Some("node")
                    && dep.manager == "npm"
                    && dep.datasource == "npm"
                    && dep.name == "@types/node"
                    && local_name == "@types/node"
                    && section == Some("devDependencies");
                if candidate_component(key) || exact_node_versioning {
                    if applied == Applicability::Unknown {
                        candidate_uncertain = true;
                    }
                } else if separate_component(key) {
                    coverage.separate_effects.insert(key.clone());
                    if applied == Applicability::Unknown {
                        coverage.unknown_operations.insert(key.clone());
                    }
                } else if presentation(key) {
                    coverage.unmodeled_presentation.insert(key.clone());
                    if applied == Applicability::Unknown {
                        coverage.unknown_operations.insert(key.clone());
                    }
                } else {
                    // Replacement, versioning transitions, allowedVersions,
                    // name/datasource transforms and other unknown effects
                    // may change which candidate or subsequent rule applies.
                    candidate_uncertain = true;
                    coverage.unsupported_candidate_effects.insert(key.clone());
                }
            }
            if candidate_uncertain {
                coverage.candidate_hold_rules.push(index);
            }
        }
        coverage.candidate_complete = complete(
            coverage.candidate_hold_rules.is_empty(),
            coverage.unsupported_candidate_effects.is_empty(),
        );
        Ok(coverage)
    }
}

pub(super) fn complete(no_hold: bool, no_unsupported_effect: bool) -> bool {
    no_hold && no_unsupported_effect
}

#[derive(Debug, Serialize)]
pub(super) struct ConditionalRule {
    index: usize,
    unknown_selectors: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Coverage {
    pub(super) matched_rules: Vec<usize>,
    conditional_rules: Vec<ConditionalRule>,
    candidate_hold_rules: Vec<usize>,
    unsupported_candidate_effects: BTreeSet<String>,
    separate_effects: BTreeSet<String>,
    unmodeled_presentation: BTreeSet<String>,
    unknown_operations: BTreeSet<String>,
    pub(super) candidate_complete: bool,
    // Internal effective rule values are checked against independently
    // modeled candidate/group policy. They are not a serialized config.
    #[serde(skip)]
    pub(super) effective: BTreeMap<String, Value>,
}

impl Coverage {
    /// Exact original Pi regex replacement rule, independently observed
    /// with its original ordered rule and literal template. Other unknown
    /// candidate selectors/effects remain held.
    pub(super) fn known_jactionlint_replacement(&self) -> bool {
        self.candidate_hold_rules == [648]
            && self.matched_rules.contains(&648)
            && !self.conditional_rules.iter().any(|r| r.index == 648)
            && self.unsupported_candidate_effects.len() == 2
            && self
                .unsupported_candidate_effects
                .contains("replacementNameTemplate")
            && self
                .unsupported_candidate_effects
                .contains("replacementVersion")
            && self
                .effective
                .get("replacementNameTemplate")
                .and_then(Value::as_str)
                == Some(
                    "{{{replace '^aqua:' 'github:' (replace 'jactionlint' 'arbitre' depName)}}}",
                )
            && self
                .effective
                .get("replacementVersion")
                .and_then(Value::as_str)
                == Some("v3.0.0")
            && !self.unknown_operations.contains("abandonmentThreshold")
    }

    pub(super) fn metadata_stage_supported(&self) -> bool {
        // Source version/identity transitions and unknown threshold rules
        // cannot be resolved by the timestamp fold. Unrelated known separate
        // operations are not executed or represented as metadata policy.
        self.candidate_complete && !self.unknown_operations.contains("abandonmentThreshold")
    }

    /// Source merge flags can be reported independently of worker intent,
    /// but no unknown selector may conditionally change those flags.
    pub(super) fn merge_flag_effects_known(&self) -> bool {
        !self.unknown_operations.iter().any(|effect| {
            matches!(
                effect.as_str(),
                "automerge" | "platformAutomerge" | "automergeType"
            )
        })
    }

    pub(super) fn operation_uncertain(&self) -> bool {
        // Rule-level operations other than verified merge flags may flow
        // from the pinned bundle rather than the independently reviewed raw
        // local override. Never represent them as an effective operation.
        self.effective.keys().any(|effect| {
            matches!(
                effect.as_str(),
                "commitBodyTable"
                    | "postUpdateOptions"
                    | "dependencyDashboard"
                    | "dependencyDashboardApproval"
                    | "prConcurrentLimit"
                    | "prHourlyLimit"
            )
        }) || self.unknown_operations.iter().any(|effect| {
            matches!(
                effect.as_str(),
                "automerge"
                    | "automergeType"
                    | "platformAutomerge"
                    | "commitBodyTable"
                    | "postUpdateOptions"
                    | "dependencyDashboard"
                    | "dependencyDashboardApproval"
                    | "prConcurrentLimit"
                    | "prHourlyLimit"
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Catalog, Source};
    use crate::Dependency;
    use serde_json::json;

    #[test]
    fn pinned_pin_age_note_is_unmodeled_presentation_not_candidate_authority() -> Result<(), String>
    {
        let rules = json!([{"matchDatasources":["npm"],"matchUpdateTypes":["pin"],"minimumReleaseAge":null,
            "prBodyNotes":["manual release-age review remains separate"]}]);
        let catalog = Catalog::compile(rules.as_array().unwrap())?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "tool".into(),
            current: "^1.0.0".into(),
            file: "package.json".into(),
        };
        let cover = catalog.evaluate_raw_pin(
            &dep,
            "tool",
            "devDependencies",
            Some("pin"),
            Source::Observed(None),
        )?;
        assert!(cover.candidate_complete);
        assert!(cover.unmodeled_presentation.contains("prBodyNotes"));
        assert!(cover.unsupported_candidate_effects.is_empty());
        Ok(())
    }

    #[test]
    fn emitted_bump_matches_additional_type_without_weakening_lookup_age() -> Result<(), String> {
        let rules = json!([
            {"matchDatasources":["npm"],"minimumReleaseAge":"3 days"},
            {"matchUpdateTypes":["minor"],"groupName":"non-major"},
            {"matchDatasources":["npm"],"matchUpdateTypes":["bump","rollback"],"minimumReleaseAge":null}
        ]);
        let catalog = Catalog::compile(rules.as_array().unwrap())?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "tool".into(),
            current: "^1.0.0".into(),
            file: "package.json".into(),
        };
        let lookup = catalog.evaluate(
            &dep,
            "tool",
            "dependencies",
            "minor",
            Source::Observed(None),
        )?;
        let emitted = catalog.evaluate_emitted_bump(
            &dep,
            "tool",
            "dependencies",
            "minor",
            Source::Observed(None),
        )?;
        assert_eq!(
            lookup.effective.get("minimumReleaseAge"),
            Some(&json!("3 days"))
        );
        assert_eq!(
            emitted.effective.get("minimumReleaseAge"),
            Some(&json!(null))
        );
        assert_eq!(
            lookup.effective.get("groupName"),
            emitted.effective.get("groupName")
        );
        assert!(lookup.candidate_complete && emitted.candidate_complete);
        Ok(())
    }

    #[test]
    fn raw_prelookup_excludes_update_type_and_raw_node_exception_is_scoped() -> Result<(), String> {
        let rules = json!([
            {"matchManagers":["npm"],"matchPackageNames":["@types/node"],"versioning":"node"},
            {"matchUpdateTypes":["!major"],"groupName":"non-major"},
        ]);
        let catalog = Catalog::compile(rules.as_array().unwrap())?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "@types/node".into(),
            current: "^26.6.11".into(),
            file: "package.json".into(),
        };
        let ordinary = catalog.evaluate(
            &dep,
            "@types/node",
            "devDependencies",
            "patch",
            Source::Observed(None),
        )?;
        assert!(!ordinary.candidate_complete);
        let raw = catalog.evaluate_raw_pin(
            &dep,
            "@types/node",
            "devDependencies",
            None,
            Source::Observed(None),
        )?;
        assert!(raw.candidate_complete);
        assert_eq!(raw.matched_rules, [0]);
        let nondev = catalog.evaluate_raw_pin(
            &dep,
            "@types/node",
            "dependencies",
            None,
            Source::Observed(None),
        )?;
        assert!(!nondev.candidate_complete);
        Ok(())
    }

    #[test]
    fn branch_defaults_reject_unreviewed_templates_or_constraints() -> Result<(), String> {
        let clean = json!([{"matchPackageNames":["tool"],"groupName":"tools","groupSlug":"tools"}]);
        assert!(Catalog::compile(clean.as_array().unwrap())?.branch_defaults_only());
        for key in [
            "branchName",
            "branchPrefix",
            "branchTopic",
            "groupSingleUpdates",
            "minimumGroupSize",
            "prCreation",
            "dependencyDashboardApproval",
        ] {
            let rules = json!([{"matchPackageNames":["tool"],(key):true}]);
            assert!(!Catalog::compile(rules.as_array().unwrap())?.branch_defaults_only());
        }
        Ok(())
    }

    #[test]
    fn source_bucket_overrides_are_not_the_reviewed_default() -> Result<(), String> {
        let clean = json!([{"matchPackageNames":["tool"],"groupName":"tools"}]);
        assert!(Catalog::compile(clean.as_array().unwrap())?.bucket_defaults_only());
        for key in [
            "separateMajorMinor",
            "separateMinorPatch",
            "separateMultipleMinor",
            "separateMultipleMajor",
        ] {
            let rules = json!([{"matchPackageNames":["tool"],(key):false}]);
            assert!(!Catalog::compile(rules.as_array().unwrap())?.bucket_defaults_only());
        }
        Ok(())
    }

    #[test]
    fn observed_absence_vetoes_a_source_rule_even_if_pattern_is_unmodeled() -> Result<(), String> {
        let values = json!([{"matchSourceUrls":["/(?<=unsupported)regex/"],"groupName":"opaque"}]);
        let catalog = Catalog::compile(values.as_array().unwrap())?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "tool".into(),
            current: "1.0.0".into(),
            file: "package.json".into(),
        };
        let absent = catalog.evaluate(
            &dep,
            "tool",
            "dependencies",
            "patch",
            Source::Observed(None),
        )?;
        assert!(absent.candidate_complete);
        assert!(absent.matched_rules.is_empty());
        assert!(absent.conditional_rules.is_empty());
        let unresolved =
            catalog.evaluate(&dep, "tool", "dependencies", "patch", Source::Unobserved)?;
        assert!(!unresolved.candidate_complete);
        assert_eq!(unresolved.candidate_hold_rules, [0]);
        Ok(())
    }

    #[test]
    fn unknown_selectors_do_not_become_nonmatches() -> Result<(), String> {
        let values = json!([
            {"matchPackageNames":["other"],"matchCurrentVersion":"^1","replacementName":"x"},
            {"matchPackageNames":["tool"],"matchSourceUrls":["https://github.com/a/b"],"groupName":"tools"},
            {"matchPackageNames":["tool"],"matchJsonata":["foo = true"],"prBodyColumns":["x"]},
            {"matchPackageNames":["other"],"matchSourceUrls":["/(?<=unsupported)regex/"],"groupName":"never"}
        ]);
        let catalog = Catalog::compile(values.as_array().unwrap())?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "tool".into(),
            current: "^1.0.0".into(),
            file: "package.json".into(),
        };
        let unknown =
            catalog.evaluate(&dep, "tool", "devDependencies", "patch", Source::Unobserved)?;
        assert!(!unknown.candidate_complete);
        assert_eq!(unknown.candidate_hold_rules, [1]);
        let absent = catalog.evaluate(
            &dep,
            "tool",
            "devDependencies",
            "patch",
            Source::Observed(None),
        )?;
        assert!(absent.candidate_complete);
        assert!(absent.matched_rules.is_empty());
        let observed = catalog.evaluate(
            &dep,
            "tool",
            "devDependencies",
            "patch",
            Source::Observed(Some("https://github.com/a/b")),
        )?;
        assert!(observed.candidate_complete);
        assert_eq!(observed.matched_rules, [1]);
        assert!(observed.unmodeled_presentation.contains("prBodyColumns"));
        Ok(())
    }
}
