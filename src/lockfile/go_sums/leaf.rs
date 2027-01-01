//! Reviewed direct-leaf Go checksum proposal matching the ordinary history-
//! retaining go get shape. This is not a module resolver or publication API.
use super::{inspect, module, pin, requirements};
use crate::{
    Group,
    lockfile::review::{files, group, objects},
    planner::numeric_pin,
    providers, unique_json,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use semver::{BuildMetadata, Version};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid or unsupported Go leaf checksum transaction";
const MAX_DIRECT: usize = 128;
const MAX_ROWS: usize = 4096;
const MAX_FILES: usize = 256;
const MANIFEST_LIMIT: usize = 256 * 1024;
const LOCK_LIMIT: usize = 1024 * 1024;
const FILE_LIMIT: usize = 1024 * 1024;
type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    module: String,
    version: String,
    zip_sum: String,
    mod_sum: String,
    // The trusted supervisor establishes the complete import/metadata
    // scope. A digest authenticates inventoried bytes, not their behavior.
    leaf: bool,
    #[serde(deserialize_with = "unique_json::unique_map")]
    files_base64: Files,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "group")]
    group: Group,
    #[serde(deserialize_with = "files::<2, _>")]
    files: Files,
    #[serde(deserialize_with = "objects")]
    trusted: Vec<Receipt>,
}

#[derive(PartialEq, Eq)]
pub(super) struct Project {
    pub(super) module: String,
    pub(super) language: Version,
    language_text: String,
    pub(super) pins: BTreeMap<String, String>,
}

pub(super) fn stable(path: &str, raw: &str) -> Result<Version, &'static str> {
    pin(path, raw).ok_or(BAD)?;
    let version = Version::parse(raw.strip_prefix('v').ok_or(BAD)?).map_err(|_| BAD)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || [version.major, version.minor, version.patch]
            .into_iter()
            .any(|component| component > i32::MAX as u64)
    {
        return Err(BAD);
    }
    Ok(version)
}

pub(super) fn language(raw: &str) -> Result<(Version, usize), &'static str> {
    let (version, parts) = numeric_pin(raw).ok_or(BAD)?;
    if version.major != 1 || parts < 2 {
        return Err(BAD);
    }
    Ok((version, parts))
}

impl Project {
    pub(super) fn parse(source: &str) -> Result<Self, &'static str> {
        if source.len() > MANIFEST_LIMIT {
            return Err(BAD);
        }
        let mut lines = source.lines();
        let root = lines
            .next()
            .and_then(|line| line.strip_prefix("module "))
            .ok_or(BAD)?;
        if !module(root) || lines.next() != Some("") {
            return Err(BAD);
        }
        let language_text = lines
            .next()
            .and_then(|line| line.strip_prefix("go "))
            .ok_or(BAD)?;
        let (language, parts) = language(language_text)?;
        if parts != 3 || language.minor < 21 {
            return Err(BAD);
        }
        let pins = requirements(source).ok_or(BAD)?;
        if !(1..=MAX_DIRECT).contains(&pins.len()) {
            return Err(BAD);
        }
        let pins = pins
            .into_iter()
            .map(|(name, raw)| {
                stable(name, raw)?;
                Ok((name.to_owned(), raw.to_owned()))
            })
            .collect::<Result<_, &'static str>>()?;
        let project = Self {
            module: root.to_owned(),
            language,
            language_text: language_text.to_owned(),
            pins,
        };
        // The complete canonical standalone project has no tool/replace/
        // exclude/indirect directives or implicit workspace operations.
        if project.render() != source {
            return Err(BAD);
        }
        Ok(project)
    }

    pub(super) fn render(&self) -> String {
        let mut source = format!("module {}\n\ngo {}\n\n", self.module, self.language_text);
        if self.pins.len() == 1 {
            if let Some((name, version)) = self.pins.first_key_value() {
                source.push_str(&format!("require {name} {version}\n"));
            }
        } else {
            source.push_str("require (\n");
            for (name, version) in &self.pins {
                source.push_str(&format!("\t{name} {version}\n"));
            }
            source.push_str(")\n");
        }
        source
    }
}

pub(super) fn project_file(path: &str) -> bool {
    path.rsplit('/').next() == Some("go.mod") && path.len() <= 512 && crate::git::valid_path(path)
}

pub(super) fn sum_file(path: &str) -> Result<String, &'static str> {
    Ok(format!("{}go.sum", path.strip_suffix("go.mod").ok_or(BAD)?))
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    module: String,
    precedence: Version,
    mod_file: bool,
}

struct Row {
    version: String,
    digest: String,
}

#[derive(Default)]
pub(super) struct Sums {
    rows: BTreeMap<Key, Row>,
    // Go's semver comparison ignores build metadata. A canonical order
    // cannot be independently established for ambiguous raw versions at
    // the same precedence. Refuse them rather than reordering history.
    versions: BTreeMap<(String, Version), String>,
}

fn sum_key(path: &str, raw: &str, mod_file: bool) -> Result<Key, &'static str> {
    pin(path, raw).ok_or(BAD)?;
    let mut version = Version::parse(raw.strip_prefix('v').ok_or(BAD)?).map_err(|_| BAD)?;
    version.build = BuildMetadata::EMPTY;
    Ok(Key {
        module: path.to_owned(),
        precedence: version,
        mod_file,
    })
}

fn valid_sum(digest: &str) -> bool {
    let Some(raw) = digest.strip_prefix("h1:") else {
        return false;
    };
    let mut bytes = [0u8; 32];
    raw.len() == 44
        && STANDARD.decode_slice(raw, &mut bytes).ok() == Some(32)
        && STANDARD.encode(bytes) == raw
}

impl Sums {
    pub(super) fn parse(project: &str, source: &str) -> Result<Self, &'static str> {
        if source.len() > LOCK_LIMIT || !inspect(project, source).map_err(|_| BAD)?.complete {
            return Err(BAD);
        }
        let mut sums = Self::default();
        for line in source.lines() {
            let mut fields = line.split(' ');
            let module = fields.next().ok_or(BAD)?;
            let raw = fields.next().ok_or(BAD)?;
            let digest = fields.next().ok_or(BAD)?;
            if fields.next().is_some() || sums.rows.len() >= MAX_ROWS {
                return Err(BAD);
            }
            let (version, mod_file) = raw
                .strip_suffix("/go.mod")
                .map_or((raw, false), |v| (v, true));
            if !sums.insert(module, version, mod_file, digest)? {
                return Err(BAD);
            }
        }
        if sums.render()? != source {
            return Err(BAD);
        }
        Ok(sums)
    }

    pub(super) fn get(
        &self,
        path: &str,
        version: &str,
        mod_file: bool,
    ) -> Result<Option<&str>, &'static str> {
        let row = self.rows.get(&sum_key(path, version, mod_file)?);
        match row {
            Some(row) if row.version != version => Err(BAD),
            Some(row) => Ok(Some(&row.digest)),
            None => Ok(None),
        }
    }

    // Existing exact checksum rows may be reused, but never replaced.
    pub(super) fn insert(
        &mut self,
        path: &str,
        version: &str,
        mod_file: bool,
        digest: &str,
    ) -> Result<bool, &'static str> {
        if !valid_sum(digest) {
            return Err(BAD);
        }
        let key = sum_key(path, version, mod_file)?;
        let identity = (key.module.clone(), key.precedence.clone());
        if self
            .versions
            .get(&identity)
            .is_some_and(|value| value != version)
        {
            return Err(BAD);
        }
        if let Some(row) = self.rows.get(&key) {
            if row.version != version || row.digest != digest {
                return Err(BAD);
            }
            return Ok(false);
        }
        if self.rows.len() >= MAX_ROWS {
            return Err(BAD);
        }
        self.versions.insert(identity, version.to_owned());
        self.rows.insert(
            key,
            Row {
                version: version.to_owned(),
                digest: digest.to_owned(),
            },
        );
        Ok(true)
    }

    pub(super) fn render(&self) -> Result<String, &'static str> {
        let mut result = String::new();
        for (key, row) in &self.rows {
            let kind = if key.mod_file { "/go.mod" } else { "" };
            result.push_str(&format!(
                "{} {}{kind} {}\n",
                key.module, row.version, row.digest
            ));
            if result.len() > LOCK_LIMIT {
                return Err(BAD);
            }
        }
        Ok(result)
    }
}

fn archive_path(path: &str) -> bool {
    path.len() <= 512
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with('.')
                && !part.eq_ignore_ascii_case("vendor")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        && (path == "go.mod"
            || !path
                .rsplit('/')
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("go.mod")))
}

fn leaf_mod(source: &[u8], package: &str, maximum: &Version) -> Result<(), &'static str> {
    let source = std::str::from_utf8(source).map_err(|_| BAD)?;
    let prefix = format!("module {package}\n\ngo ");
    let raw = source
        .strip_prefix(&prefix)
        .and_then(|value| value.strip_suffix('\n'))
        .ok_or(BAD)?;
    let (version, _) = language(raw)?;
    if &version > maximum {
        return Err(BAD);
    }
    Ok(())
}

fn hash_line(hasher: &mut Sha256, digest: &impl std::fmt::LowerHex, path: &str) {
    hasher.update(format!("{digest:x}  {path}\n").as_bytes());
}

fn finish(hasher: Sha256) -> String {
    format!("h1:{}", STANDARD.encode(hasher.finalize()))
}

// Go x/mod/sumdb/dirhash.Hash1: sorted file names and SHA-256 content
// digests. The module zip's canonical names include module@version/;
// the standalone module-file hash uses just the literal go.mod name.
pub(super) struct Inventory<'a> {
    pub(super) module: &'a str,
    pub(super) version: &'a str,
    pub(super) zip_sum: &'a str,
    pub(super) mod_sum: &'a str,
    pub(super) files: &'a Files,
}
pub(super) fn review_inventory(
    data: Inventory<'_>,
    remaining: &mut usize,
) -> Result<Vec<u8>, &'static str> {
    stable(data.module, data.version)?;
    if !(2..=MAX_FILES).contains(&data.files.len())
        || !data.files.contains_key("go.mod")
        || !data.files.keys().any(|path| path.ends_with(".go"))
        || !valid_sum(data.zip_sum)
        || !valid_sum(data.mod_sum)
    {
        return Err(BAD);
    }
    let mut normalized = BTreeSet::new();
    for path in data.files.keys() {
        if !archive_path(path) || !normalized.insert(path.to_ascii_lowercase()) {
            return Err(BAD);
        }
    }
    // Refuse a file that is also an ancestor directory of another file.
    if normalized.iter().any(|path| {
        path.match_indices('/')
            .any(|(index, _)| normalized.contains(&path[..index]))
    }) {
        return Err(BAD);
    }
    let prefix = format!("{}@{}/", data.module, data.version);
    let mut zip = Sha256::new();
    let mut go_mod = Sha256::new();
    let mut module_source = None;
    for (path, encoded) in data.files {
        *remaining = remaining.checked_sub(encoded.len()).ok_or(BAD)?;
        if encoded.len() > FILE_LIMIT.div_ceil(3) * 4 {
            return Err(BAD);
        }
        let body = STANDARD.decode(encoded).map_err(|_| BAD)?;
        if body.len() > FILE_LIMIT || STANDARD.encode(&body) != *encoded {
            return Err(BAD);
        }
        let digest = Sha256::digest(&body);
        hash_line(&mut zip, &digest, &format!("{prefix}{path}"));
        if path == "go.mod" {
            if body.len() > 64 * 1024 {
                return Err(BAD);
            }
            module_source = Some(body);
            hash_line(&mut go_mod, &digest, "go.mod");
        }
    }
    if finish(zip) != data.zip_sum || finish(go_mod) != data.mod_sum {
        return Err(BAD);
    }
    module_source.ok_or(BAD)
}
fn review(receipt: &Receipt, maximum: &Version, remaining: &mut usize) -> Result<(), &'static str> {
    if !receipt.leaf {
        return Err(BAD);
    }
    let module_source = review_inventory(
        Inventory {
            module: &receipt.module,
            version: &receipt.version,
            zip_sum: &receipt.zip_sum,
            mod_sum: &receipt.mod_sum,
            files: &receipt.files_base64,
        },
        remaining,
    )?;
    leaf_mod(&module_source, &receipt.module, maximum)
}

/// Only the independently checked original and replacement pair can
/// enter the explicit local Git publisher. Raw file maps are not authority.
pub(crate) struct GoLeafProposal {
    manifest: String,
    lock: String,
    originals: Files,
    changes: Files,
}

impl GoLeafProposal {
    pub(crate) fn manifest(&self) -> &str {
        &self.manifest
    }
    pub(crate) fn lock(&self) -> &str {
        &self.lock
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked(input: &[u8], name: &str, base: &str) -> Result<GoLeafProposal, &'static str> {
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || base.bytes().all(|b| b == b'0')
    {
        return Err(BAD);
    }
    let request: Input = unique_json::from_object(input).map_err(|_| BAD)?;
    if request.revision != base
        || request.group.name != name
        || request.files.len() != 2
        || request.group.updates.is_empty()
        || request.group.updates.len() > MAX_DIRECT
    {
        return Err(BAD);
    }
    let (file, manifest) = request
        .files
        .iter()
        .find(|(path, _)| project_file(path))
        .ok_or(BAD)?;
    let lock_file = sum_file(file)?;
    let lock = request.files.get(&lock_file).ok_or(BAD)?;
    let mut project = Project::parse(manifest)?;
    let mut sums = Sums::parse(manifest, lock)?;
    if request.trusted.len() != project.pins.len() + request.group.updates.len() {
        return Err(BAD);
    }
    let mut receipts = BTreeMap::new();
    let mut remaining = 12 * 1024 * 1024usize;
    for receipt in &request.trusted {
        if receipts
            .insert((receipt.module.clone(), receipt.version.clone()), receipt)
            .is_some()
        {
            return Err(BAD);
        }
        review(receipt, &project.language, &mut remaining)?;
    }
    for (module, current) in &project.pins {
        let receipt = receipts
            .remove(&(module.clone(), current.clone()))
            .ok_or(BAD)?;
        if sums.get(module, current, false)? != Some(receipt.zip_sum.as_str())
            || sums.get(module, current, true)? != Some(receipt.mod_sum.as_str())
        {
            return Err(BAD);
        }
    }
    let mut seen = BTreeSet::new();
    let mut edited = manifest.clone();
    for update in &request.group.updates {
        let dep = &update.dep;
        if dep.manager != "gomod"
            || dep.datasource != "go"
            || dep.file != *file
            || !seen.insert(dep.name.as_str())
        {
            return Err(BAD);
        }
        let current = project.pins.get_mut(&dep.name).ok_or(BAD)?;
        let old = stable(&dep.name, current)?;
        let new = stable(&dep.name, &update.next)?;
        if current.as_str() != dep.current.as_str()
            || new <= old
            || (new.major != old.major && !(new.major == 1 && old.major == 0))
        {
            return Err(BAD);
        }
        let receipt = receipts
            .remove(&(dep.name.clone(), update.next.clone()))
            .ok_or(BAD)?;
        if sums.get(&dep.name, current, false)? == Some(receipt.zip_sum.as_str()) {
            return Err(BAD);
        }
        edited = providers::edit(&edited, update).map_err(|_| BAD)?;
        current.clone_from(&update.next);
        sums.insert(&dep.name, current, false, &receipt.zip_sum)?;
        sums.insert(&dep.name, current, true, &receipt.mod_sum)?;
    }
    let sum = sums.render()?;
    if !receipts.is_empty()
        || Project::parse(&edited)? != project
        || !inspect(&edited, &sum).map_err(|_| BAD)?.complete
    {
        return Err(BAD);
    }
    let manifest = file.clone();
    let changes = Files::from([(manifest.clone(), edited), (lock_file.clone(), sum)]);
    Ok(GoLeafProposal {
        manifest,
        lock: lock_file,
        originals: request.files,
        changes,
    })
}

/// Independent snapshot proposal only. The supervisor must establish
/// complete source imports, module archive inventory and absence of
/// workspace/vendor/alternate modfile influences at the fixed revision.
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}

/// The same sealed receipt is necessary but not sufficient for a local
/// branch. The committed layout is checked, and no generic staging or
/// recovery authority is granted.
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Go leaf branch publication failed";
    let proposal = checked(input, name, base)?;
    let published = crate::git::create_go_leaf_branch(base, &proposal).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

/// Read-only inspection of a live local candidate against the complete
/// leaf receipt. Even a valid result grants no generic staging authority.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Go reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    let files =
        crate::git::check_go_leaf_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
        "reviewed_only":true,"remote_stage":false}),
    )
}

/// Recheck the original sealed receipt and exact recovered candidate before
/// restoring only its local content-addressed branch. The generic recovery
/// policy and remote stage authority remain unchanged.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Go leaf restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_go_leaf(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}
