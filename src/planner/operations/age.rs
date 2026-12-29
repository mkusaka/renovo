//! Read-only default-policy probes matching the pinned Renovate oracle.
//! These are not release eligibility checks. No repository clock, extracted
//! package-manager age, vulnerability override or target candidate is assumed.
use super::{INVALID, checked};
use crate::{Dependency, planner::Config};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Default,
    Repository,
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
        || ![
            "extends",
            "matchSourceUrls",
            "matchCategories",
            "matchCurrentVersion",
            "matchFileNames",
        ]
        .iter()
        .any(|key| rule.contains_key(*key))
}

const PROBES: [(&str, &str, Option<&str>); 4] = [
    ("npm", "npm", Some("dependencies")),
    ("npm", "npm", Some("devDependencies")),
    ("github-actions", "github-tags", Some("action")),
    ("custom.regex", "npm", None),
];
const KINDS: [&str; 5] = ["major", "minor", "patch", "digest", "pinDigest"];

/// Return twenty policy observations for the fixed 'tool' 1.2.3 fixture.
/// Only direct root and ordered rule overrides of the pinned age policy
/// participate. Unsupported per-kind age layers fail instead of guessing
/// how a full Renovate run would apply them.
pub fn inspect(source: &str) -> Result<Report, String> {
    let review = checked(source).ok_or(INVALID)?;
    let cfg = &review.settings;
    if !review.age_probes_supported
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
    let mut decisions = Vec::with_capacity(PROBES.len() * KINDS.len());
    for (manager, datasource, dep_type) in PROBES {
        let dep = Dependency {
            manager: manager.into(),
            datasource: datasource.into(),
            name: "tool".into(),
            current: "1.2.3".into(),
            file: String::new(),
        };
        for update_type in KINDS {
            let mut decision = Decision {
                manager,
                datasource,
                dep_type,
                update_type,
                age_seconds: 0,
                buffer_seconds: 1800,
                effective_seconds: 0,
                age_source: Source::Default,
                buffer_source: Source::Default,
            };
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

impl Decision {
    fn apply(&mut self, cfg: &Config, dep: &Dependency) -> Result<(), &'static str> {
        if let Some(age) = cfg.minimum_release_age {
            self.age_seconds = age.0;
            self.age_source = Source::Repository;
        }
        if let Some(buffer) = cfg.minimum_release_age_buffer {
            self.buffer_seconds = buffer.0;
            self.buffer_source = Source::Repository;
        }
        // security:minimumReleaseAgeNpm adds a datasource rule after root
        // settings. This also applies to npm-backed custom regex managers.
        // None of these five probes is a pin or lock-maintenance update.
        if self.datasource == "npm" {
            self.age_seconds = 3 * 86400;
            self.age_source = Source::NpmPreset;
        }
        for rule in &cfg.package_rules {
            if (rule.minimum_release_age.is_none() && rule.minimum_release_age_buffer.is_none())
                || !rule.accepts_type(self.dep_type)
                || !rule.targets(dep, None)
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
    use super::{Source, inspect};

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
