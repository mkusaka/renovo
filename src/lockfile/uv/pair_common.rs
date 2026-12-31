//! Shared pure bounded snapshot/byte-span checks for the two explicitly
//! distinct reviewed uv leaf pair formats. No authority or IO.
use super::{MAX_FILE, MAX_WHEELS, Receipt, sha};
use serde::Deserialize;
use toml_edit::{Table, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tool {
    version: String,
    archive_sha256: String,
    binary_sha256: String,
    python_version: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub(super) manifest: String,
    pub(super) lock: String,
    pub(super) manifest_sha256: String,
    pub(super) lock_sha256: String,
    #[serde(deserialize_with = "crate::lockfile::review::objects_up_to::<MAX_WHEELS, _, _>")]
    pub(super) trusted: Vec<Receipt>,
}

pub(super) fn tool(value: &Tool) -> bool {
    value.version == "0.13.15"
        && value.python_version == "3.12.16"
        && value.archive_sha256
            == "58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28"
        && value.binary_sha256 == "47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4"
}

pub(super) fn stem(package: &str, version: &str) -> String {
    format!("{}-{version}-", package.replace('-', "_"))
}

pub(super) type Edit<'a> = (&'a str, String);

/// Admit the exact observed double-quoted ASCII literal at its parser-bound
/// raw span, not merely a matching value elsewhere in the document.
pub(super) fn edit<'a>(
    source: &'a str,
    value: &Value,
    before: &str,
    after: &str,
) -> Option<Edit<'a>> {
    if value.as_str()? != before {
        return None;
    }
    let raw = source.get(value.span()?)?;
    if raw.strip_prefix('"')?.strip_suffix('"')? != before {
        return None;
    }
    Some((raw, format!("\"{after}\"")))
}

pub(super) fn rewrite(source: &str, candidate: &str, edits: Vec<Edit<'_>>) -> Option<()> {
    let edits = edits
        .iter()
        .map(|(old, new)| (*old, new.as_str()))
        .collect();
    (crate::lockfile::graph::rewrite_bounded(source, edits, MAX_FILE)? == candidate).then_some(())
}

pub(super) fn manifest_version(
    source: &str,
    candidate: &str,
    document: &Table,
    package: &str,
    before: &str,
    after: &str,
) -> Option<()> {
    let value = document
        .get("project")?
        .as_table()?
        .get("dependencies")?
        .as_array()?
        .get(0)?;
    let edit = edit(
        source,
        value,
        &format!("{package}=={before}"),
        &format!("{package}=={after}"),
    )?;
    rewrite(source, candidate, vec![edit])
}

pub(super) fn base_lock_edits<'a>(
    source: &'a str,
    root: &Table,
    leaf: &Table,
    before: &str,
    after: &str,
) -> Option<Vec<Edit<'a>>> {
    let specifier = root
        .get("metadata")?
        .as_table()?
        .get("requires-dist")?
        .as_array()?
        .get(0)?
        .as_inline_table()?
        .get("specifier")?;
    let version = leaf.get("version")?.as_value()?;
    Some(vec![
        edit(
            source,
            specifier,
            &format!("=={before}"),
            &format!("=={after}"),
        )?,
        edit(source, version, before, after)?,
    ])
}

pub(super) fn exact_snapshot(snapshot: &Snapshot) -> Option<()> {
    (snapshot.manifest_sha256 == sha(snapshot.manifest.as_bytes())
        && snapshot.lock_sha256 == sha(snapshot.lock.as_bytes()))
    .then_some(())
}
