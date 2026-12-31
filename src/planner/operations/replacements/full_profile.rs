//! Bridge an already exact-validated full best-practices catalog to the
//! existing literal npm replacement catalog. No new replacement resolver.
use super::{CATALOG_RULES, CATALOG_SHA256, Compiled, preview};
use crate::planner::operations::ranges::Strategy;
use semver::Version;
use serde::Serialize;
use serde_json::{Map, Value, json};

const INVALID: &str = "unsupported original full replacement stage";
const TOTAL_REPLACEMENT_RULES: usize = 171;

pub(in crate::planner::operations) struct FullCatalog {
    compiled: Compiled,
    full_indices: Vec<usize>,
}

#[derive(Debug, Serialize)]
pub(in crate::planner::operations) struct Selection {
    pub(in crate::planner::operations) name: String,
    pub(in crate::planner::operations) version: Option<String>,
    literal_matched_indices: Vec<usize>,
    full_matched_indices: Vec<usize>,
}

fn literal_other(rule: &Map<String, Value>, selector: &str, current: &str) -> bool {
    rule.get(selector)
        .and_then(Value::as_array)
        .is_some_and(|items| {
            !items.is_empty()
                && items.iter().all(|item| {
                    item.as_str().is_some_and(|name| {
                        !name.is_empty()
                            && name != current
                            && name.bytes().all(|byte| {
                                byte.is_ascii_lowercase()
                                    || byte.is_ascii_digit()
                                    || b".-_".contains(&byte)
                            })
                    })
                })
        })
}

/// The two fixed rule arrays do not alter npm identity/registry/version
/// interpretation before matching the literal replacement names. The sole
/// Node versioning exception is distinct and cannot have a literal npm
/// replacement. Existing generic source selector coverage is separate.
fn stable_npm_interpretation(rule: &Map<String, Value>) -> bool {
    let other = literal_other(rule, "matchDatasources", "npm")
        || literal_other(rule, "matchManagers", "npm");
    if [
        "overrideDatasource",
        "overrideDepName",
        "overridePackageName",
        "sourceUrl",
        "registryUrls",
        "extractVersion",
        "versionCompatibility",
        "force",
        "enabled",
    ]
    .iter()
    .any(|key| rule.contains_key(*key))
        && !other
    {
        return false;
    }
    if rule.contains_key("versioning") && !other {
        let exact_node = rule.get("versioning") == Some(&json!("node"))
            && rule.get("matchManagers") == Some(&json!(["npm"]))
            && rule.get("matchPackageNames") == Some(&json!(["@types/node"]))
            && rule.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "description" | "versioning" | "matchManagers" | "matchPackageNames"
                )
            });
        if !exact_node {
            return false;
        }
    }
    if let Some(strategy) = rule.get("rangeStrategy")
        && (strategy.as_str() != Some("pin")
            || rule.get("matchDepTypes")
                != Some(&json!(["devDependencies", "dev-dependencies", "dev"]))
            || rule.keys().any(|key| {
                !matches!(
                    key.as_str(),
                    "description" | "rangeStrategy" | "matchDepTypes"
                )
            }))
    {
        return false;
    }
    !rule.contains_key("replacementApproach") && !rule.contains_key("replacement")
}

impl FullCatalog {
    pub(in crate::planner::operations) fn parse_verified(rows: &[Value]) -> Result<Self, String> {
        let mut projection = Vec::new();
        let mut full_indices = Vec::new();
        let mut total = 0;
        for (index, row) in rows.iter().enumerate() {
            let rule = row.as_object().ok_or(INVALID)?;
            if !stable_npm_interpretation(rule) {
                return Err(INVALID.into());
            }
            if !rule.keys().any(|key| key.starts_with("replacement")) {
                continue;
            }
            total += 1;
            // Non-npm replacement effects must have an explicit separate
            // datasource selector; arbitrary templates are not projected.
            if literal_other(rule, "matchDatasources", "npm") {
                continue;
            }
            if rule.get("matchDatasources") != Some(&json!(["npm"]))
                || rule.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "description"
                            | "matchDatasources"
                            | "matchPackageNames"
                            | "matchCurrentVersion"
                            | "replacementName"
                            | "replacementVersion"
                    )
                })
            {
                return Err(INVALID.into());
            }
            let names = rule.get("matchPackageNames").ok_or(INVALID)?;
            let replacement = rule.get("replacementName").ok_or(INVALID)?;
            // Canonical alphabetical keys match the existing 136-rule
            // exact literal bundle, including explicit nulls.
            projection.push(json!({"current":rule.get("matchCurrentVersion"),"names":names,"replacement":replacement,"version":rule.get("replacementVersion")}));
            full_indices.push(index);
        }
        if total != TOTAL_REPLACEMENT_RULES || projection.len() != CATALOG_RULES {
            return Err(INVALID.into());
        }
        let canonical =
            serde_json::to_string(&json!({"rules":projection,"schema":1})).map_err(|_| INVALID)?;
        let compiled = Compiled::parse(&canonical)?;
        if compiled.by_name.contains_key("@types/node") {
            return Err(INVALID.into());
        }
        Ok(Self {
            compiled,
            full_indices,
        })
    }

    pub(in crate::planner::operations) fn catalog_sha256(&self) -> &'static str {
        CATALOG_SHA256
    }

    pub(in crate::planner::operations) fn possible_full_indices(
        &self,
        package: &str,
    ) -> Vec<usize> {
        self.compiled
            .by_name
            .get(package)
            .into_iter()
            .flatten()
            .map(|&i| self.full_indices[i])
            .collect()
    }

    pub(in crate::planner::operations) fn lookup(
        &self,
        package: &str,
        current: &str,
        locked: &Version,
    ) -> Option<Selection> {
        let value = self.compiled.lookup(package, current, locked)?;
        Some(Selection {
            name: value.name,
            version: value.version,
            full_matched_indices: value
                .matched_rules
                .iter()
                .map(|&i| self.full_indices[i])
                .collect(),
            literal_matched_indices: value.matched_rules,
        })
    }
}

/// A replacement with no specified version still has a rename proposal.
/// Preserve the actual declared value; never invent target release metadata.
pub(in crate::planner::operations) fn declared_value(
    current: &str,
    version: Option<&str>,
    strategy: Strategy,
) -> Option<String> {
    match version {
        Some(target) => preview::value(current, target, strategy),
        None => Some(current.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_identity_versioning_and_range_transforms_fail() {
        for rule in [
            json!({"overrideDatasource":"npm"}),
            json!({"versioning":"node","matchManagers":["npm"]}),
            json!({"rangeStrategy":"pin"}),
            json!({"enabled":false,"matchManagers":["npm"]}),
            json!({"replacementApproach":"alias"}),
        ] {
            assert!(!stable_npm_interpretation(rule.as_object().unwrap()));
        }
        assert!(stable_npm_interpretation(json!({"versioning":"node","matchManagers":["npm"],"matchPackageNames":["@types/node"]}).as_object().unwrap()));
        assert!(stable_npm_interpretation(
            json!({"overrideDatasource":"forgejo-tags","matchDatasources":["github-tags"]})
                .as_object()
                .unwrap()
        ));
        assert_eq!(
            declared_value("^11.11.12", None, Strategy::Bump).as_deref(),
            Some("^11.11.12")
        );
    }
}
