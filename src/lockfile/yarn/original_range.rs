//! Source-only finite historical original Yarn Classic range-leaf projector.
//! This module intentionally remains unregistered until an independently
//! computed original source candidate and literal branch can invoke it.
//! It is not the generic exact-pin leaf path, a source post-update worker,
//! an installed package, a full artifact or a local/remote publication proof.
use super::{Report, audit, direct_ranges, parse, provenance};
use crate::lockfile::{Strict, shared::verify_archive};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use sha2::{Digest, Sha256};

const BAD: &str = "invalid original historical Yarn range leaf receipt";
const PACKAGE: &str = "compare-versions";
const BRANCH: &str = "renovate/compare-versions-6.x";
const CONFIG: &str = "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a";
const OLD_MANIFEST: &str = "0697774c75c657374d276ae2e3dd4b8ee545683e362007e06a91bbb4f9dc3c39";
const OLD_LOCK: &str = "9bfba30f87e5f143462e93e410acfe07ede705aaeb50aef67e587a6ee63af7ad";
const NEW_MANIFEST: &str = "042326c05902f7bd5883a3468d5a330bb79b8be729dd34c64be596f134fa7a55";
const NEW_LOCK: &str = "a70de703263b498df2f1745a05303ce7750000074a899d1d7f07cd2272918087";
const ARCHIVES: &str = "027e07ea86048d661974d73fbfcd1b48d1783151fbe97fd5570d6d8ea9ccb7de";
const SOURCE_BASE: &str = "8b38fd0dee9bfccf23cf63b02d4911f1bf218955";
const SOURCE_TREE: &str = "b471052086b802c7adeaeaf07ca51b741f07427f";
const HISTORICAL_HEAD: &str = "872ff2814c8c1d70db14a2f7c504ff85752485ae";
const REFERENCE: &str = "f9ee0f07010bbb1d12c10a3119d24c4d916ff114";

struct ArchivePin {
    version: &'static str,
    sha1: &'static str,
    sri: &'static str,
    sha256: &'static str,
    size: usize,
    entries: u64,
    logical: u64,
}
const OLD: ArchivePin = ArchivePin {
    version: "3.6.0",
    sha1: "1a5689913685e5a87637b8d3ffca75514ec41d62",
    sri: "sha512-W6Af2Iw1z4CB7q4uU4hv646dW9GQuBM+YpC0UvUCWSD8w90SJjp+ujJuXaEMtAXBtSqGfMPuFOVn4/+FlaqfBA==",
    sha256: "fcbefdf7af9b0ed3407f141872fabb7c380723153c99b761ecf4f3a3ec2f96ca",
    size: 4391,
    entries: 6,
    logical: 12420,
};
const NEW: ArchivePin = ArchivePin {
    version: "6.1.0",
    sha1: "3f2131e3ae93577df111dba133e6db876ffe127a",
    sri: "sha512-LNZQXhqUvqUTotpZ00qLSaify3b4VFD588aRr8MKFw4CMUr98ytzCW5wDH5qx/DEY5kCDXcbcRuCqL0szEf2tg==",
    sha256: "317e9de7bad3f5518df84e2dbdd7f7bcd369e273fdb2ec6072623f5cad239268",
    size: 11468,
    entries: 29,
    logical: 55217,
};
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn resolved(pin: &ArchivePin) -> String {
    format!(
        "https://registry.yarnpkg.com/{PACKAGE}/-/{PACKAGE}-{}.tgz#{}",
        pin.version, pin.sha1
    )
}
fn npm_archive(pin: &ArchivePin) -> String {
    format!(
        "https://registry.npmjs.org/{PACKAGE}/-/{PACKAGE}-{}.tgz",
        pin.version
    )
}
fn block(pin: &ArchivePin) -> String {
    format!(
        "{PACKAGE}@^{}:\n  version \"{}\"\n  resolved \"{}\"\n  integrity {}",
        pin.version,
        pin.version,
        resolved(pin),
        pin.sri
    )
}
fn exact_str(v: &Value, field: &str, expected: &str) -> bool {
    v.get(field).and_then(Value::as_str) == Some(expected)
}
fn exact_bool(v: &Value, field: &str, expected: bool) -> bool {
    v.get(field).and_then(Value::as_bool) == Some(expected)
}

/// Bind independently captured bounded tar metadata by exact immutable
/// archive witness and each archive's cryptographic bytes. The fixture's
/// offline verifier independently checks recorded SHA1 URL fragment and
/// streaming tar metadata. This production component checks both raw
/// SHA-256 and underlying SRI again without extracting or running code.
fn archive(entry: &Value, pin: &ArchivePin) -> Result<(), String> {
    let meta = entry.get("metadata").ok_or(BAD)?;
    if !exact_str(entry, "version", pin.version)
        || !exact_str(entry, "resolved", &resolved(pin))
        || !exact_str(entry, "archive_url", &npm_archive(pin))
        || !exact_str(entry, "sha1", pin.sha1)
        || !exact_str(entry, "integrity", pin.sri)
        || !exact_str(entry, "archive_sha256", pin.sha256)
        || entry.get("compressed_bytes").and_then(Value::as_u64) != Some(pin.size as u64)
        || !exact_str(meta, "name", PACKAGE)
        || !exact_str(meta, "version", pin.version)
        || !meta
            .get("dependency_fields")
            .and_then(Value::as_object)
            .is_some_and(|v| v.is_empty())
        || !meta
            .get("install_lifecycle_script_names")
            .and_then(Value::as_array)
            .is_some_and(|v| v.is_empty())
        || !exact_bool(meta, "script_free_leaf", true)
        || !exact_bool(meta, "bin_present", false)
        || !exact_bool(meta, "gypfile_present", false)
        || meta.get("tar_entries").and_then(Value::as_u64) != Some(pin.entries)
        || meta.get("logical_member_bytes").and_then(Value::as_u64) != Some(pin.logical)
        || provenance(PACKAGE, pin.version, &resolved(pin), pin.sri) != Some(true)
    {
        return Err(BAD.into());
    }
    let encoded = entry.get("tgz_base64").and_then(Value::as_str).ok_or(BAD)?;
    if encoded.len() != pin.size.div_ceil(3) * 4 {
        return Err(BAD.into());
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| BAD)?;
    if bytes.len() != pin.size || sha(&bytes) != pin.sha256 {
        return Err(BAD.into());
    }
    verify_archive(encoded, pin.sri).map_err(|_| BAD.into())
}
fn archives(reference: &str) -> Result<(), String> {
    if reference.len() > 64 * 1024 || sha(reference.as_bytes()) != ARCHIVES {
        return Err(BAD.into());
    }
    let Strict(v) = serde_json::from_str::<Strict>(reference).map_err(|_| BAD)?;
    if v.get("schema").and_then(Value::as_u64) != Some(1)
        || !exact_str(&v, "revision", REFERENCE)
        || !exact_str(&v, "package", PACKAGE)
        || !exact_str(&v, "source_commit", SOURCE_BASE)
        || !exact_str(&v, "source_tree", SOURCE_TREE)
        || v.get("public_historical_pr").and_then(Value::as_u64) != Some(35)
        || !exact_str(&v, "public_historical_head", HISTORICAL_HEAD)
        || !exact_str(&v, "original_manifest_sha256", OLD_MANIFEST)
        || !exact_str(&v, "original_lock_sha256", OLD_LOCK)
        || !exact_str(&v, "historical_manifest_sha256", NEW_MANIFEST)
        || !exact_str(&v, "historical_lock_sha256", NEW_LOCK)
        || !exact_bool(&v, "archive_sri_verified", true)
        || [
            "archive_runtime_executed",
            "package_installed",
            "actual_release_timestamp_latest_verified",
            "source_post_update_complete",
            "artifact_complete",
            "remote_stage",
        ]
        .iter()
        .any(|field| !exact_bool(&v, field, false))
    {
        return Err(BAD.into());
    }
    let [old, new] = v
        .get("archives")
        .and_then(Value::as_array)
        .ok_or(BAD)?
        .as_slice()
    else {
        return Err(BAD.into());
    };
    archive(old, &OLD)?;
    archive(new, &NEW)
}

/// Sealed exact graph component. It conveys checked original/candidate raw
/// bytes and archive pair identity, not source action authorization. Only
/// the future separate typed original source branch receipt may publish an
/// inert local Git proposal, after checking all other source identities.
pub(crate) struct ReviewedHistoricalRangeLeaf {
    manifest: String,
    lock: String,
    graph: Report,
    projection_sha256: String,
}
impl ReviewedHistoricalRangeLeaf {
    pub(crate) fn manifest(&self) -> &str {
        &self.manifest
    }
    pub(crate) fn lock(&self) -> &str {
        &self.lock
    }
    pub(crate) fn graph(&self) -> &Report {
        &self.graph
    }
    pub(crate) fn projection_sha256(&self) -> &str {
        &self.projection_sha256
    }
    pub(crate) fn archive_reference_sha256(&self) -> &'static str {
        ARCHIVES
    }
    pub(crate) fn old_archive_sha256(&self) -> &'static str {
        OLD.sha256
    }
    pub(crate) fn new_archive_sha256(&self) -> &'static str {
        NEW.sha256
    }
}

/// Deliberately one exact observed original source range leaf transition.
/// All original known scripts, wildcard peers and unrelated legacy records
/// remain inert and byte-identical; the generic leaf/project guard's scope
/// is unchanged. No caller-supplied candidate lock or arbitrary update list.
pub(crate) fn review_compare_versions(
    manifest: &str,
    lock: &str,
    config: &str,
    source_manifest: &str,
    archive_reference: &str,
) -> Result<ReviewedHistoricalRangeLeaf, String> {
    if manifest.len() > 1024 * 1024
        || lock.len() > 8 * 1024 * 1024
        || config.len() > 1024 * 1024
        || source_manifest.len() > 1024 * 1024
        || sha(manifest.as_bytes()) != OLD_MANIFEST
        || sha(lock.as_bytes()) != OLD_LOCK
        || sha(config.as_bytes()) != CONFIG
        || sha(source_manifest.as_bytes()) != NEW_MANIFEST
    {
        return Err(BAD.into());
    }
    archives(archive_reference)?;
    let old_manifest = parse(manifest)?;
    let mut expected = old_manifest.clone();
    if expected["dependencies"][PACKAGE].as_str() != Some("^3.6.0") {
        return Err(BAD.into());
    }
    expected["dependencies"][PACKAGE] = Value::String("^6.1.0".into());
    if parse(source_manifest)? != expected {
        return Err(BAD.into());
    }
    let graph = audit(&old_manifest, lock).ok_or(BAD)?;
    let mut ranges = direct_ranges(manifest, lock).ok_or(BAD)?;
    if ranges
        .get(PACKAGE)
        .map(|(raw, current)| (raw.as_str(), current.as_str()))
        != Some(("^3.6.0", "3.6.0"))
    {
        return Err(BAD.into());
    }
    // The pinned original name occurs exactly once as a selector and once
    // in its resolved URL. A second record or incoming edge is unsupported.
    if lock.lines().filter(|line| line.contains(PACKAGE)).count() != 2 {
        return Err(BAD.into());
    }
    let old = block(&OLD);
    let new = block(&NEW);
    let mut matches = lock.match_indices(&old);
    let (start, _) = matches.next().ok_or(BAD)?;
    let end = start.checked_add(old.len()).ok_or(BAD)?;
    if matches.next().is_some()
        || (start != 0 && !lock.get(..start).is_some_and(|v| v.ends_with("\n\n")))
        || !lock
            .get(end..)
            .is_some_and(|v| v.starts_with("\n\n") || v == "\n")
    {
        return Err(BAD.into());
    }
    let candidate_lock = format!(
        "{}{}{}",
        lock.get(..start).ok_or(BAD)?,
        new,
        lock.get(end..).ok_or(BAD)?
    );
    if sha(candidate_lock.as_bytes()) != NEW_LOCK
        || candidate_lock
            .lines()
            .filter(|line| line.contains(PACKAGE))
            .count()
            != 2
        || audit(&expected, &candidate_lock).ok_or(BAD)? != graph
    {
        return Err(BAD.into());
    }
    ranges.insert(PACKAGE.into(), ("^6.1.0".into(), "6.1.0".into()));
    if direct_ranges(source_manifest, &candidate_lock).ok_or(BAD)? != ranges {
        return Err(BAD.into());
    }
    let mut digest = Sha256::new();
    for s in [
        "renovo-original-eslint-historical-range-leaf-v1",
        SOURCE_BASE,
        SOURCE_TREE,
        HISTORICAL_HEAD,
        BRANCH,
        PACKAGE,
        "^3.6.0",
        "^6.1.0",
        config,
        manifest,
        lock,
        source_manifest,
        &candidate_lock,
        ARCHIVES,
        OLD.sha256,
        NEW.sha256,
    ] {
        digest.update((s.len() as u64).to_be_bytes());
        digest.update(s.as_bytes());
    }
    Ok(ReviewedHistoricalRangeLeaf {
        manifest: source_manifest.to_owned(),
        lock: candidate_lock,
        graph,
        projection_sha256: format!("{:x}", digest.finalize()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_actual_archive_pair_matches_both_exact_receipts() -> Result<(), String> {
        let frozen = include_str!(
            "../../../fixtures/original-complete-tree-source/historical-eslint-compare-versions-archives.reference.json"
        );
        archives(frozen)?;
        assert_eq!(sha(frozen.as_bytes()), ARCHIVES);
        Ok(())
    }
}
