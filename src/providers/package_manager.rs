//! Exact npm package manager declarations. No registry or Corepack execution.
use super::{Hit, hit};
use semver::Version;
use serde::Deserialize;

pub(crate) const MODERN_YARN: &str = "@yarnpkg/cli-dist";

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Tool<'a> {
    name: &'a str,
    version: &'a str,
    on_fail: Option<&'a str>,
}

pub(crate) fn registry_name(name: &str) -> bool {
    matches!(name, "npm" | "pnpm" | "bun" | "yarn" | MODERN_YARN)
}

pub(crate) fn section(name: &str) -> bool {
    matches!(name, "packageManager" | "devEngines.packageManager")
}

pub(crate) fn candidate(package: &str, raw: &str) -> Option<Version> {
    let version = Version::parse(raw).ok()?;
    if !version.build.is_empty()
        || !version.pre.is_empty()
        || (package == "yarn" && version.major > 1)
        || (package == MODERN_YARN && version.major < 2)
    {
        return None;
    }
    Some(version)
}

pub(super) fn declaration(
    file: &str,
    content: &str,
    value: regex::Match<'_>,
    nested: bool,
) -> Option<(Hit, Option<String>)> {
    let (name, version) = if nested {
        // Serde also permits positional sequences for derived structs.
        if value.as_str() != "{" {
            return None;
        }
        // Read exactly this object. Borrowed strings exclude escaped versions
        // and let us bind the range even if another field repeats its bytes.
        let tool = serde_json::Deserializer::from_str(&content[value.start()..])
            .into_iter::<Tool<'_>>()
            .next()?
            .ok()?;
        if !matches!(tool.on_fail, None | Some("ignore" | "warn" | "error")) {
            return None;
        }
        (tool.name, tool.version)
    } else {
        content[value.range()]
            .strip_prefix('"')?
            .strip_suffix('"')?
            .split_once('@')?
    };
    if !matches!(name, "npm" | "pnpm" | "yarn" | "bun") {
        return None;
    }
    let current = Version::parse(version).ok()?;
    if !current.build.is_empty() || nested && !current.pre.is_empty() {
        return None;
    }
    let registry = if name == "yarn" && current.major > 1 {
        MODERN_YARN
    } else {
        name
    };
    let start = (version.as_ptr() as usize).checked_sub(content.as_ptr() as usize)?;
    let span = start..start.checked_add(version.len())?;
    if content.get(span.clone())? != version {
        return None;
    }
    Some((
        hit(file, content, ("npm", "npm"), registry, span),
        (registry != name).then(|| name.to_owned()),
    ))
}
