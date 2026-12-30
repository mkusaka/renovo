//! Count incompatible options without returning repository data or parser errors.
//! Inspection does not authorize an update or supply a stripped configuration.
use super::{Config, Rule, config, document};
use serde::{Deserializer, Serialize, de};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub unsupported_root_keys: usize,
    pub unsupported_rule_keys: usize,
    pub unresolved_extends: usize,
    pub malformed_config: usize,
}

// Ask the same derived decoder used by the planner for its allowed field names.
// This includes explicit renames and keeps root and rule scopes independent.
#[derive(Default)]
struct Fields(&'static [&'static str]);

impl<'de> Deserializer<'de> for &mut Fields {
    type Error = de::value::Error;

    fn deserialize_struct<V: de::Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Self::Error> {
        self.0 = fields;
        Err(de::Error::custom("field inventory complete"))
    }

    fn deserialize_any<V: de::Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("expected a struct"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
        byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct map
        enum identifier ignored_any
    }
}

fn fields<T: de::DeserializeOwned>() -> &'static [&'static str] {
    let mut decoder = Fields::default();
    let _ = T::deserialize(&mut decoder);
    decoder.0
}

fn accepts_parent(name: &str, rule: bool) -> bool {
    let parent = json!({"extends":[name]});
    let probe = if rule {
        json!({"packageRules":[parent]})
    } else {
        parent
    };
    config::read(&[&probe.to_string()], &BTreeMap::new()).is_ok()
}

impl Report {
    fn check_scope(
        &mut self,
        object: &mut Map<String, Value>,
        allowed: &[&str],
        rule: bool,
        remaining: &mut usize,
    ) {
        let initial = object.len();
        object.retain(|k, _| {
            matches!(k.as_str(), "extends" | "ignorePresets")
                || allowed.contains(&k.as_str())
                || !rule && config::manager_key(k)
        });
        if rule {
            self.unsupported_rule_keys += initial - object.len();
        } else {
            self.unsupported_root_keys += initial - object.len();
        }
        let Some(parents) = object.get_mut("extends") else {
            return;
        };
        let Value::Array(parents) = parents else {
            self.malformed_config = 1;
            return;
        };
        parents.retain(|parent| {
            let Some(name) = parent.as_str() else {
                self.malformed_config = 1;
                return false;
            };
            if *remaining == 0 {
                self.malformed_config = 1;
                return false;
            }
            *remaining -= 1;
            if accepts_parent(name, rule) {
                true
            } else {
                self.unresolved_extends += 1;
                false
            }
        });
    }
}

/// Inspect a single offline configuration. Count unknown field occurrences
/// and direct preset references. The malformed flag also covers invalid values
/// and merge conflicts remaining after unsupported options are accounted for.
pub fn inspect(source: &str) -> Report {
    let malformed = Report {
        malformed_config: 1,
        ..Report::default()
    };
    if source.len() > 1024 * 1024 {
        return malformed;
    }
    let Ok(Value::Object(mut root)) = document::parse(source) else {
        return malformed;
    };
    let mut report = Report::default();
    let mut remaining = 128;
    report.check_scope(&mut root, fields::<Config>(), false, &mut remaining);
    if let Some(Value::Array(rules)) = root.get_mut("packageRules") {
        if rules.len() > 4096 {
            return malformed;
        }
        let allowed = fields::<Rule>();
        for item in rules {
            if let Value::Object(rule) = item {
                report.check_scope(rule, allowed, true, &mut remaining);
            } else {
                report.malformed_config = 1;
            }
        }
    }
    if report.malformed_config == 0 {
        let filtered;
        let input = if report == Report::default() {
            source
        } else {
            filtered = Value::Object(root).to_string();
            &filtered
        };
        let valid = config::read(&[input], &BTreeMap::new()).is_ok();
        report.malformed_config = usize::from(!valid);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::{Report, inspect};

    #[test]
    fn known_fields_accept_the_same_json5_and_aliases_as_planning() {
        let config = r#"{
            $schema: 'opaque',
            extends: ['group:allNonMajor', 'group:definitelyTyped'],
            minimumReleaseAge: '7days',
            minimumReleaseAgeBehaviour: 'timestamp-required',
            packageRules: [
                { extends:['packages:react'], matchDepTypes:'devDependencies', enabled:false },
                { matchManagers:['npm'], schedule:'before 5am every weekday' },
            ],
        }"#;
        assert_eq!(inspect(config), Report::default());
    }

    #[test]
    fn omitted_options_and_repeated_keys_are_counted_by_scope_without_disclosure() {
        let result = inspect(
            r#"{
            extends:['group:all','config:best-practices','local:private-preset'],
            'private-root-key':'private-value',
            matchDepTypes:['devDependencies'],
            packageRules:[
                { extends:['group:all','packages:react'], privateSetting:1 },
                { privateSetting:2, timezone:'UTC' },
            ],
        }"#,
        );
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({
                "unsupported_root_keys": 2,
                "unsupported_rule_keys": 3,
                "unresolved_extends": 3,
                "malformed_config": 0
            })
        );
    }

    #[test]
    fn malformed_inputs_never_return_parser_messages() {
        for source in [
            "[]",
            "null",
            "{",
            "{private:1,private:2}",
            "{packageRules:[false]}",
            "{packageRules:{}}",
            "{extends:'invalid'}",
            "{extends:[false]}",
            "{timezone:'unavailable'}",
            "{schedule:'bad'}",
            "{packageRules:[{matchDepTypes:[]}]}",
            "{unknown:1,minimumReleaseAge:'bad'}",
            "{packageRules:[{matchUpdateTypes:['major'],rangeStrategy:'replace'}]}",
        ] {
            assert_eq!(inspect(source).malformed_config, 1, "{source}");
        }
        assert_eq!(inspect(&" ".repeat(1_048_577)).malformed_config, 1);
    }

    #[test]
    fn count_repeated_presets_and_keep_the_expansion_budget() {
        let source = |n| serde_json::json!({"extends": vec!["missing"; n]}).to_string();
        assert_eq!(inspect(&source(2)).unresolved_extends, 2);
        let excess = inspect(&source(129));
        assert_eq!(excess.malformed_config, 1);
        assert_eq!(excess.unresolved_extends, 128);
    }
}
