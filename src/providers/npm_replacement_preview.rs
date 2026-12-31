//! Byte-preserving root npm replacement preview, never an executable patch.
use super::{JSON_TOKEN, NPM_SECTIONS};
use crate::lockfile::{Strict, package_name};
use semver::Version;
use serde_json::Value;
use std::ops::Range;

const MAX_MANIFEST: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    Invalid,
    Collision,
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Approach {
    Replace,
    Alias,
}

fn ordinary_value(value: &str) -> bool {
    let stripped = value.strip_prefix(['^', '~']).unwrap_or(value);
    value.len() <= 128
        && Version::parse(stripped).is_ok_and(|v| {
            v.pre.is_empty()
                && v.build.is_empty()
                && v.to_string() == stripped
                && [v.major, v.minor, v.patch]
                    .into_iter()
                    .all(|n| n < (1u64 << 53))
        })
}

fn registry<'a>(name: &'a str, value: &'a str) -> Option<&'a str> {
    match value.strip_prefix("npm:") {
        Some(alias) => alias.rsplit_once('@').map(|(package, _)| package),
        None => Some(name),
    }
}

// Exact token spans, after complete strict validation. Reject escaped
// spellings rather than changing representation of an ambiguous source.
fn spans(
    content: &str,
    section: &str,
    name: &str,
    value: &str,
) -> Result<(Range<usize>, Range<usize>), Hold> {
    let mut tokens = JSON_TOKEN.find_iter(content).peekable();
    let mut depth = 0usize;
    let mut selected = false;
    let mut found = None;
    let key_token = format!("\"{name}\"");
    let value_token = format!("\"{value}\"");
    while let Some(token) = tokens.next() {
        match token.as_str() {
            "{" | "[" => depth += 1,
            "}" | "]" => depth = depth.checked_sub(1).ok_or(Hold::Invalid)?,
            _ if depth <= 2 && tokens.peek().is_some_and(|t| t.as_str() == ":") => {
                let key: String =
                    serde_json::from_str(token.as_str()).map_err(|_| Hold::Invalid)?;
                tokens.next();
                let next = tokens.peek().ok_or(Hold::Invalid)?;
                if depth == 1 {
                    selected = key == section;
                    if selected && next.as_str() != "{" {
                        return Err(Hold::Invalid);
                    }
                } else if selected && key == name {
                    if found.is_some()
                        || token.as_str() != key_token
                        || next.as_str() != value_token
                    {
                        return Err(Hold::Invalid);
                    }
                    found = Some((token.range(), next.range()));
                }
            }
            _ => {}
        }
    }
    found.ok_or(Hold::Invalid)
}

pub(crate) fn render(
    manifest: &str,
    section: &str,
    old_name: &str,
    old_value: &str,
    new_name: &str,
    new_value: &str,
    approach: Approach,
) -> Result<String, Hold> {
    if manifest.len() > MAX_MANIFEST
        || !NPM_SECTIONS.contains(&section)
        || !package_name(old_name)
        || !package_name(new_name)
        || !ordinary_value(old_value)
        || !ordinary_value(new_value)
    {
        return Err(Hold::Invalid);
    }
    let Strict(mut before) = serde_json::from_str(manifest).map_err(|_| Hold::Invalid)?;
    let root = before.as_object().ok_or(Hold::Invalid)?;
    // These structures can refer to the old name outside the selected
    // declaration. They require their own reviewed edit semantics.
    if [
        "workspaces",
        "overrides",
        "resolutions",
        "dependenciesMeta",
        "peerDependenciesMeta",
        "bundledDependencies",
        "bundleDependencies",
        "devEngines",
        "pnpm",
        "catalog",
        "catalogs",
    ]
    .iter()
    .any(|key| root.contains_key(*key))
    {
        return Err(Hold::Unsupported);
    }
    let mut selected = false;
    for &kind in NPM_SECTIONS {
        let Some(entries) = root.get(kind) else {
            continue;
        };
        let entries = entries.as_object().ok_or(Hold::Invalid)?;
        for (key, raw) in entries {
            let value = raw.as_str().ok_or(Hold::Invalid)?;
            if !package_name(key) {
                return Err(Hold::Invalid);
            }
            if kind == section && key == old_name {
                if selected || value != old_value {
                    return Err(Hold::Invalid);
                }
                selected = true;
                continue;
            }
            let package = registry(key, value).ok_or(Hold::Invalid)?;
            if key == old_name || key == new_name || package == old_name || package == new_name {
                return Err(Hold::Collision);
            }
        }
    }
    if !selected {
        return Err(Hold::Invalid);
    }
    let (key, value) = spans(manifest, section, old_name, old_value)?;
    if key.end > value.start {
        return Err(Hold::Invalid);
    }
    let (key_after, value_after) = match approach {
        Approach::Replace => (new_name, new_value.to_owned()),
        Approach::Alias => (old_name, format!("npm:{new_name}@{new_value}")),
    };
    if key_after == old_name && value_after == old_value {
        return Err(Hold::Invalid);
    }
    let quoted_key = serde_json::to_string(key_after).map_err(|_| Hold::Invalid)?;
    let quoted_value = serde_json::to_string(&value_after).map_err(|_| Hold::Invalid)?;
    let mut result = String::with_capacity(manifest.len());
    result.push_str(manifest.get(..key.start).ok_or(Hold::Invalid)?);
    result.push_str(&quoted_key);
    result.push_str(manifest.get(key.end..value.start).ok_or(Hold::Invalid)?);
    result.push_str(&quoted_value);
    result.push_str(manifest.get(value.end..).ok_or(Hold::Invalid)?);
    if result.len() > MAX_MANIFEST {
        return Err(Hold::Invalid);
    }
    let entries = before
        .get_mut(section)
        .and_then(Value::as_object_mut)
        .ok_or(Hold::Invalid)?;
    entries.remove(old_name).ok_or(Hold::Invalid)?;
    if entries
        .insert(key_after.into(), Value::String(value_after))
        .is_some()
    {
        return Err(Hold::Collision);
    }
    let Strict(after) = serde_json::from_str(&result).map_err(|_| Hold::Invalid)?;
    if after != before {
        return Err(Hold::Invalid);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_key_and_value_bytes_change_and_alias_approach_preserves_key() {
        let original = "{\r\n  \"scripts\": {\"lint\":\"faker\"},\r\n  \"dependencies\": { \"faker\" : \"^5.0.0\", \"other\": \"1.0.0\" }\r\n}\r\n";
        let replaced = render(
            original,
            "dependencies",
            "faker",
            "^5.0.0",
            "@faker-js/faker",
            "^5.5.3",
            Approach::Replace,
        )
        .unwrap();
        assert_eq!(
            replaced,
            original.replace("\"faker\" : \"^5.0.0\"", "\"@faker-js/faker\" : \"^5.5.3\"")
        );
        let alias = render(
            original,
            "dependencies",
            "faker",
            "^5.0.0",
            "@faker-js/faker",
            "^5.0.0",
            Approach::Alias,
        )
        .unwrap();
        assert_eq!(
            alias,
            original.replace(
                "\"faker\" : \"^5.0.0\"",
                "\"faker\" : \"npm:@faker-js/faker@^5.0.0\""
            )
        );
    }

    #[test]
    fn collisions_and_indirect_references_fail_closed() {
        for manifest in [
            r#"{"dependencies":{"faker":"^5.0.0","@faker-js/faker":"1.0.0"}}"#,
            r#"{"dependencies":{"faker":"^5.0.0"},"devDependencies":{"@faker-js/faker":"1.0.0"}}"#,
            r#"{"dependencies":{"faker":"^5.0.0","other":"npm:@faker-js/faker@1.0.0"}}"#,
            r#"{"dependencies":{"faker":"^5.0.0"},"optionalDependencies":{"faker":"^5.0.0"}}"#,
        ] {
            assert_eq!(
                render(
                    manifest,
                    "dependencies",
                    "faker",
                    "^5.0.0",
                    "@faker-js/faker",
                    "^5.5.3",
                    Approach::Replace
                ),
                Err(Hold::Collision)
            );
        }
        for manifest in [
            r#"{"dependencies":{"faker":"^5.0.0"},"resolutions":{"faker":"5.0.0"}}"#,
            r#"{"dependencies":{"faker":"^5.0.0"},"peerDependenciesMeta":{"faker":{"optional":true}}}"#,
        ] {
            assert_eq!(
                render(
                    manifest,
                    "dependencies",
                    "faker",
                    "^5.0.0",
                    "@faker-js/faker",
                    "^5.5.3",
                    Approach::Replace
                ),
                Err(Hold::Unsupported)
            );
        }
        for manifest in [
            r#"{"dependencies":{"fak\u0065r":"^5.0.0"}}"#,
            r#"{"dependencies":{"faker":"^5.0.0","faker":"^5.0.0"}}"#,
            r#"{"dependencies":{"faker":"npm:old@^5.0.0"}}"#,
        ] {
            assert!(
                render(
                    manifest,
                    "dependencies",
                    "faker",
                    "^5.0.0",
                    "@faker-js/faker",
                    "^5.5.3",
                    Approach::Replace
                )
                .is_err()
            );
        }
    }
}
