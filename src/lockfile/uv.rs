//! Strict read-only uv 0.13.15 local virtual leaf lock consistency.
//! Actual local find-links wheel records omit hashes; supplied receipts
//! can establish their own byte identity, not the lock's artifact source.
//! No package resolution, archive inflation, file reads, writes or worker.
pub mod https_pair;
pub mod local_pair;
mod pair_common;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, io::Read};
use toml_edit::{ImDocument, InlineTable, Table};

const BAD: &str = "invalid or unsupported uv local leaf lock";
const MAX_FILE: usize = 256 * 1024;
const MAX_WHEELS: usize = 32;
const MAX_WHEEL: usize = 64 * 1024;
const MIRROR: &str = "../mirror";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    filename: String,
    sha256: String,
    size: usize,
    data_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    manifest: String,
    lock: String,
    #[serde(deserialize_with = "super::review::objects_up_to::<MAX_WHEELS, _, _>")]
    trusted: Vec<Receipt>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Report {
    schema: u8,
    root: String,
    package: String,
    version: String,
    manifest_sha256: String,
    lock_sha256: String,
    wheels: usize,
    lock_wheel_order: Vec<String>,
    supplied_receipts_sha256_verified: usize,
    consistent: bool,
    lock_hash_bound: bool,
    portable: bool,
    source_verified: bool,
    artifact_verified: bool,
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn name(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

fn stable(value: &str) -> bool {
    value.len() <= 64
        && semver::Version::parse(value).is_ok_and(|version| {
            version.pre.is_empty()
                && version.build.is_empty()
                && version.to_string() == value
                && [version.major, version.minor, version.patch]
                    .into_iter()
                    .all(|number| number <= i32::MAX as u64)
        })
}

fn document(source: &str) -> Option<ImDocument<&str>> {
    if source.len() > MAX_FILE || !source.ends_with('\n') || source.contains(['\r', '\0']) {
        return None;
    }
    ImDocument::parse(source).ok()
}

struct Project<'a> {
    root: &'a str,
    root_version: &'a str,
    dependency: &'a str,
    version: &'a str,
}

fn project(document: &Table) -> Option<Project<'_>> {
    if document.len() != 2 {
        return None;
    }
    let fields = document.get("project")?.as_table()?;
    let tool = document.get("tool")?.as_table()?;
    let uv = tool.get("uv")?.as_table()?;
    if fields.len() != 4
        || tool.len() != 1
        || uv.len() != 1
        || uv.get("package")?.as_bool()?
        || fields.get("requires-python")?.as_str()? != ">=3.12,<3.13"
    {
        return None;
    }
    let root = fields.get("name")?.as_str()?;
    let root_version = fields.get("version")?.as_str()?;
    let deps = fields.get("dependencies")?.as_array()?;
    if deps.len() != 1 {
        return None;
    }
    let (dependency, version) = deps.get(0)?.as_str()?.split_once("==")?;
    if !name(root)
        || !name(dependency)
        || root == dependency
        || !stable(root_version)
        || !stable(version)
    {
        return None;
    }
    Some(Project {
        root,
        root_version,
        dependency,
        version,
    })
}

fn one(table: &InlineTable, key: &str, expected: &str) -> bool {
    table.len() == 1 && table.get(key).and_then(|value| value.as_str()) == Some(expected)
}

fn root(entry: &Table, project: &Project<'_>) -> Option<()> {
    if entry.len() != 5
        || entry.get("name")?.as_str()? != project.root
        || entry.get("version")?.as_str()? != project.root_version
        || !one(entry.get("source")?.as_inline_table()?, "virtual", ".")
    {
        return None;
    }
    let dependencies = entry.get("dependencies")?.as_array()?;
    if dependencies.len() != 1
        || !one(
            dependencies.get(0)?.as_inline_table()?,
            "name",
            project.dependency,
        )
    {
        return None;
    }
    let metadata = entry.get("metadata")?.as_table()?;
    let requires = metadata.get("requires-dist")?.as_array()?;
    if metadata.len() != 1 || requires.len() != 1 {
        return None;
    }
    let requirement = requires.get(0)?.as_inline_table()?;
    if requirement.len() != 2
        || requirement.get("name")?.as_str()? != project.dependency
        || requirement.get("specifier")?.as_str()?.strip_prefix("==")? != project.version
    {
        return None;
    }
    Some(())
}

fn tag(value: &str) -> bool {
    value.split('.').all(|part| {
        !part.is_empty()
            && part.as_bytes()[0].is_ascii_alphanumeric()
            && part.as_bytes()[part.len() - 1].is_ascii_alphanumeric()
            && part
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    })
}

fn wheel(filename: &str, stem: &str) -> bool {
    if filename.len() > 256 {
        return false;
    }
    let tail = filename
        .strip_prefix(stem)
        .and_then(|value| value.strip_suffix(".whl"));
    let Some(tail) = tail else {
        return false;
    };
    let mut parts = tail.split('-');
    matches!((parts.next(),parts.next(),parts.next(),parts.next()),
        (Some(python),Some(abi),Some(platform),None) if tag(python)&&tag(abi)&&tag(platform))
}

fn leaf<'a>(entry: &'a Table, project: &Project<'_>) -> Option<Vec<&'a str>> {
    if entry.len() != 4
        || entry.get("name")?.as_str()? != project.dependency
        || entry.get("version")?.as_str()? != project.version
        || !one(entry.get("source")?.as_inline_table()?, "registry", MIRROR)
    {
        return None;
    }
    let wheels = entry.get("wheels")?.as_array()?;
    if !(1..=MAX_WHEELS).contains(&wheels.len()) {
        return None;
    }
    let stem = format!(
        "{}-{}-",
        project.dependency.replace('-', "_"),
        project.version
    );
    let mut ids = BTreeSet::new();
    let mut order = Vec::with_capacity(wheels.len());
    for entry in wheels {
        let entry = entry.as_inline_table()?;
        let filename = entry.get("path")?.as_str()?;
        // Local find-links emitted no size or hash. Do not silently
        // accept another lock authority (e.g. remote wheel URL or hash).
        if entry.len() != 1 || !wheel(filename, &stem) || !ids.insert(filename) {
            return None;
        }
        order.push(filename);
    }
    Some(order)
}

fn entries<'a>(document: &'a Table, project: &Project<'_>) -> Option<(&'a Table, &'a Table)> {
    if document.len() != 4
        || document.get("version")?.as_integer()? != 1
        || document.get("revision")?.as_integer()? != 5
        || document.get("requires-python")?.as_str()? != "==3.12.*"
    {
        return None;
    }
    let packages = document.get("package")?.as_array_of_tables()?;
    if packages.len() != 2 {
        return None;
    }
    let first = packages.get(0)?;
    let second = packages.get(1)?;
    let first_name = first.get("name")?.as_str()?;
    let second_name = second.get("name")?.as_str()?;
    // Observed canonical uv package order; match complete root/leaf
    // identities, not record array offsets chosen by a caller.
    if first_name >= second_name {
        return None;
    }
    let (root_entry, leaf_entry) =
        if first_name == project.root && second_name == project.dependency {
            (first, second)
        } else if first_name == project.dependency && second_name == project.root {
            (second, first)
        } else {
            return None;
        };
    root(root_entry, project)?;
    Some((root_entry, leaf_entry))
}

fn lock<'a>(document: &'a Table, project: &Project<'_>) -> Option<Vec<&'a str>> {
    let (_, leaf_entry) = entries(document, project)?;
    leaf(leaf_entry, project)
}

fn receipts(order: &[&str], trusted: &[Receipt]) -> Option<usize> {
    if order.len() != trusted.len() {
        return None;
    }
    let mut pending: BTreeSet<_> = order.iter().copied().collect();
    let mut budget = MAX_WHEEL * MAX_WHEELS;
    let mut encoded_budget = budget.div_ceil(3) * 4 + 4 * MAX_WHEELS;
    // No other path or filename can be smuggled beside an approved row.
    // Verify independently provided receipt bytes only; any external lock
    // hash/source binding must be performed separately by the caller. The
    // local mirror format has no such hash binding.
    let mut hashes = BTreeSet::new();
    for approval in trusted {
        if !pending.remove(approval.filename.as_str())
            || !(5..=MAX_WHEEL).contains(&approval.size)
            || approval.data_base64.len() > MAX_WHEEL.div_ceil(3) * 4
            || approval.sha256.len() != 64
            || !approval
                .sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return None;
        }
        budget = budget.checked_sub(approval.size)?;
        encoded_budget = encoded_budget.checked_sub(approval.data_base64.len())?;
        let archive = STANDARD.decode(&approval.data_base64).ok()?;
        if archive.len() != approval.size
            || !archive.starts_with(b"PK\x03\x04")
            || sha(&archive) != approval.sha256
            || !hashes.insert(approval.sha256.as_str())
        {
            return None;
        }
    }
    pending.is_empty().then_some(trusted.len())
}

/// Observe exact one-leaf virtual project and independently supplied
/// receipt bytes only. No proof of mirror availability, lock hash
/// binding, package metadata contents or portable publication.
pub fn inspect(input: impl Read) -> Result<Report, &'static str> {
    let req: Request = crate::unique_json::read_object(input, 4 * 1024 * 1024).ok_or(BAD)?;
    if req.schema != 1 {
        return Err(BAD);
    }
    let manifest = document(&req.manifest).ok_or(BAD)?;
    let project = project(&manifest).ok_or(BAD)?;
    let lock_doc = document(&req.lock).ok_or(BAD)?;
    let order = lock(&lock_doc, &project).ok_or(BAD)?;
    let count = receipts(&order, &req.trusted).ok_or(BAD)?;
    Ok(Report {
        schema: 1,
        root: project.root.into(),
        package: project.dependency.into(),
        version: project.version.into(),
        manifest_sha256: sha(req.manifest.as_bytes()),
        lock_sha256: sha(req.lock.as_bytes()),
        wheels: order.len(),
        lock_wheel_order: order.into_iter().map(str::to_owned).collect(),
        supplied_receipts_sha256_verified: count,
        consistent: true,
        lock_hash_bound: false,
        portable: false,
        source_verified: false,
        artifact_verified: false,
    })
}
