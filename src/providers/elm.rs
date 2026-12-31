//! Reviewed Elm manifest structure: application direct/indirect test and ordinary
//! dependency sections, package ranges, and the actual compiler lookup identity.
//! Extraction and text preview do not prove the published application graph.
use super::{Hit, JSON_TOKEN, declaration_index::Occurrence, hit};
use crate::{Group, unique_json::Unique};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub mod graph;

pub(crate) const HOLD: &str = "Elm application requires reviewed published dependency graph";

pub(crate) fn manifest(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|name| {
        name.trim_end_matches([' ', '.'])
            .eq_ignore_ascii_case("elm.json")
    })
}

struct Shape {
    application: bool,
    packages: usize,
}

fn package_name(name: &str) -> bool {
    name.split_once('/').is_some_and(|(owner, package)| {
        [owner, package].iter().all(|part| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    })
}

fn valid_entries(entries: &Map<String, Value>) -> bool {
    entries
        .iter()
        .all(|(key, value)| package_name(key) && value.is_string())
}

fn shape(root: &Value) -> Option<Shape> {
    let root = root.as_object()?;
    let application = match root.get("type")?.as_str()? {
        "application" => true,
        "package" => false,
        _ => return None,
    };
    root.get("elm-version")?.as_str()?;
    if application {
        if root.get("source-directories").is_some_and(|value| {
            !value
                .as_array()
                .is_some_and(|rows| rows.iter().all(Value::is_string))
        }) {
            return None;
        }
    } else if ["name", "version"]
        .iter()
        .any(|key| root.get(*key).is_some_and(|v| !v.is_string()))
    {
        return None;
    }
    let mut packages = 0_usize;
    for section in ["dependencies", "test-dependencies"] {
        let Some(value) = root.get(section) else {
            continue;
        };
        let entries = value.as_object()?;
        if application {
            for kind in ["direct", "indirect"] {
                let Some(value) = entries.get(kind) else {
                    continue;
                };
                let rows = value.as_object()?;
                if !valid_entries(rows) {
                    return None;
                }
                packages = packages.checked_add(rows.len())?;
            }
        } else {
            if !valid_entries(entries) {
                return None;
            }
            packages = packages.checked_add(entries.len())?;
        }
    }
    Some(Shape {
        application,
        packages,
    })
}

pub(crate) fn requires_review(source: &str) -> bool {
    serde_json::from_str::<Unique<true>>(source)
        .ok()
        .and_then(|Unique(root)| shape(&root))
        .is_none_or(|profile| profile.application && profile.packages != 0)
}

pub(crate) fn check(group: &Group, files: &BTreeMap<String, String>) -> Result<(), String> {
    let mut checked = BTreeSet::new();
    for update in &group.updates {
        let path = &update.dep.file;
        if manifest(path)
            && checked.insert(path)
            && files.get(path).is_none_or(|body| requires_review(body))
        {
            return Err(HOLD.into());
        }
    }
    Ok(())
}

pub(crate) fn check_candidate(files: &BTreeMap<String, String>) -> Result<(), String> {
    if files
        .iter()
        .any(|(path, body)| manifest(path) && requires_review(body))
    {
        return Err(HOLD.into());
    }
    Ok(())
}

struct Row {
    item: Hit,
    kind: &'static str,
}

fn rows(file: &str, source: &str) -> Result<Vec<Row>, String> {
    let Unique(value) = serde_json::from_str::<Unique<true>>(source)
        .map_err(|_| "invalid or duplicate Elm manifest JSON")?;
    let Some(profile) = shape(&value) else {
        return Ok(Vec::new());
    };
    let mut stack = Vec::<String>::new();
    let mut tokens = JSON_TOKEN.find_iter(source).peekable();
    let mut key = String::new();
    let mut found = Vec::new();
    while let Some(token) = tokens.next() {
        match token.as_str() {
            "{" | "[" => stack.push(std::mem::take(&mut key)),
            "}" | "]" => {
                stack.pop();
            }
            _ if tokens.peek().is_some_and(|next| next.as_str() == ":") => {
                tokens.next();
                key = serde_json::from_str(token.as_str()).map_err(|_| "invalid Elm key")?;
                let role = match stack.as_slice() {
                    [_] if key == "elm-version" => {
                        Some(("github-tags", "elm/compiler", "elm-version"))
                    }
                    [_, section, kind] if profile.application => {
                        match (section.as_str(), kind.as_str()) {
                            ("dependencies", "direct") => {
                                Some(("elm-package", key.as_str(), "dependencies:direct"))
                            }
                            ("dependencies", "indirect") => {
                                Some(("elm-package", key.as_str(), "dependencies:indirect"))
                            }
                            ("test-dependencies", "direct") => {
                                Some(("elm-package", key.as_str(), "test-dependencies:direct"))
                            }
                            ("test-dependencies", "indirect") => {
                                Some(("elm-package", key.as_str(), "test-dependencies:indirect"))
                            }
                            _ => None,
                        }
                    }
                    [_, section] if !profile.application => match section.as_str() {
                        "dependencies" => Some(("elm-package", key.as_str(), "dependencies")),
                        "test-dependencies" => {
                            Some(("elm-package", key.as_str(), "test-dependencies"))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let Some((datasource, name, kind)) = role else {
                    continue;
                };
                let raw = tokens
                    .peek()
                    .filter(|token| token.as_str().starts_with('"'))
                    .ok_or("Elm version is not a string")?;
                let span = raw.start() + 1..raw.end() - 1;
                // Exact spans cannot safely represent a decoded escaped key/value
                // for a later edit. Hold rather than invent different bytes.
                if token.as_str().get(1..token.as_str().len() - 1) != Some(key.as_str())
                    || source[span.clone()].contains('\\')
                {
                    return Err("escaped Elm declaration requires reviewed projection".into());
                }
                found.push(Row {
                    item: hit(file, source, ("elm", datasource), name, span),
                    kind,
                });
            }
            _ => key.clear(),
        }
    }
    if found.len() != profile.packages + 1 {
        return Err("incomplete Elm declaration spans".into());
    }
    Ok(found)
}

pub(super) fn extract(file: &str, source: &str) -> Result<Vec<Hit>, String> {
    Ok(rows(file, source)?
        .into_iter()
        .map(|row| row.item)
        .collect())
}

pub(super) fn declarations<'a>(file: &str, source: &'a str) -> Result<Vec<Occurrence<'a>>, String> {
    let mut result: Vec<_> = rows(file, source)?
        .into_iter()
        .map(|row| Occurrence {
            source: if row.kind == "elm-version" {
                "github-tags"
            } else {
                "elm-package"
            },
            name: row.item.dep.name,
            current: &source[row.item.span],
            kind: Some(row.kind),
            alias: (row.kind == "elm-version").then(|| "elm".into()),
            promoted: false,
        })
        .collect();
    result.sort_by(|a, b| a.key().cmp(&b.key()));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_application_and_package_types_and_compiler_lookup_identity() {
        let app = r#"{"type":"application","elm-version":"0.19.1","dependencies":{"direct":{"elm/core":"1.0.5"},"indirect":{"elm/bytes":"1.0.8"}},"test-dependencies":{"direct":{"elm-explorations/test":"2.0.1"},"indirect":{"elm/random":"1.0.0"}}}"#;
        let observed = declarations("elm.json", app).unwrap();
        assert_eq!(observed.len(), 5);
        assert_eq!(
            observed
                .iter()
                .map(|row| row.kind.unwrap())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "elm-version",
                "dependencies:direct",
                "dependencies:indirect",
                "test-dependencies:direct",
                "test-dependencies:indirect"
            ])
        );
        let compiler = observed
            .iter()
            .find(|r| r.kind == Some("elm-version"))
            .unwrap();
        assert_eq!(
            (
                compiler.source,
                compiler.name.as_str(),
                compiler.current,
                compiler.alias.as_deref()
            ),
            ("github-tags", "elm/compiler", "0.19.1", Some("elm"))
        );
        assert!(requires_review(app));
        let package = r#"{"type":"package","elm-version":"0.19.0 <= v < 0.20.0","dependencies":{"elm/core":"1.0.0 <= v < 2.0.0"},"test-dependencies":{"elm-explorations/test":"2.0.0 <= v < 3.0.0"}}"#;
        let observed = declarations("elm.json", package).unwrap();
        assert_eq!(observed.len(), 3);
        assert!(observed.iter().all(|r| r.current.contains(" <= v < ")));
        assert!(!requires_review(package));
    }

    #[test]
    fn incomplete_ambiguous_or_malformed_documents_do_not_satisfy_graph_boundary() {
        for source in [
            r#"{"type":"application","dependencies":{}}"#,
            r#"{"type":"application","elm-version":"0.19.1","dependencies":{"direct":[]}}"#,
            r#"{"type":"package","elm-version":"0.19.1","name":7}"#,
        ] {
            assert!(extract("elm.json", source).unwrap().is_empty());
            assert!(requires_review(source));
        }
        let duplicate = r#"{"type":"application","elm-version":"0.19.0","elm-version":"0.19.1"}"#;
        assert!(extract("elm.json", duplicate).is_err());
        assert!(requires_review(duplicate));
        let escaped = r#"{"type":"package","elm-version":"0.19.\u0031"}"#;
        assert!(extract("elm.json", escaped).is_err());
        let empty = r#"{"type":"application","elm-version":"0.19.1","dependencies":{"direct":{},"indirect":{}}}"#;
        assert!(!requires_review(empty));
        assert_eq!(extract("elm.json", empty).unwrap().len(), 1);
    }
}
