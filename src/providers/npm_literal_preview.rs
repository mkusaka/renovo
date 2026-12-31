//! Exact source-branch literal manifest previews. This is not the generic
//! editor (which deliberately preserves version prefix), an artifact grant,
//! nor an entrypoint accepting arbitrary provider write requests.
mod splice;
use super::scan_json;
use crate::lockfile::{Strict, npm::range};
use semver::Version;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) struct Edit<'a> {
    pub(crate) section: &'a str,
    pub(crate) name: &'a str,
    pub(crate) old: &'a str,
    pub(crate) new: &'a str,
    pub(crate) pin: bool,
}
#[derive(Debug)]
pub(crate) struct Preview {
    pub(crate) contents: String,
    pub(crate) edit_count: usize,
}
fn literal(value: &str) -> Option<(&str, Version)> {
    let (prefix, label) = value.strip_prefix('^').map_or(("", value), |v| ("^", v));
    let parsed = Version::parse(label).ok()?;
    (parsed.to_string() == label
        && parsed.pre.is_empty()
        && parsed.build.is_empty()
        && [parsed.major, parsed.minor, parsed.patch]
            .into_iter()
            .all(|n| n < (1u64 << 53)))
    .then_some((prefix, parsed))
}
fn valid(e: &Edit<'_>) -> bool {
    if !matches!(e.section, "dependencies" | "devDependencies")
        || e.name.is_empty()
        || e.old == e.new
    {
        return false;
    }
    let (Some((old_prefix, _)), Some((new_prefix, new))) = (literal(e.old), literal(e.new)) else {
        return false;
    };
    if e.pin {
        e.section == "devDependencies"
            && old_prefix == "^"
            && new_prefix.is_empty()
            && range(e.old, Some(&new)) == Some(true)
    } else {
        old_prefix == new_prefix
    }
}
/// A single checked scan of the original manifest obtains exact value spans
/// for all internally reviewed member edits, then replaces full literals
/// (including caret removal for a source pin) without reformatting.
pub(crate) fn preview(content: &str, edits: &[Edit<'_>]) -> Result<Preview, String> {
    if edits.is_empty() {
        return Err("empty reviewed literal preview".into());
    }
    let Strict(mut expected) =
        serde_json::from_str::<Strict>(content).map_err(|_| "invalid reviewed manifest")?;
    let mut wanted: BTreeMap<&str, BTreeMap<&str, (&Edit<'_>, bool)>> = BTreeMap::new();
    for edit in edits {
        if !valid(edit)
            || expected[edit.section][edit.name].as_str() != Some(edit.old)
            || wanted
                .entry(edit.section)
                .or_default()
                .insert(edit.name, (edit, false))
                .is_some()
        {
            return Err("invalid duplicate or stale reviewed literal edit".into());
        }
        expected[edit.section][edit.name] = Value::String(edit.new.into());
    }
    let mut spans = Vec::new();
    scan_json(
        "package.json",
        content,
        ("npm", "npm"),
        &["dependencies", "devDependencies"],
        |hit, section, alias| {
            let local = alias.as_deref().unwrap_or(&hit.dep.name);
            let Some((edit, seen)) = wanted
                .get_mut(section)
                .and_then(|section| section.get_mut(local))
            else {
                return Ok(());
            };
            if *seen
                || alias.is_some()
                || hit.dep.name != edit.name
                || hit.dep.current != edit.old
                || content.get(hit.span.clone()) != Some(edit.old)
            {
                return Err("ambiguous or unsupported reviewed literal location".into());
            }
            spans.push((hit.span, edit.new));
            *seen = true;
            Ok(())
        },
    )?;
    if wanted
        .values()
        .any(|section| section.values().any(|(_, seen)| !*seen))
    {
        return Err("reviewed literal location missing".into());
    }
    spans.sort_by_key(|(span, _)| span.start);
    let contents = splice::reconstruct(content, &spans)
        .ok_or("overlapping or invalid reviewed literal spans")?;
    let Strict(actual) =
        serde_json::from_str::<Strict>(&contents).map_err(|_| "invalid preview manifest")?;
    if actual != expected {
        return Err("reviewed literal semantic changes disagree".into());
    }
    Ok(Preview {
        contents,
        edit_count: edits.len(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_scoped_pin_and_replace_preserve_unrelated_literals() -> Result<(), String> {
        let src = r#"{
  "dependencies": {"same": "1.0.0", "ordinary": "^2.0.0"},
  "devDependencies": {"same": "^1.0.0", "raw": "^3.0.0"},
  "peerDependencies": {"same": "*"},
  "scripts": {"x": "^1.0.0"}
}"#;
        let edits = [
            Edit {
                section: "devDependencies",
                name: "same",
                old: "^1.0.0",
                new: "1.1.0",
                pin: true,
            },
            Edit {
                section: "dependencies",
                name: "same",
                old: "1.0.0",
                new: "1.2.0",
                pin: false,
            },
            Edit {
                section: "devDependencies",
                name: "raw",
                old: "^3.0.0",
                new: "^3.1.0",
                pin: false,
            },
        ];
        let out = preview(src, &edits)?;
        assert_eq!(out.edit_count, 3);
        assert_eq!(
            out.contents,
            src.replacen("\"same\": \"1.0.0\"", "\"same\": \"1.2.0\"", 1)
                .replacen("\"same\": \"^1.0.0\"", "\"same\": \"1.1.0\"", 1)
                .replacen("\"raw\": \"^3.0.0\"", "\"raw\": \"^3.1.0\"", 1)
        );
        Ok(())
    }
    #[test]
    fn literal_preview_rejects_unsupported_or_stale_inputs() {
        let src = r#"{"devDependencies":{"a":"^1.0.0"},"peerDependencies":{"a":"*"},"scripts":{"x":"^1.0.0"}}"#;
        let make = |section, name, old, new, pin| Edit {
            section,
            name,
            old,
            new,
            pin,
        };
        for e in [
            make("devDependencies", "a", "^1.0.0", "2.0.0", true),
            make("devDependencies", "a", "^1.0.0", "1.1.0", false),
            make("devDependencies", "a", "^1.0.0", "^1.0.0", false),
            make("devDependencies", "a", "^1.0.1", "^1.1.0", false),
            make("peerDependencies", "a", "*", "1.1.0", false),
            make("devDependencies", "a", "^1.0.0", "^1.1.0-alpha.1", false),
            make("devDependencies", "x", "^1.0.0", "^1.1.0", false),
        ] {
            assert!(preview(src, &[e]).is_err());
        }
        let e = || make("devDependencies", "a", "^1.0.0", "1.1.0", true);
        assert!(preview(src, &[e(), e()]).is_err());
        let alias = r#"{"devDependencies":{"a":"npm:a@^1.0.0"}}"#;
        assert!(preview(alias, &[e()]).is_err());
        assert!(preview(src, &[]).is_err());
    }
}
