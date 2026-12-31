//! Read-only default-policy probes matching the pinned Renovate oracle.
//! These are not release eligibility checks. No repository clock, extracted
//! package-manager age, vulnerability override or target candidate is assumed.
use super::{INVALID, KINDS, PROBES, checked, probe};
use crate::{Dependency, planner::Config};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Default,
    Repository,
    Manager,
    NpmPreset,
    PackageRule,
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub manager: &'static str,
    pub datasource: &'static str,
    pub dep_type: Option<&'static str>,
    pub update_type: &'static str,
    pub age_seconds: u64,
    pub buffer_seconds: u64,
    pub effective_seconds: u64,
    pub age_source: Source,
    pub buffer_source: Source,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u8,
    pub full_config_supported: bool,
    pub decisions: Vec<Decision>,
}

// The reference supplies a synthetic name and currentValue, but no source
// URL, file, categories, resolved currentVersion, or metadata from a manager.
pub(super) fn supports(rule: &Map<String, Value>) -> bool {
    !(rule.contains_key("minimumReleaseAge") || rule.contains_key("minimumReleaseAgeBuffer"))
        || (rule
            .get("matchJsonata")
            .is_none_or(super::super::jsonata::supports_policy_probe)
            && ![
                "extends",
                "matchSourceUrls",
                "matchCategories",
                "matchCurrentVersion",
                "matchFileNames",
            ]
            .iter()
            .any(|key| rule.contains_key(*key)))
}

pub(super) fn validated(review: &super::Review) -> Result<&Config, String> {
    let cfg = &review.settings;
    if !review.age_probes_supported
        || cfg.managers.iter().any(|(manager, opts)| {
            !matches!(*manager, "npm" | "github-actions")
                && (opts.minimum_release_age.is_some() || opts.minimum_release_age_buffer.is_some())
        })
        || [
            &cfg.major,
            &cfg.minor,
            &cfg.patch,
            &cfg.digest,
            &cfg.pin_digest,
        ]
        .iter()
        .any(|kind| kind.minimum_release_age.is_some() || kind.minimum_release_age_buffer.is_some())
    {
        return Err(INVALID.into());
    }
    Ok(cfg)
}

/// Return twenty policy observations for the fixed 'tool' 1.2.3 fixture.
/// Merge root and scoped npm or GitHub Actions values before package rules.
/// Per-kind overrides remain outside the policy probe.
pub fn inspect(source: &str) -> Result<Report, String> {
    let review = checked(source).ok_or(INVALID)?;
    let cfg = validated(&review)?;
    let mut decisions = Vec::with_capacity(PROBES.len() * KINDS.len());
    for (manager, datasource, dep_type) in PROBES {
        let dep = probe(manager, datasource);
        for update_type in KINDS {
            let mut decision = Decision::new(manager, datasource, dep_type, update_type);
            decision.apply(cfg, &dep)?;
            decisions.push(decision);
        }
    }
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        decisions,
    })
}

#[derive(Debug, Serialize)]
pub struct NpmChecks {
    pub schema: u8,
    pub full_config_supported: bool,
    pub decisions: Vec<Check>,
}

#[cfg_attr(test, derive(PartialEq, Eq))]
#[derive(Debug, Serialize)]
pub struct Check {
    pub update_type: &'static str,
    pub effective_seconds: u64,
    pub missing_timestamp_pending: bool,
    pub internal_checks_filter: &'static str,
    pub package_manager_floor_seconds: u64,
    pub package_manager_sync: bool,
    pub synchronized_age_seconds: Option<u64>,
}

const EXEMPT: [&str; 6] = [
    "pin",
    "replacement",
    "lockFileMaintenance",
    "bump",
    "lockfileUpdate",
    "rollback",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimestampRequirement {
    Required,
    Optional,
}

const TIMESTAMP_BEHAVIOUR: &str = "minimumReleaseAgeBehaviour";

fn npm_checks_projection(root: &mut Map<String, Value>) -> Option<TimestampRequirement> {
    if !root.get("extends")?.as_array()?.iter().all(|name| {
        matches!(
            name.as_str(),
            Some("group:allNonMajor" | "group:definitelyTyped")
        )
    }) {
        return None;
    }
    let requirement = match root.get(TIMESTAMP_BEHAVIOUR) {
        None => TimestampRequirement::Required,
        Some(value) => match value.as_str()? {
            "timestamp-required" => TimestampRequirement::Required,
            "timestamp-optional" => TimestampRequirement::Optional,
            _ => return None,
        },
    };
    if let Some(rules) = root.get("packageRules") {
        let rules = rules.as_array()?;
        if rules.len() > 4096
            || rules.iter().any(|rule| {
                rule.get("extends").is_some()
                    || (requirement == TimestampRequirement::Optional
                        && rule.get(TIMESTAMP_BEHAVIOUR).is_some())
            })
        {
            return None;
        }
    }
    if requirement == TimestampRequirement::Optional {
        // This probe models only the root override. Leave other fields for
        // regular validation, including any unsupported manager settings.
        if KINDS.iter().any(|kind| {
            root.get(*kind)
                .is_some_and(|fields| fields.get(TIMESTAMP_BEHAVIOUR).is_some())
        }) {
            return None;
        }
        root.remove(TIMESTAMP_BEHAVIOUR);
    }
    Some(requirement)
}

/// Probe a development dependency without a release timestamp. The root
/// timestamp behavior can vary independently of the fixed filter, sync mode
/// and floor. A disabled sync leaves legacy npm fallback outside this probe.
pub fn inspect_npm_checks(source: &str) -> Result<NpmChecks, String> {
    let (review, requirement) =
        super::checked_with_projection(source, npm_checks_projection).ok_or(INVALID)?;
    let cfg = validated(&review)?;
    let mut dep = probe("npm", "npm");
    dep.file = "package.json".into();
    let mut decisions = Vec::with_capacity(10);
    for kind in ["major", "minor", "patch", "pinDigest"]
        .into_iter()
        .chain(EXEMPT)
    {
        let mut decision = Decision::new("npm", "npm", Some("devDependencies"), kind);
        decision.apply(cfg, &dep)?;
        decisions.push(Check {
            update_type: kind,
            effective_seconds: decision.effective_seconds,
            missing_timestamp_pending: decision.effective_seconds > 0
                && requirement == TimestampRequirement::Required,
            internal_checks_filter: "strict",
            package_manager_floor_seconds: 3 * 86400,
            package_manager_sync: false,
            synchronized_age_seconds: None,
        });
    }
    Ok(NpmChecks {
        schema: 1,
        full_config_supported: false,
        decisions,
    })
}

impl Decision {
    pub(super) fn new(
        manager: &'static str,
        datasource: &'static str,
        dep_type: Option<&'static str>,
        update_type: &'static str,
    ) -> Self {
        Self {
            manager,
            datasource,
            dep_type,
            update_type,
            age_seconds: 0,
            buffer_seconds: 1800,
            effective_seconds: 0,
            age_source: Source::Default,
            buffer_source: Source::Default,
        }
    }

    fn apply(&mut self, cfg: &Config, dep: &Dependency) -> Result<(), &'static str> {
        self.apply_named(cfg, dep, &dep.name)
    }

    pub(super) fn apply_named(
        &mut self,
        cfg: &Config,
        dep: &Dependency,
        dep_name: &str,
    ) -> Result<(), &'static str> {
        if let Some(age) = cfg.minimum_release_age {
            self.age_seconds = age.0;
            self.age_source = Source::Repository;
        }
        if let Some(buffer) = cfg.minimum_release_age_buffer {
            self.buffer_seconds = buffer.0;
            self.buffer_source = Source::Repository;
        }
        if let Some(options) = cfg.managers.get(self.manager) {
            if let Some(age) = options.minimum_release_age {
                self.age_seconds = age.0;
                self.age_source = Source::Manager;
            }
            if let Some(buffer) = options.minimum_release_age_buffer {
                self.buffer_seconds = buffer.0;
                self.buffer_source = Source::Manager;
            }
        }
        // security:minimumReleaseAgeNpm adds a datasource rule after root
        // settings. This also applies to npm-backed custom regex managers.
        // A later preset rule clears the age for six update types, before local rules.
        if self.datasource == "npm" {
            self.age_seconds = if EXEMPT.contains(&self.update_type) {
                0
            } else {
                3 * 86400
            };
            self.age_source = Source::NpmPreset;
        }
        for rule in &cfg.package_rules {
            if (rule.minimum_release_age.is_none() && rule.minimum_release_age_buffer.is_none())
                || !rule.matches(dep, None, dep_name, self.dep_type)
                || rule
                    .match_update_types
                    .as_ref()
                    .is_some_and(|set| !set.matches(self.update_type))
            {
                continue;
            }
            if let Some(age) = rule.minimum_release_age {
                self.age_seconds = age.0;
                self.age_source = Source::PackageRule;
            }
            if let Some(buffer) = rule.minimum_release_age_buffer {
                self.buffer_seconds = buffer.0;
                self.buffer_source = Source::PackageRule;
            }
        }
        if self.age_seconds > 0 {
            self.effective_seconds = self
                .age_seconds
                .checked_add(self.buffer_seconds)
                .ok_or(INVALID)?;
            // Keep the corresponding upstream integer milliseconds exact.
            if self.effective_seconds > ((1u64 << 53) - 1) / 1000 {
                return Err(INVALID);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Source, inspect, inspect_npm_checks};

    #[test]
    fn manager_ages_precede_preset_and_local_rules() -> Result<(), String> {
        let raw = r#"{
            extends:['config:best-practices'],
            minimumReleaseAge:'7 days', minimumReleaseAgeBuffer:'2 hours',
            npm:{minimumReleaseAge:'9 days',minimumReleaseAgeBuffer:'1 hour'},
            'github-actions':{minimumReleaseAge:'4 days',minimumReleaseAgeBuffer:null},
            packageRules:[{matchManagers:['npm'],matchUpdateTypes:['patch'],
                           minimumReleaseAge:'1 day'}]
        }"#;
        let report = inspect(raw)?;
        for row in report.decisions {
            let expected = match (row.manager, row.update_type) {
                ("npm", "patch") => (Source::PackageRule, Source::Manager, 90000),
                ("npm", _) => (Source::NpmPreset, Source::Manager, 262800),
                ("github-actions", _) => (Source::Manager, Source::Manager, 345600),
                ("custom.regex", _) => (Source::NpmPreset, Source::Repository, 266400),
                _ => panic!("unexpected probe"),
            };
            assert_eq!(
                (row.age_source, row.buffer_source, row.effective_seconds),
                expected
            );
        }
        let checks = inspect_npm_checks(raw)?;
        assert_eq!(checks.decisions[2].effective_seconds, 90000);
        assert!(
            checks
                .decisions
                .iter()
                .skip(4)
                .all(|d| d.effective_seconds == 0)
        );
        assert!(
            inspect("{extends:['config:best-practices'],cargo:{minimumReleaseAge:'1 day'}}")
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn preset_overrides_root_then_local_rules_override_preset() -> Result<(), String> {
        for restore in [false, true] {
            let rule = if restore {
                "{matchDatasources:['npm'],matchUpdateTypes:['major','minor','patch'],minimumReleaseAge:'7 days'}"
            } else {
                ""
            };
            let raw = format!(
                "{{extends:['config:best-practices','group:allNonMajor','group:definitelyTyped'],minimumReleaseAge:'7days',packageRules:[{rule}]}}"
            );
            let report = inspect(&raw)?;
            assert!(!report.full_config_supported);
            assert_eq!(report.decisions.len(), 20);
            for row in report.decisions {
                let (source, seconds) = if row.datasource != "npm" {
                    (Source::Repository, 606600)
                } else if restore && matches!(row.update_type, "major" | "minor" | "patch") {
                    (Source::PackageRule, 606600)
                } else {
                    (Source::NpmPreset, 261000)
                };
                assert_eq!((row.age_source, row.effective_seconds), (source, seconds));
                assert_eq!(
                    (row.buffer_source, row.buffer_seconds),
                    (Source::Default, 1800)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn independent_rule_order_buffer_and_null_reset() -> Result<(), String> {
        let report = inspect(
            r#"{
            extends:['config:best-practices'], minimumReleaseAgeBuffer:'1 hour',
            packageRules:[
                {matchManagers:['npm'], minimumReleaseAge:'2 days'},
                {matchDepTypes:['devDependencies'],minimumReleaseAgeBuffer:'3 minutes'},
                {matchUpdateTypes:['major'],minimumReleaseAge:null},
                {matchManagers:['custom.regex'],matchUpdateTypes:['digest'],minimumReleaseAgeBuffer:null}
            ]
        }"#,
        )?;
        for row in report.decisions {
            let expected = match (row.manager, row.dep_type, row.update_type) {
                ("github-actions", _, _) | (_, _, "major") => 0,
                ("npm", Some("devDependencies"), _) => 172980,
                ("npm", _, _) => 176400,
                ("custom.regex", _, "digest") => 259200,
                _ => 262800,
            };
            assert_eq!(row.effective_seconds, expected);
            assert_eq!(
                row.buffer_source,
                if matches!(row.dep_type, Some("devDependencies"))
                    || (row.manager == "custom.regex" && row.update_type == "digest")
                {
                    Source::PackageRule
                } else {
                    Source::Repository
                }
            );
        }
        Ok(())
    }

    #[test]
    fn optional_root_only_changes_missing_timestamp_decisions() -> Result<(), String> {
        let policy = |behaviour: &str| {
            format!(
                "{{extends:['config:best-practices','group:allNonMajor'],minimumReleaseAge:'7 days',{behaviour}}}"
            )
        };
        let defaults = inspect_npm_checks(&policy(""))?;
        let required_source = policy("minimumReleaseAgeBehaviour:'timestamp-required'");
        let required = inspect_npm_checks(&required_source)?;
        let optional_source = policy("minimumReleaseAgeBehaviour:'timestamp-optional'");
        let optional = inspect_npm_checks(&optional_source)?;
        assert_eq!(optional.schema, 1);
        assert!(!optional.full_config_supported);
        assert_eq!(optional.decisions.len(), 10);
        assert_eq!(defaults.decisions, required.decisions);
        assert!(
            defaults
                .decisions
                .iter()
                .any(|row| row.missing_timestamp_pending)
        );
        for (mut expected, observed) in defaults.decisions.into_iter().zip(optional.decisions) {
            assert_eq!(
                expected.missing_timestamp_pending,
                expected.effective_seconds > 0
            );
            expected.missing_timestamp_pending = false;
            assert_eq!(expected, observed);
        }
        assert!(inspect(&optional_source).is_err());
        let standalone = "{minimumReleaseAgeBehaviour:'timestamp-optional'}";
        assert!(crate::planner::config::read(&[standalone], &Default::default()).is_err());
        Ok(())
    }

    #[test]
    fn optional_root_projection_leaves_all_residual_validation_in_place() {
        for field in [
            "minimumReleaseAgeBehaviour:null",
            "minimumReleaseAgeBehaviour:'unknown'",
            "minimumReleaseAgeBehaviour:'timestamp-optional',minimumReleaseAgeBehaviour:'timestamp-required'",
            "minimumReleaseAgeBehaviour:'timestamp-optional',postUpgradeTasks:{}",
            "minimumReleaseAgeBehaviour:'timestamp-optional',minimumReleaseAge:'invalid'",
            "minimumReleaseAgeBehaviour:'timestamp-optional',npm:{minimumReleaseAgeBehaviour:'timestamp-required'}",
            "minimumReleaseAgeBehaviour:'timestamp-optional',patch:{minimumReleaseAgeBehaviour:'timestamp-required'}",
            "minimumReleaseAgeBehaviour:'timestamp-optional',packageRules:[{matchManagers:['npm'],minimumReleaseAgeBehaviour:'timestamp-required'}]",
            "minimumReleaseAgeBehaviour:'timestamp-optional',packageRules:[{matchManagers:['npm'],extends:['group:allNonMajor']}]",
            "minimumReleaseAgeBehaviour:'timestamp-optional',packageRules:[{minimumReleaseAge:'2 days'}]",
        ] {
            let source = format!("{{extends:['config:best-practices'],{field}}}");
            assert!(inspect_npm_checks(&source).is_err(), "{field}");
        }
    }

    #[test]
    fn incomplete_or_out_of_scope_observations_fail_closed() {
        for field in [
            "minimumReleaseAgeBuffer:'18446744073709551615s'",
            "minor:{minimumReleaseAge:'1 day'}",
            "packageRules:[{matchFileNames:['**'],minimumReleaseAge:'1 day'}]",
            "packageRules:[{matchCurrentVersion:'>=1',minimumReleaseAgeBuffer:'1 hour'}]",
            "automerge:'private-marker'",
        ] {
            let raw = format!("{{extends:['config:best-practices'],{field}}}");
            assert!(inspect(&raw).is_err(), "{field}");
        }
        assert!(inspect("{}").is_err());
    }
}
