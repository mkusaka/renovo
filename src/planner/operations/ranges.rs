//! Observe the pinned npm range policy on fixed or supplied declarations. No release
//! selection, manifest edit, pin approval or lockfile job is produced.
mod manifest;
use super::{INVALID, checked_with, probe};
use crate::planner::ranges::RangeStrategy;
pub(super) use manifest::visit;
pub use manifest::{ManifestReport, ManifestRequest, inspect_manifest};
use serde::Serialize;
use serde_json::{Map, Value};

const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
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
            RangeStrategy::Pin => Self::Pin,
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
pub(super) fn capture(root: &Map<String, Value>) -> Option<Vec<bool>> {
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
                    && [
                        "matchCurrentVersion",
                        "matchJsonata",
                        "matchSourceUrls",
                        "matchCategories",
                    ]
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

pub(super) fn decision(
    review: &super::Review,
    explicit: &[bool],
    dep: &crate::Dependency,
    name: &str,
    dep_type: &str,
) -> Result<(Strategy, Strategy), String> {
    let cfg = &review.settings;
    let first = cfg
        .package_rules
        .len()
        .checked_sub(explicit.len())
        .ok_or(INVALID)?;
    let base = cfg
        .manager_range("npm")
        .or(cfg.range_strategy)
        .map_or(Strategy::Auto, Strategy::from);
    let mut configured = if dep_type == "devDependencies" {
        Strategy::Pin
    } else {
        base
    };
    for (rule, widen) in cfg.package_rules[first..].iter().zip(explicit) {
        if let Some(strategy) = rule.range_strategy
            && rule.matches(dep, None, name, Some(dep_type))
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
    Ok((configured, strategy))
}

/// The best-practices dev pin rule follows root and manager options but
/// precedes local package rules. Only ordinary, non-security updates are probed.
pub fn inspect(source: &str) -> Result<Report, String> {
    let (review, explicit) = checked_with(source, capture).ok_or(INVALID)?;
    let mut dep = probe("npm", "npm");
    dep.file = "package.json".into();
    let mut decisions = Vec::with_capacity(SECTIONS.len() * 4);
    for dep_type in SECTIONS {
        for aliased in [false, true] {
            let name = if aliased { "alias" } else { "tool" };
            for (requirement, value) in [("exact", "1.2.3"), ("caret", "^1.2.3")] {
                dep.current.clear();
                dep.current.push_str(value);
                let (configured, strategy) = decision(&review, &explicit, &dep, name, dep_type)?;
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

/// Source of the observed pin policy. It confers no right to apply a pin.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DevPinSource {
    PinDevDependencies,
    PackageRule,
    BestPractices,
}

fn preview_strategy(root: &Map<String, Value>) -> Option<Vec<bool>> {
    // A clockless pin preview cannot evaluate manager windows, path
    // filters or exclusions. Never silently discard a selection policy.
    if let Some(options) = root.get("npm") {
        for (key, value) in options.as_object()? {
            match key.as_str() {
                "rangeStrategy" | "groupSingleUpdates" => {}
                "enabled" if value.as_bool() == Some(true) => {}
                _ => return None,
            }
        }
    }
    // Accept only reviewed companion presets and fields that cannot change
    // which declarations are selected. In particular a repository bump
    // strategy precedes the dev-specific preset rule in both public cases.
    if !root.keys().all(|key| {
        matches!(
            key.as_str(),
            "extends"
                | "$schema"
                | "packageRules"
                | "rangeStrategy"
                | "npm"
                | "minimumReleaseAge"
                | "customManagers"
                | "automerge"
                | "platformAutomerge"
                | "automergeType"
                | "prConcurrentLimit"
                | "prHourlyLimit"
                | "commitBodyTable"
                | "dependencyDashboard"
                | "postUpdateOptions"
        )
    }) || !root.get("extends")?.as_array()?.iter().all(|v| {
        matches!(
            v.as_str(),
            Some("group:allNonMajor" | "group:definitelyTyped")
        )
    }) {
        return None;
    }
    if let Some(items) = root.get("packageRules") {
        for item in items.as_array()? {
            if !item.as_object()?.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "description"
                        | "matchManagers"
                        | "matchDatasources"
                        | "matchUpdateTypes"
                        | "matchDepTypes"
                        | "matchPackageNames"
                        | "matchDepNames"
                        | "matchFileNames"
                        | "rangeStrategy"
                        | "groupName"
                        | "automerge"
                        | "automergeType"
                        | "platformAutomerge"
                        | "minimumReleaseAge"
                )
            }) {
                return None;
            }
        }
    }
    capture(root)
}

pub(crate) fn dev_pin_source(
    source: &str,
    manifest: &str,
    excluded: &mut std::collections::BTreeSet<String>,
) -> Option<DevPinSource> {
    if source.len() > 1024 * 1024 {
        return None;
    }
    if let Some((review, explicit)) = checked_with(source, preview_strategy) {
        // The dev pin preset follows all manager settings. Only subsequent
        // rules can override it. Report exceptions for already exact
        // declarations as well as ranges. Never silently omit a rule.
        if review
            .settings
            .package_rules
            .iter()
            .any(|rule| rule.range_strategy.is_some())
        {
            let report = manifest::evaluate(&review, &explicit, manifest, |name| {
                excluded.insert(name.to_owned());
            })
            .ok()?;
            if !report
                .counts
                .iter()
                .any(|row| row.dep_type == "devDependencies" && row.strategy == Strategy::Pin)
            {
                return None;
            }
        }
        return Some(DevPinSource::BestPractices);
    }
    // Exact standalone selectors only. No inherited or unknown options
    // are removed to turn an incompatible policy into a preview.
    let config = super::document::parse(source).ok()?;
    if config == serde_json::json!({"extends":[":pinDevDependencies"]}) {
        Some(DevPinSource::PinDevDependencies)
    } else if config
        == serde_json::json!({"packageRules":[{"matchDepTypes":["devDependencies"],"rangeStrategy":"pin"}]})
    {
        Some(DevPinSource::PackageRule)
    } else {
        None
    }
}
