//! Explicit reviewed Terraform filesystem-mirror provider lock proposal.
//! No registry, provider executable, installation, or remote publication is invoked.
use super::{
    graph::archive_sha256,
    review::{files, group, objects},
};
use crate::{Group, providers, unique_json};
use base64::{Engine, engine::general_purpose::STANDARD};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BAD: &str = "invalid or unsupported Terraform mirror lock transaction";
const REGISTRY: &str = "registry.terraform.io/";
const HEADER: &str = "# This file is maintained automatically by \"terraform init\".\n# Manual edits may be lost in future updates.\n\n";
const MAX_PROVIDERS: usize = 64;
const MAX_PLATFORMS: usize = 8;
const MAX_INVENTORY: usize = 32;
const MANIFEST_LIMIT: usize = 256 * 1024;
const LOCK_LIMIT: usize = 1024 * 1024;
const FILE_LIMIT: usize = 1024 * 1024;
type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    package: String,
    version: String,
    platform: String,
    content_hash: String,
    zip_sha256: String,
    zip_base64: String,
    // Complete reviewed regular-file inventory of the same ZIP. The
    // supervisor authenticates archive provenance and this correspondence.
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
    platforms: Vec<String>,
    #[serde(deserialize_with = "objects")]
    trusted: Vec<Receipt>,
}

#[derive(PartialEq, Eq)]
struct Provider {
    alias: String,
    source: String,
    version: String,
}

#[derive(PartialEq, Eq)]
struct Project {
    cli: Option<String>,
    providers: BTreeMap<String, Provider>,
}

fn component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn package(value: &str) -> bool {
    value.split_once('/').is_some_and(|(namespace, name)| {
        component(namespace) && component(name) && namespace != "terraform-providers"
    })
}

fn version(raw: &str) -> Result<Version, &'static str> {
    let version = Version::parse(raw).map_err(|_| BAD)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || [version.major, version.minor, version.patch]
            .into_iter()
            .any(|part| part > i32::MAX as u64)
    {
        return Err(BAD);
    }
    Ok(version)
}

fn literal<'a>(line: &'a str, indent: &str, key: &str) -> Option<&'a str> {
    let line = line.strip_prefix(indent)?;
    let (left, right) = line.split_once('=')?;
    if left.trim_end() != key || left.ends_with('\t') || right.trim_end() != right {
        return None;
    }
    right
        .trim_start_matches(' ')
        .strip_prefix('"')?
        .strip_suffix('"')
}

impl Project {
    fn parse(source: &str) -> Result<Self, &'static str> {
        if source.len() > MANIFEST_LIMIT || source.contains('\r') || !source.ends_with('\n') {
            return Err(BAD);
        }
        let mut lines = source.lines();
        if lines.next() != Some("terraform {") {
            return Err(BAD);
        }
        let mut first = lines.next().ok_or(BAD)?;
        let cli = if let Some(raw) = literal(first, "  ", "required_version") {
            version(raw)?;
            first = lines.next().ok_or(BAD)?;
            Some(raw.to_owned())
        } else {
            None
        };
        if first != "  required_providers {" {
            return Err(BAD);
        }
        let mut aliases = BTreeSet::new();
        let mut providers = BTreeMap::new();
        loop {
            let line = lines.next().ok_or(BAD)?;
            if line == "  }" {
                break;
            }
            let alias = line
                .strip_prefix("    ")
                .and_then(|line| line.strip_suffix(" = {"))
                .ok_or(BAD)?;
            if alias.len() > 100
                || !alias.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                || !alias
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
                || !aliases.insert(alias)
            {
                return Err(BAD);
            }
            let source = literal(lines.next().ok_or(BAD)?, "      ", "source").ok_or(BAD)?;
            let name = source.strip_prefix(REGISTRY).unwrap_or(source);
            if !package(name) {
                return Err(BAD);
            }
            let raw = literal(lines.next().ok_or(BAD)?, "      ", "version").ok_or(BAD)?;
            version(raw)?;
            if lines.next() != Some("    }")
                || providers.len() >= MAX_PROVIDERS
                || providers
                    .insert(
                        name.to_owned(),
                        Provider {
                            alias: alias.to_owned(),
                            source: source.to_owned(),
                            version: raw.to_owned(),
                        },
                    )
                    .is_some()
            {
                return Err(BAD);
            }
        }
        if providers.is_empty() || lines.next() != Some("}") || lines.next().is_some() {
            return Err(BAD);
        }
        Ok(Self { cli, providers })
    }
}

fn path(value: &str) -> bool {
    value.len() <= 512
        && value.ends_with(".tf")
        && crate::git::valid_path(value)
        && value.rsplit('/').next().is_some_and(|name| name.len() > 3)
}

fn lock_path(value: &str) -> String {
    let name = value.rsplit('/').next().unwrap_or(value);
    format!("{}.terraform.lock.hcl", &value[..value.len() - name.len()])
}

struct Lock {
    version: String,
    hashes: BTreeSet<String>,
}

type Records = BTreeMap<String, Lock>;

fn valid_h1(digest: &str) -> bool {
    let Some(raw) = digest.strip_prefix("h1:") else {
        return false;
    };
    let mut bytes = [0u8; 32];
    raw.len() == 44
        && STANDARD.decode_slice(raw, &mut bytes).ok() == Some(32)
        && STANDARD.encode(bytes) == raw
}

fn render(records: &Records) -> Result<String, &'static str> {
    let mut result = String::from(HEADER);
    for (index, (package, lock)) in records.iter().enumerate() {
        if index != 0 {
            result.push('\n');
        }
        result.push_str(&format!(
            "provider \"{REGISTRY}{package}\" {{\n  version     = \"{}\"\n  constraints = \"{}\"\n  hashes = [\n",
            lock.version, lock.version
        ));
        for hash in &lock.hashes {
            result.push_str(&format!("    \"{hash}\",\n"));
        }
        result.push_str("  ]\n}\n");
        if result.len() > LOCK_LIMIT {
            return Err(BAD);
        }
    }
    Ok(result)
}

fn original(project: &Project, source: &str) -> Result<Records, &'static str> {
    if source.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    let suffix = source
        .strip_prefix(HEADER)
        .and_then(|text| text.strip_suffix('\n'))
        .ok_or(BAD)?;
    let mut records = Records::new();
    for block in suffix.split("\n\n") {
        let mut lines = block.lines();
        let name = lines
            .next()
            .and_then(|line| line.strip_prefix("provider \""))
            .and_then(|line| line.strip_suffix("\" {"))
            .and_then(|line| line.strip_prefix(REGISTRY))
            .ok_or(BAD)?;
        let provider = project.providers.get(name).ok_or(BAD)?;
        let raw = literal(lines.next().ok_or(BAD)?, "  ", "version").ok_or(BAD)?;
        let constraints = literal(lines.next().ok_or(BAD)?, "  ", "constraints").ok_or(BAD)?;
        if raw != provider.version || constraints != raw || lines.next() != Some("  hashes = [") {
            return Err(BAD);
        }
        let mut hashes = BTreeSet::new();
        loop {
            let line = lines.next().ok_or(BAD)?;
            if line == "  ]" {
                break;
            }
            let digest = line
                .strip_prefix("    \"")
                .and_then(|line| line.strip_suffix("\","))
                .ok_or(BAD)?;
            if !valid_h1(digest)
                || hashes.len() >= MAX_PLATFORMS
                || !hashes.insert(digest.to_owned())
            {
                return Err(BAD);
            }
        }
        if hashes.is_empty()
            || lines.next() != Some("}")
            || lines.next().is_some()
            || records
                .insert(
                    name.to_owned(),
                    Lock {
                        version: raw.to_owned(),
                        hashes,
                    },
                )
                .is_some()
        {
            return Err(BAD);
        }
    }
    if records.len() != project.providers.len() || render(&records)? != source {
        return Err(BAD);
    }
    Ok(records)
}

fn known_platform(platform: &str) -> bool {
    matches!(
        platform,
        "linux_amd64"
            | "linux_arm64"
            | "linux_386"
            | "linux_arm"
            | "darwin_amd64"
            | "darwin_arm64"
            | "windows_amd64"
            | "windows_386"
    )
}

fn file_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && !value.ends_with('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn binary_name(name: &str, kind: &str, version: &str, platform: &str) -> bool {
    let prefix = format!("terraform-provider-{kind}_v{version}");
    name.strip_prefix(&prefix).is_some_and(|suffix| {
        if platform.starts_with("windows_") {
            matches!(suffix, ".exe" | "_x5.exe" | "_x6.exe")
        } else {
            matches!(suffix, "" | "_x5" | "_x6")
        }
    })
}

// The mirror h1 checksum is dirhash.Hash1 over unprefixed ZIP file names.
// Bind reviewed compressed bytes to their separate SHA-256, and independently
// bind the supplied complete regular file inventory to its h1. No decompression
// or package execution happens here. ZIP/inventory correspondence is the
// trusted supervisor's responsibility, not implied by either digest.
fn verify_receipt(receipt: &Receipt, remaining: &mut usize) -> Result<(), &'static str> {
    if !package(&receipt.package)
        || !known_platform(&receipt.platform)
        || !valid_h1(&receipt.content_hash)
        || !(1..=MAX_INVENTORY).contains(&receipt.files_base64.len())
    {
        return Err(BAD);
    }
    version(&receipt.version)?;
    *remaining = remaining.checked_sub(receipt.zip_base64.len()).ok_or(BAD)?;
    if !archive_sha256(&receipt.zip_base64, b"PK\x03\x04", &receipt.zip_sha256) {
        return Err(BAD);
    }
    let kind = receipt.package.rsplit('/').next().ok_or(BAD)?;
    let mut names = BTreeSet::new();
    let mut binary = 0usize;
    let mut hash = Sha256::new();
    for (name, encoded) in &receipt.files_base64 {
        if !file_name(name) || !names.insert(name.to_ascii_lowercase()) {
            return Err(BAD);
        }
        if name.to_ascii_lowercase().starts_with("terraform-provider-") {
            if !binary_name(name, kind, &receipt.version, &receipt.platform) {
                return Err(BAD);
            }
            binary += 1;
        }
        *remaining = remaining.checked_sub(encoded.len()).ok_or(BAD)?;
        if encoded.len() > FILE_LIMIT.div_ceil(3) * 4 {
            return Err(BAD);
        }
        let body = STANDARD.decode(encoded).map_err(|_| BAD)?;
        if body.len() > FILE_LIMIT || STANDARD.encode(&body) != *encoded {
            return Err(BAD);
        }
        hash.update(format!("{:x}  {name}\n", Sha256::digest(&body)).as_bytes());
    }
    if binary != 1 || format!("h1:{}", STANDARD.encode(hash.finalize())) != receipt.content_hash {
        return Err(BAD);
    }
    Ok(())
}

type Approvals<'a> = BTreeMap<(String, String, String), &'a Receipt>;

fn approved_hashes(
    approvals: &mut Approvals<'_>,
    package: &str,
    version: &str,
    platforms: &[String],
) -> Result<BTreeSet<String>, &'static str> {
    platforms
        .iter()
        .map(|platform| {
            let receipt = approvals
                .remove(&(package.to_owned(), version.to_owned(), platform.clone()))
                .ok_or(BAD)?;
            Ok(receipt.content_hash.clone())
        })
        .collect()
}

/// Exact independently verified provider mirror pair. Only the private
/// verifier can construct this authority; a raw file map cannot.
pub(crate) struct MirrorProposal {
    manifest: String,
    lock: String,
    originals: Files,
    changes: Files,
}

impl MirrorProposal {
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

fn checked(input: &[u8], name: &str, base: &str) -> Result<MirrorProposal, &'static str> {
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
        || !(1..=MAX_PLATFORMS).contains(&request.platforms.len())
        || request.platforms.windows(2).any(|pair| pair[0] >= pair[1])
        || request
            .platforms
            .iter()
            .any(|platform| !known_platform(platform))
    {
        return Err(BAD);
    }
    let (file, manifest) = request
        .files
        .iter()
        .find(|(name, _)| path(name))
        .ok_or(BAD)?;
    let lock_name = lock_path(file);
    let source = request.files.get(&lock_name).ok_or(BAD)?;
    let mut project = Project::parse(manifest)?;
    let mut records = original(&project, source)?;
    let expected = project
        .providers
        .len()
        .checked_add(request.group.updates.len())
        .and_then(|count| count.checked_mul(request.platforms.len()))
        .ok_or(BAD)?;
    if request.trusted.len() != expected {
        return Err(BAD);
    }
    let mut approvals = Approvals::new();
    let mut remaining = 12 * 1024 * 1024usize;
    for receipt in &request.trusted {
        if request.platforms.binary_search(&receipt.platform).is_err()
            || approvals
                .insert(
                    (
                        receipt.package.clone(),
                        receipt.version.clone(),
                        receipt.platform.clone(),
                    ),
                    receipt,
                )
                .is_some()
        {
            return Err(BAD);
        }
        verify_receipt(receipt, &mut remaining)?;
    }
    for (package, record) in &records {
        if record.hashes
            != approved_hashes(&mut approvals, package, &record.version, &request.platforms)?
        {
            return Err(BAD);
        }
    }
    let mut edited = manifest.clone();
    let mut seen = BTreeSet::new();
    for update in &request.group.updates {
        let dep = &update.dep;
        if dep.file != *file
            || dep.manager != "terraform"
            || dep.datasource != "terraform-provider"
            || !seen.insert(dep.name.as_str())
        {
            return Err(BAD);
        }
        let provider = project.providers.get_mut(&dep.name).ok_or(BAD)?;
        if dep.current != provider.version || version(&update.next)? <= version(&dep.current)? {
            return Err(BAD);
        }
        let hashes = approved_hashes(&mut approvals, &dep.name, &update.next, &request.platforms)?;
        let record = records.get_mut(&dep.name).ok_or(BAD)?;
        if hashes == record.hashes {
            return Err(BAD);
        }
        edited = providers::edit(&edited, update).map_err(|_| BAD)?;
        provider.version.clone_from(&update.next);
        *record = Lock {
            version: update.next.clone(),
            hashes,
        };
    }
    if !approvals.is_empty() || Project::parse(&edited)? != project {
        return Err(BAD);
    }
    let lock = render(&records)?;
    let manifest = file.clone();
    let changes = Files::from([(manifest.clone(), edited), (lock_name.clone(), lock)]);
    Ok(MirrorProposal {
        manifest,
        lock: lock_name,
        originals: request.files,
        changes,
    })
}

/// Read-only mirror lock replacement for one complete reviewed provider
/// project. The trusted supervisor authenticates the full configuration
/// root, selected platform set, registry and archive evidence.
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}

/// Explicit create-only local branch for the same sealed reviewed mirror
/// proposal, on a separately closed committed Terraform root. No provider
/// command, generic stage or recovery authority is introduced.
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Terraform mirror branch publication failed";
    let proposal = checked(input, name, base)?;
    let published =
        crate::git::create_terraform_mirror_branch(base, &proposal).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

/// Read-only local candidate observation, binding the same complete
/// independently reviewed provider mirror receipt and closed committed
/// root to the exact live immutable pair. Never external authentication.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Terraform mirror reviewed local stage check failed";
    let proposal = checked(input, name, base)?;
    let files = crate::git::check_terraform_mirror_stage(base, tree, commit, &proposal)
        .map_err(|_| ERROR)?;
    if files != 2 {
        return Err(ERROR);
    }
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
                         "reviewed_only":true,"remote_stage":false}),
    )
}

/// Restore only the exact withdrawn local mirror pair after rerunning the
/// independent receipt and immutable roster checks. Generic restoration
/// and remote staging remain held, and no provider code can run.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Terraform mirror restoration failed";
    let proposal = checked(input, name, base)?;
    crate::git::restore_terraform_mirror(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}
