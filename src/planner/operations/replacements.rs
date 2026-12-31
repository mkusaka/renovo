//! Pinned literal npm replacement intent, separate from any executable plan.
//! No package rename, release lookup, lock edit or publication is authorized.
pub(super) mod full_profile;
mod preview;
use super::{INVALID, checked_with, groups, ranges};
use crate::{
    Dependency,
    lockfile::package_name,
    planner::{matching::Constraint, versioning::Versioning},
};
pub use preview::{PatchReport, preview};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const CATALOG_SHA256: &str = "fb3828838bd89e61fa3e318bda8322a0fbe60e3fa2622529488987640ea1eee8";
const CATALOG_RULES: usize = 136;
const MAX_OBSERVATIONS: usize = 4096;
const MAX_SAFE: u64 = (1u64 << 53) - 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    profile: Profile,
    catalog: String,
    observed: Observed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    base: String,
    config: String,
    config_sha256: String,
    manifest: String,
    manifest_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    base: String,
    declarations: Vec<Observation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    dep_type: String,
    dep_name: String,
    package_name: String,
    current: String,
    current_version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema: u8,
    rules: Vec<RawRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    names: Vec<String>,
    current: Option<String>,
    replacement: String,
    version: Option<String>,
}

enum Current {
    Any,
    Selector(Version),
    Range(Constraint),
}

struct Rule {
    current: Current,
    replacement: String,
    version: Option<String>,
}

struct Compiled {
    rules: Vec<Rule>,
    by_name: BTreeMap<String, Vec<usize>>,
    unmatchable_names: usize,
}

fn stable(value: &str) -> Option<Version> {
    if value.len() > 128 {
        return None;
    }
    let version = Version::parse(value).ok()?;
    (version.pre.is_empty()
        && version.build.is_empty()
        && [version.major, version.minor, version.patch]
            .into_iter()
            .all(|v| v <= MAX_SAFE)
        && version.to_string() == value)
        .then_some(version)
}

// Only ordinary exact, caret and tilde declarations are admitted.
// An exact selector in Renovate tests the selector version against the
// declaration rather than testing the independently locked version.
fn declaration_matches(current: &str, version: &Version) -> bool {
    let lower = current.strip_prefix(['^', '~']).unwrap_or(current);
    let Some(lower) = stable(lower) else {
        return false;
    };
    if current.starts_with(['^', '~']) {
        VersionReq::parse(current).is_ok_and(|req| req.matches(version))
    } else {
        lower == *version
    }
}

impl Current {
    fn compile(raw: Option<String>) -> Result<Self, String> {
        let Some(value) = raw else {
            return Ok(Self::Any);
        };
        if let Some(exact) = stable(&value) {
            return Ok(Self::Selector(exact));
        }
        let parsed: Constraint =
            serde_json::from_value(Value::String(value)).map_err(|_| INVALID)?;
        match parsed {
            Constraint::Ranges(_) => Ok(Self::Range(parsed)),
            Constraint::Pattern(..) => Err(INVALID.into()),
        }
    }

    fn matches(&self, declaration: &str, observed: &Version) -> bool {
        match self {
            Self::Any => true,
            Self::Selector(exact) => declaration_matches(declaration, exact),
            Self::Range(range) => range.matches(observed),
        }
    }
}

impl Compiled {
    fn parse(source: &str) -> Result<Self, String> {
        if source.len() > 65_536
            || format!("{:x}", Sha256::digest(source.as_bytes())) != CATALOG_SHA256
        {
            return Err(INVALID.into());
        }
        let catalog: Catalog = serde_json::from_str(source).map_err(|_| INVALID)?;
        if catalog.schema != 1 || catalog.rules.len() != CATALOG_RULES {
            return Err(INVALID.into());
        }
        let compiled = Self::compile(catalog.rules)?;
        if compiled.unmatchable_names != 1
            || compiled
                .rules
                .iter()
                .filter(|r| r.version.is_none())
                .count()
                != 2
        {
            return Err(INVALID.into());
        }
        Ok(compiled)
    }

    fn compile(raw: Vec<RawRule>) -> Result<Self, String> {
        let mut rules = Vec::with_capacity(raw.len());
        let mut by_name = BTreeMap::<String, Vec<usize>>::new();
        let mut unmatchable_names = 0;
        for (index, rule) in raw.into_iter().enumerate() {
            if !package_name(&rule.replacement)
                || rule.version.as_ref().is_some_and(|v| stable(v).is_none())
                || rule.names.is_empty()
                || rule.names.len() > 128
            {
                return Err(INVALID.into());
            }
            let mut here = BTreeSet::new();
            for name in rule.names {
                if !here.insert(name.clone()) {
                    return Err(INVALID.into());
                }
                if !package_name(&name) {
                    // The pinned historical react-query/devtools selector
                    // cannot identify an ordinary canonical npm declaration.
                    if name != "react-query/devtools" {
                        return Err(INVALID.into());
                    }
                    unmatchable_names += 1;
                    continue;
                }
                by_name.entry(name).or_default().push(index);
            }
            rules.push(Rule {
                current: Current::compile(rule.current)?,
                replacement: rule.replacement,
                version: rule.version,
            });
        }
        Ok(Self {
            rules,
            by_name,
            unmatchable_names,
        })
    }

    fn lookup(&self, package: &str, current: &str, observed: &Version) -> Option<Replacement> {
        let mut selected = None::<Replacement>;
        for &index in self.by_name.get(package)? {
            let rule = &self.rules[index];
            if !rule.current.matches(current, observed) {
                continue;
            }
            let result = selected.get_or_insert_with(|| Replacement {
                name: rule.replacement.clone(),
                version: None,
                matched_rules: Vec::new(),
            });
            result.name.clone_from(&rule.replacement);
            if let Some(version) = &rule.version {
                result.version = Some(version.clone());
            }
            result.matched_rules.push(index);
        }
        selected
    }
}

#[derive(Debug, Serialize)]
struct Replacement {
    name: String,
    version: Option<String>,
    matched_rules: Vec<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    NoPinnedReplacement,
    ReplacementConflict,
    ReplacementVersionUnspecified,
}

#[derive(Debug, Serialize)]
struct Decision {
    status: Status,
    ordinary_held: bool,
    replacement: Option<Replacement>,
}

impl Decision {
    fn new(replacement: Option<Replacement>) -> Self {
        let status = match &replacement {
            None => Status::NoPinnedReplacement,
            Some(value) if value.version.is_none() => Status::ReplacementVersionUnspecified,
            Some(_) => Status::ReplacementConflict,
        };
        Self {
            status,
            ordinary_held: replacement.is_some(),
            replacement,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    expected_base: String,
    catalog_rules: usize,
    unmatchable_catalog_names: usize,
    checked: usize,
    decisions: Vec<Decision>,
    executable: bool,
}

fn base_valid(base: &str) -> bool {
    matches!(base.len(), 40 | 64)
        && base.bytes().all(|b| b.is_ascii_hexdigit())
        && base.bytes().any(|b| b != b'0')
}

fn digest_valid(value: &str, digest: &str) -> bool {
    value.len() <= 1_048_576 && format!("{:x}", Sha256::digest(value.as_bytes())) == digest
}

pub fn inspect(request: Request) -> Result<Report, String> {
    inspect_scope(&request)
}

fn inspect_scope(request: &Request) -> Result<Report, String> {
    if request.schema != 1
        || !base_valid(&request.base)
        || request.profile.base != request.base
        || request.observed.base != request.base
        || request.observed.declarations.is_empty()
        || request.observed.declarations.len() > MAX_OBSERVATIONS
        || !digest_valid(&request.profile.config, &request.profile.config_sha256)
        || !digest_valid(&request.profile.manifest, &request.profile.manifest_sha256)
    {
        return Err(INVALID.into());
    }
    let compiled = Compiled::parse(&request.catalog)?;
    let (review, _) = checked_with(&request.profile.config, groups::capture).ok_or(INVALID)?;
    let settings = &review.settings;
    if settings.enabled == Some(false)
        || settings
            .enabled_managers
            .as_ref()
            .is_some_and(|list| !list.iter().any(|name| name == "npm"))
    {
        return Err(INVALID.into());
    }
    let mut wanted = BTreeMap::new();
    for (index, item) in request.observed.declarations.iter().enumerate() {
        let observed = stable(&item.current_version).ok_or(INVALID)?;
        if !matches!(
            item.dep_type.as_str(),
            "dependencies" | "devDependencies" | "optionalDependencies" | "peerDependencies"
        ) || !package_name(&item.dep_name)
            || !package_name(&item.package_name)
            || item.current.len() > 128
            || !declaration_matches(&item.current, &observed)
            || wanted
                .insert(
                    (item.dep_type.as_str(), item.dep_name.as_str()),
                    (index, item, observed),
                )
                .is_some()
        {
            return Err(INVALID.into());
        }
    }
    let mut decisions = (0..wanted.len()).map(|_| None).collect::<Vec<_>>();
    ranges::visit(
        &request.profile.manifest,
        |section, name, package, current| {
            let Some((index, item, observed)) = wanted.get(&(section, name)) else {
                return Ok(());
            };
            if decisions[*index].is_some()
                || package != item.package_name
                || current != item.current
            {
                return Err(INVALID.into());
            }
            let dep = Dependency {
                file: "package.json".into(),
                manager: "npm".into(),
                datasource: "npm".into(),
                name: package.into(),
                current: current.into(),
            };
            let ignored = settings.file_scope(&dep).ok_or(INVALID)?;
            if settings
                .ignore_deps
                .iter()
                .chain(ignored)
                .any(|ignored| ignored == name)
            {
                return Err(INVALID.into());
            }
            let matching = || {
                settings
                    .package_rules
                    .iter()
                    .filter(|rule| rule.matches(&dep, None, name, Some(section)))
            };
            let versioning = matching()
                .rev()
                .find_map(|rule| rule.versioning)
                .unwrap_or(settings.versioning);
            if !matches!(versioning, Versioning::Npm | Versioning::Semver)
                || !settings
                    .policy_for_rules(&dep, name, "replacement", Some(observed), None, matching())
                    .enabled
            {
                return Err(INVALID.into());
            }
            decisions[*index] = Some(Decision::new(compiled.lookup(package, current, observed)));
            Ok(())
        },
    )?;
    let decisions = decisions
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(INVALID)?;
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        expected_base: request.base.clone(),
        catalog_rules: compiled.rules.len(),
        unmatchable_catalog_names: compiled.unmatchable_names,
        checked: decisions.len(),
        decisions,
        executable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str, current: Option<&str>, replacement: &str, version: Option<&str>) -> RawRule {
        RawRule {
            names: vec![name.into()],
            current: current.map(str::to_owned),
            replacement: replacement.into(),
            version: version.map(str::to_owned),
        }
    }

    #[test]
    fn exact_selector_is_tested_against_declared_range_not_actual_locked_version()
    -> Result<(), String> {
        let exact = Current::compile(Some("1.6.1".into()))?;
        let observed = stable("1.7.0").unwrap();
        assert!(declaration_matches("^1.6.0", &observed));
        assert!(exact.matches("^1.6.0", &observed));
        assert!(!exact.matches("1.7.0", &observed));
        assert!(!exact.matches("~1.7.0", &observed));
        assert!(!declaration_matches("1.6.1", &observed));
        assert!(!declaration_matches("^1.6.0", &stable("2.0.0").unwrap()));
        Ok(())
    }

    #[test]
    fn ordinary_range_selector_uses_observed_version_and_preserves_rule_order() -> Result<(), String>
    {
        let catalog = Compiled::compile(vec![
            raw("faker", Some(">=5.0.0"), "@faker-js/faker", Some("5.5.3")),
            raw(
                "faker",
                Some(">=4.0.0 <5.0.0"),
                "@faker-js/faker",
                Some("4.1.0"),
            ),
            raw("faker", Some("<4.0.0"), "@faker-js/faker", Some("3.1.0")),
        ])?;
        for (decl, actual, version, index) in [
            ("^5.0.0", "5.4.0", "5.5.3", 0),
            ("^4.0.0", "4.2.1", "4.1.0", 1),
            ("^3.0.0", "3.2.0", "3.1.0", 2),
        ] {
            let replacement = catalog
                .lookup("faker", decl, &stable(actual).unwrap())
                .unwrap();
            assert_eq!(replacement.name, "@faker-js/faker");
            assert_eq!(replacement.version.as_deref(), Some(version));
            assert_eq!(replacement.matched_rules, [index]);
            assert!(Decision::new(Some(replacement)).ordinary_held);
        }
        assert!(
            catalog
                .lookup("not-faker", "1.0.0", &stable("1.0.0").unwrap())
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn versionless_and_noncanonical_catalog_entries_never_become_executable() {
        let catalog = Compiled::compile(vec![
            raw("framer-motion", Some(">=11.11.12"), "motion", None),
            raw(
                "react-query/devtools",
                Some(">=2.0.0 <4.0.0"),
                "@tanstack/react-query-devtools",
                Some("4.0.0"),
            ),
        ])
        .unwrap();
        assert_eq!(catalog.unmatchable_names, 1);
        assert!(
            catalog
                .lookup("react-query/devtools", "2.0.0", &stable("2.0.0").unwrap())
                .is_none()
        );
        let decision = Decision::new(catalog.lookup(
            "framer-motion",
            "^11.11.12",
            &stable("11.12.0").unwrap(),
        ));
        assert!(decision.ordinary_held);
        assert!(matches!(
            decision.status,
            Status::ReplacementVersionUnspecified
        ));
        assert!(decision.replacement.unwrap().version.is_none());
        assert!(Compiled::compile(vec![raw("danger|pipe", None, "other", None)]).is_err());
        assert!(
            Compiled::compile(vec![raw(
                "widget",
                None,
                "https://example.invalid/archive",
                None
            )])
            .is_err()
        );
        assert!(Compiled::compile(vec![raw("widget", None, "other", Some("1.0.0-rc"))]).is_err());
        assert!(Compiled::compile(vec![raw("widget", Some("/x/"), "other", None)]).is_err());
        assert!(Compiled::parse(r#"{"schema":1,"rules":[]}"#).is_err());
    }
}
