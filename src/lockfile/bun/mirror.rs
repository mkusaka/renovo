//! Exact standalone Bun 1.5 text-v2 mirror leaf reviews. Neither the
//! caller's source locator nor a verified archive receipt opens network
//! authority. The raw private URI is preserved and checked in every row.
use super::{document, parse, stable};
use crate::{Group, lockfile::review as wire, publish};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;
type Object = Map<String, Value>;
const MANIFEST: &str = "package.json";
const LOCK: &str = "bun.lock";
const CONFIG: &str = "bunfig.toml";
const BAD: &str = "invalid or unsupported reviewed Bun mirror pair";

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Paired,
    Maintenance,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: String,
    resolved: String,
    integrity: String,
    script_free_leaf: bool,
    tgz_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    package: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    old: Archive,
    #[serde(deserialize_with = "crate::unique_json::object")]
    new: Archive,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    #[serde(deserialize_with = "wire::group")]
    group: Group,
    registry: String,
    mode: Mode,
    #[serde(deserialize_with = "wire::files::<3, _>")]
    files: Files,
    #[serde(deserialize_with = "wire::objects")]
    trusted: Vec<Receipt>,
}

/// The exact unchanged mirror configuration is included in originals;
/// changes contains both candidate manifest and lock, whether or not the
/// manifest changed. The committed candidate roster checks all three.
pub(crate) struct Proposal {
    originals: Files,
    changes: Files,
}

impl Proposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn private_registry(value: &str) -> bool {
    let Some(port) = value
        .strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.strip_suffix('/'))
    else {
        return false;
    };
    port.parse::<u16>()
        .is_ok_and(|number| number >= 1024 && number.to_string() == port)
}

fn simple_name(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        })
}

fn bare(value: &str) -> Option<semver::Version> {
    let parsed = stable(value)?;
    (parsed.to_string() == value).then_some(parsed)
}

fn valid_pin(value: &str) -> bool {
    bare(value.strip_prefix('^').unwrap_or(value)).is_some()
}

fn matches_pin(pin: &str, version: &str) -> Option<bool> {
    if pin.starts_with('^') {
        Some(
            semver::VersionReq::parse(pin)
                .ok()?
                .matches(&bare(version)?),
        )
    } else {
        Some(pin == version)
    }
}

fn declaration(name: &str, pin: &str) -> String {
    format!("        \"{name}\": \"{pin}\",")
}

fn record(name: &str, archive: &Archive) -> String {
    format!(
        "    \"{name}\": [\"{name}@{}\", \"{}\", {{}}, \"{}\"],",
        archive.version, archive.resolved, archive.integrity,
    )
}

impl Archive {
    fn verify(&self, name: &str, registry: &str, remaining: &mut usize) -> Option<()> {
        *remaining = remaining.checked_sub(self.tgz_base64.len())?;
        bare(&self.version)?;
        if !self.script_free_leaf
            || self.resolved != format!("{registry}{name}/-/{name}-{}.tgz", self.version)
        {
            return None;
        }
        crate::lockfile::shared::verify_archive(&self.tgz_base64, &self.integrity).ok()
    }

    fn matches(&self, row: &Value, name: &str) -> bool {
        row == &json!([
            format!("{name}@{}", self.version),
            self.resolved,
            {},
            self.integrity
        ])
    }
}

fn dependencies(manifest: &Value) -> Option<&Object> {
    let map = manifest.as_object()?;
    if map.len() != 4
        || !simple_name(map.get("name")?.as_str()?)
        || bare(map.get("version")?.as_str()?).is_none()
        || map.get("packageManager")?.as_str()? != "bun@1.5.0"
    {
        return None;
    }
    let deps = map.get("dependencies")?.as_object()?;
    if deps.is_empty()
        || deps.len() > 256
        || deps.iter().any(|(name, pin)| {
            !simple_name(name) || pin.as_str().is_none_or(|text| !valid_pin(text))
        })
    {
        return None;
    }
    Some(deps)
}

fn lock_rows<'a>(manifest: &Value, lock: &'a Value) -> Option<&'a Object> {
    let map = lock.as_object()?;
    if map.len() != 4
        || map.get("lockfileVersion")?.as_u64()? != 2
        || map.get("configVersion")?.as_u64()? != 1
    {
        return None;
    }
    let workspaces = map.get("workspaces")?.as_object()?;
    let root = workspaces.get("")?.as_object()?;
    let deps = dependencies(manifest)?;
    let rows = map.get("packages")?.as_object()?;
    if workspaces.len() != 1
        || root.len() != 2
        || root.get("name")? != manifest.get("name")?
        || root.get("dependencies")?.as_object()? != deps
        || rows.len() != deps.len()
        || rows.keys().any(|name| !deps.contains_key(name))
    {
        return None;
    }
    Some(rows)
}

fn selected_valid(mode: Mode, old: &Archive, new: &Archive, pin: &str, target: &str) -> Option<()> {
    let before = bare(&old.version)?;
    let after = bare(&new.version)?;
    if target != new.version || after <= before || old.integrity == new.integrity {
        return None;
    }
    match mode {
        Mode::Paired if pin == old.version => Some(()),
        Mode::Maintenance
            if pin.strip_prefix('^') == Some(old.version.as_str())
                && semver::VersionReq::parse(pin).ok()?.matches(&after) =>
        {
            Some(())
        }
        _ => None,
    }
}

fn render(
    req: &Request,
    raw_manifest: &str,
    original: &Value,
    raw_lock: &str,
    lock: &Value,
) -> Option<(String, String)> {
    let deps = dependencies(original)?;
    let rows = lock_rows(original, lock)?;
    if req.trusted.len() != deps.len() || req.group.updates.is_empty() {
        return None;
    }
    let mut receipts: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|receipt| (receipt.package.as_str(), receipt))
        .collect();
    let mut selected: BTreeMap<_, _> = req
        .group
        .updates
        .iter()
        .map(|update| (update.dep.name.as_str(), update))
        .collect();
    if receipts.len() != req.trusted.len() || selected.len() != req.group.updates.len() {
        return None;
    }
    let mut next_manifest = original.clone();
    let mut next_lock = lock.clone();
    let mut edits = BTreeMap::<String, String>::new();
    let mut remaining = 12 * 1024 * 1024usize;
    let mut digest_identities = BTreeMap::<&str, (&str, &str)>::new();
    for (name, pin) in deps {
        let pin = pin.as_str()?;
        let receipt = receipts.remove(name.as_str())?;
        receipt.old.verify(name, &req.registry, &mut remaining)?;
        receipt.new.verify(name, &req.registry, &mut remaining)?;
        for archive in [&receipt.old, &receipt.new] {
            let identity = (name.as_str(), archive.version.as_str());
            if digest_identities
                .insert(archive.integrity.as_str(), identity)
                .is_some_and(|old| old != identity)
            {
                return None;
            }
        }
        if !receipt.old.matches(rows.get(name)?, name) {
            return None;
        }
        // A retained exact pin denotes the exact original version, not
        // Cargo-style default caret. A retained caret can only hold a
        // resolution already compatible with its declaration.
        if !matches_pin(pin, &receipt.old.version)? {
            return None;
        }
        let Some(update) = selected.remove(name.as_str()) else {
            if receipt.old != receipt.new {
                return None;
            }
            continue;
        };
        let dep = &update.dep;
        if dep.file != MANIFEST
            || dep.manager != "bun"
            || dep.datasource != "npm"
            || dep.current != pin
        {
            return None;
        }
        selected_valid(req.mode, &receipt.old, &receipt.new, pin, &update.next)?;
        if req.mode == Mode::Paired {
            next_manifest["dependencies"][name] = receipt.new.version.as_str().into();
            next_lock["workspaces"][""]["dependencies"][name] = receipt.new.version.as_str().into();
            edits.insert(
                declaration(name, pin),
                declaration(name, &receipt.new.version),
            );
        }
        next_lock["packages"][name] = json!([
            format!("{name}@{}", receipt.new.version),
            receipt.new.resolved,
            {},
            receipt.new.integrity,
        ]);
        edits.insert(record(name, &receipt.old), record(name, &receipt.new));
    }
    if !receipts.is_empty() || !selected.is_empty() || edits.is_empty() {
        return None;
    }
    let mut output = String::with_capacity(raw_lock.len());
    for line in raw_lock.lines() {
        if let Some(replacement) = edits.remove(line) {
            output.push_str(&replacement);
        } else {
            output.push_str(line);
        }
        output.push('\n');
    }
    if !edits.is_empty()
        || output.len() > 1024 * 1024
        || document(&output).as_ref() != Some(&next_lock)
        || lock_rows(&next_manifest, &next_lock).is_none()
    {
        return None;
    }
    let manifest = if req.mode == Mode::Paired {
        // Use the existing provider's exact native manifest transformation,
        // then compare the entire parsed expected value.
        let snapshot = Files::from([
            (MANIFEST.into(), raw_manifest.into()),
            (LOCK.into(), raw_lock.into()),
        ]);
        let mut patch = publish::reconstruct(&req.group, &snapshot).ok()?;
        if patch.len() != 1 {
            return None;
        }
        patch.remove(MANIFEST)?
    } else {
        raw_manifest.to_owned()
    };
    if manifest.len() > 256 * 1024 || parse(&manifest).ok().as_ref() != Some(&next_manifest) {
        return None;
    }
    Some((manifest, output))
}

fn checked(req: Request) -> Option<Proposal> {
    if req.files.len() != 3 || !private_registry(&req.registry) {
        return None;
    }
    let raw_manifest = req.files.get(MANIFEST)?;
    let raw_lock = req.files.get(LOCK)?;
    let config = req.files.get(CONFIG)?;
    if raw_manifest.len() > 256 * 1024
        || raw_lock.len() > 1024 * 1024
        || raw_lock.contains('\r')
        || !raw_lock.ends_with('\n')
        || config != &format!("[install]\nregistry = \"{}\"\n", req.registry)
    {
        return None;
    }
    let original = parse(raw_manifest).ok()?;
    let lock = document(raw_lock)?;
    let (manifest, lock) = render(&req, raw_manifest, &original, raw_lock, &lock)?;
    Some(Proposal {
        originals: req.files,
        changes: Files::from([(MANIFEST.into(), manifest), (LOCK.into(), lock)]),
    })
}

fn proposal(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        || !base.bytes().any(|byte| byte != b'0')
    {
        return Err(BAD);
    }
    let req: Request = crate::unique_json::from_object(input).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    checked(req).ok_or(BAD)
}

pub fn review(input: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    let proposal = proposal(input, name, base)?;
    Ok(proposal
        .changes
        .into_iter()
        .filter(|(path, contents)| proposal.originals.get(path) != Some(contents))
        .collect())
}

pub fn branch(input: &[u8], name: &str, base: &str) -> Result<crate::git::Published, &'static str> {
    let proposal = proposal(input, name, base)?;
    crate::git::create_bun_mirror_branch(base, &proposal)
        .map_err(|_| "Bun mirror publication failed")
}

pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = proposal(input, name, base)?;
    let files = crate::git::check_bun_mirror_stage(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(
        json!({"files":files,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false}),
    )
}

pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = proposal(input, name, base)?;
    crate::git::restore_bun_mirror(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_canonical_private_registry_and_expected_pin_modes_admit() {
        assert!(private_registry("http://127.0.0.1:18444/"));
        for bad in [
            "https://127.0.0.1:18444/",
            "http://localhost:18444/",
            "http://127.0.0.1:08080/",
            "http://127.0.0.1:443/",
            "http://127.0.0.1:18444/path/",
            "http://127.0.0.1:18444/?x",
            "http://127.0.0.1:65536/",
        ] {
            assert!(!private_registry(bad));
        }
        let archive = |version: &str, integrity: &str| Archive {
            version: version.into(),
            resolved: "".into(),
            integrity: integrity.into(),
            script_free_leaf: true,
            tgz_base64: "".into(),
        };
        let old = archive("0.2.3", "old");
        let patch = archive("0.2.4", "new");
        let minor = archive("0.3.0", "new");
        assert!(selected_valid(Mode::Paired, &old, &minor, "0.2.3", "0.3.0").is_some());
        assert!(selected_valid(Mode::Paired, &old, &minor, "^0.2.3", "0.3.0").is_none());
        assert!(selected_valid(Mode::Maintenance, &old, &patch, "^0.2.3", "0.2.4").is_some());
        assert!(selected_valid(Mode::Maintenance, &old, &minor, "^0.2.3", "0.3.0").is_none());
        assert!(selected_valid(Mode::Maintenance, &old, &patch, "0.2.3", "0.2.4").is_none());
        assert_eq!(matches_pin("0.2.3", "0.2.4"), Some(false));
        assert_eq!(matches_pin("^0.2.3", "0.2.4"), Some(true));
    }
}
