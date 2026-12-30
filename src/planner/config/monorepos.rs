//! Expand only the verified lib/data/monorepo.json from the pinned revision.
//! The caller supplies those exact bytes. No local path or URL is opened.
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

// f9ee0f07010bbb1d12c10a3119d24c4d916ff114. Refresh alongside the oracle.
const SHA256: &str = "aa7239faca42a3d2a33a9c955f5a71e8f3258d50c7e6501563cac05412a97282";
const INVALID: &str = "expected the pinned monorepo inventory";

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Inventory {
    #[serde(rename = "$schema")]
    _schema: String,
    repo_groups: BTreeMap<String, Selector>,
    org_groups: BTreeMap<String, String>,
    pattern_groups: BTreeMap<String, Selector>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Selector {
    Single(String),
    Many(Vec<String>),
}

impl Selector {
    fn into_list(self) -> Vec<String> {
        match self {
            Self::Single(value) => vec![value],
            Self::Many(values) => values,
        }
    }
}

impl Inventory {
    pub(super) fn verified(raw: &str) -> Result<Self, String> {
        if format!("{:x}", Sha256::digest(raw)) != SHA256 {
            return Err(INVALID.into());
        }
        serde_json::from_str(raw).map_err(|_| INVALID.into())
    }

    // Match the preset generator's overwrite order, including clarity.
    // Return just one selector. No sibling group is enabled implicitly.
    fn selector(&self, id: &str) -> Option<Value> {
        let values = |spec: &Selector| match spec {
            Selector::Single(item) => json!([item]),
            Selector::Many(items) => json!(items),
        };
        if let Some(patterns) = self.pattern_groups.get(id) {
            return Some(json!({"matchPackageNames":values(patterns)}));
        }
        if let Some(prefix) = self.org_groups.get(id) {
            return Some(json!({"matchSourceUrls":[format!("{prefix}**")]}));
        }
        Some(json!({"matchSourceUrls":values(self.repo_groups.get(id)?)}))
    }

    pub(super) fn individual(&self, name: &str) -> Option<Value> {
        if let Some(id) = name.strip_prefix("monorepo:") {
            return self.selector(id);
        }
        let id = name.strip_prefix("group:")?.strip_suffix("Monorepo")?;
        self.selector(id)?;
        Some(json!({"packageRules":[{
            "extends":[format!("monorepo:{id}")],
            "groupName":format!("{id} monorepo"),
            "matchUpdateTypes":["digest","patch","minor","major"]
        }]}))
    }

    fn rules(mut self) -> Value {
        // All three sections in the pinned file are sorted. Preserve the
        // resolver's section order: package names can override source groups.
        let mut rules = Vec::with_capacity(
            self.repo_groups.len() + self.org_groups.len() + self.pattern_groups.len(),
        );
        let mut append = |id: String, key: &str, values: Vec<String>| {
            rules.push(json!({
                (key):values,
                "groupName":format!("{id} monorepo"),
                "matchUpdateTypes":["digest","patch","minor","major"]
            }));
        };
        for (id, selectors) in self.repo_groups {
            // Upstream inserts the same ID twice for clarity. Assignment
            // replaces its selector without moving its original position.
            if let Some(patterns) = self.pattern_groups.remove(&id) {
                append(id, "matchPackageNames", patterns.into_list());
            } else {
                append(id, "matchSourceUrls", selectors.into_list());
            }
        }
        for (id, prefix) in self.org_groups {
            append(id, "matchSourceUrls", vec![format!("{prefix}**")]);
        }
        for (id, selectors) in self.pattern_groups {
            append(id, "matchPackageNames", selectors.into_list());
        }
        json!({"packageRules":rules})
    }
}

pub(super) fn expand(raw: &str) -> Result<Value, String> {
    Ok(Inventory::verified(raw)?.rules())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duplicate_id_keeps_its_first_position_and_last_selector() {
        let sample = json!({
            "$schema":"example",
            "orgGroups":{},
            "patternGroups":{"a":"example"},
            "repoGroups":{"a":"https://example.org/a","b":"https://example.org/b"}
        });
        let inventory: Inventory = serde_json::from_value(sample).unwrap();
        assert_eq!(
            inventory.individual("monorepo:a"),
            Some(json!({"matchPackageNames":["example"]}))
        );
        let expanded = inventory.rules();
        let rules = expanded["packageRules"].as_array().unwrap();
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0]["matchPackageNames"], json!(["example"]));
        assert!(rules[0].get("matchSourceUrls").is_none());
        assert_eq!(rules[1]["groupName"], "b monorepo");
    }

    #[test]
    fn selectors_expand_in_repository_organization_then_pattern_order() {
        let sample = json!({
            "$schema":"example",
            "orgGroups":{"tools":"https://example.org/tools/"},
            "patternGroups":{"core":["demo","demo-core"]},
            "repoGroups":{"widget":["https://example.org/a","https://example.org/b"]}
        });
        assert!(expand(&sample.to_string()).is_err());
        let inventory: Inventory = serde_json::from_value(sample).unwrap();
        assert_eq!(
            inventory.individual("monorepo:widget"),
            Some(json!({"matchSourceUrls":["https://example.org/a","https://example.org/b"]}))
        );
        assert_eq!(
            inventory.individual("monorepo:tools"),
            Some(json!({"matchSourceUrls":["https://example.org/tools/**"]}))
        );
        let group = inventory.individual("group:widgetMonorepo").unwrap();
        assert_eq!(
            group["packageRules"][0]["extends"],
            json!(["monorepo:widget"])
        );
        assert_eq!(group["packageRules"][0]["groupName"], "widget monorepo");
        for invalid in [
            "monorepo:Widget",
            "group:unknownMonorepo",
            "group:widget",
            "group:widgetMonorepo-extra",
        ] {
            assert!(inventory.individual(invalid).is_none());
        }
        let expanded = inventory.rules();
        let rules = expanded["packageRules"].as_array().unwrap();
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0]["matchSourceUrls"].as_array().unwrap().len(), 2);
        assert_eq!(
            rules[1]["matchSourceUrls"],
            json!(["https://example.org/tools/**"])
        );
        assert_eq!(rules[2]["matchPackageNames"], json!(["demo", "demo-core"]));
        assert_eq!(rules[2]["groupName"], "core monorepo");
    }
}
