//! Observe the pinned npm range policy on fixed declarations. No release
//! selection, manifest edit, pin approval or lockfile job is produced.
use super::{INVALID, checked_with, probe};
use crate::planner::ranges::RangeStrategy;
use serde::Serialize;
use serde_json::{Map, Value};

const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Strategy {
    Auto,
    Replace,
    Bump,
    Pin,
    Widen,
    UpdateLockfile,
}

impl From<RangeStrategy> for Strategy {
    fn from(strategy: RangeStrategy) -> Self {
        match strategy {
            RangeStrategy::Auto => Self::Auto,
            RangeStrategy::Replace => Self::Replace,
            RangeStrategy::Bump => Self::Bump,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub dep_type: &'static str,
    pub aliased: bool,
    pub requirement: &'static str,
    pub configured: Strategy,
    pub strategy: Strategy,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u8,
    pub full_config_supported: bool,
    pub decisions: Vec<Decision>,
}

// The executable resolver lowers an explicit peer-only widen to auto.
// Retain that distinction in the inspection, even when outcomes coincide.
fn capture(root: &Map<String, Value>) -> Option<Vec<bool>> {
    if !root.get("extends")?.as_array()?.iter().all(|name| {
        matches!(
            name.as_str(),
            Some("group:allNonMajor" | "group:definitelyTyped")
        )
    }) {
        return None;
    }
    let mut explicit = Vec::new();
    if let Some(rules) = root.get("packageRules") {
        let rules = rules.as_array()?;
        if rules.len() > 4096 {
            return None;
        }
        for rule in rules {
            let rule = rule.as_object()?;
            if rule.contains_key("extends")
                || (rule.contains_key("rangeStrategy")
                    && ["matchCurrentVersion", "matchSourceUrls", "matchCategories"]
                        .iter()
                        .any(|key| rule.contains_key(*key)))
            {
                return None;
            }
            explicit.push(rule.get("rangeStrategy").and_then(Value::as_str) == Some("widen"));
        }
    }
    Some(explicit)
}

/// The best-practices dev pin rule follows root and manager options but
/// precedes local package rules. Only ordinary, non-security updates are probed.
pub fn inspect(source: &str) -> Result<Report, String> {
    let (review, explicit) = checked_with(source, capture).ok_or(INVALID)?;
    let cfg = &review.settings;
    let first = cfg
        .package_rules
        .len()
        .checked_sub(explicit.len())
        .ok_or(INVALID)?;
    let base = cfg
        .npm
        .range_strategy
        .or(cfg.range_strategy)
        .map_or(Strategy::Auto, Strategy::from);
    let mut dep = probe("npm", "npm");
    dep.file = "package.json".into();
    let mut decisions = Vec::with_capacity(SECTIONS.len() * 4);
    for dep_type in SECTIONS {
        for aliased in [false, true] {
            let name = if aliased { "alias" } else { "tool" };
            for (requirement, value) in [("exact", "1.2.3"), ("caret", "^1.2.3")] {
                dep.current.clear();
                dep.current.push_str(value);
                let mut configured = if dep_type == "devDependencies" {
                    Strategy::Pin
                } else {
                    base
                };
                for (rule, widen) in cfg.package_rules[first..].iter().zip(&explicit) {
                    if let Some(strategy) = rule.range_strategy
                        && rule.accepts_type(Some(dep_type))
                        && rule.named_targets(&dep, None, name)
                    {
                        configured = if *widen {
                            Strategy::Widen
                        } else {
                            strategy.into()
                        };
                    }
                }
                let strategy = match configured {
                    Strategy::Auto if dep_type == "peerDependencies" => Strategy::Widen,
                    Strategy::Auto => Strategy::UpdateLockfile,
                    other => other,
                };
                decisions.push(Decision {
                    dep_type,
                    aliased,
                    requirement,
                    configured,
                    strategy,
                });
            }
        }
    }
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        decisions,
    })
}
