//! Bind every admitted lockfile to the same manifest patch and immutable snapshot.
use crate::{Group, Update, git, publish};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;

/// Supervisor-authenticated release records. File always identifies a manifest.
#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "manager", rename_all = "lowercase", deny_unknown_fields)]
pub enum Release {
    Npm {
        file: String,
        package: String,
        version: String,
        resolved: String,
        integrity: String,
    },
    Cargo {
        file: String,
        package: String,
        version: String,
        checksum: String,
    },
    Bundler {
        file: String,
        package: String,
        version: String,
        checksum: String,
    },
}

impl Release {
    fn key(&self) -> (&str, &str, &str, &str) {
        match self {
            Self::Npm {
                file,
                package,
                version,
                ..
            } => ("npm", file, package, version),
            Self::Cargo {
                file,
                package,
                version,
                ..
            } => ("cargo", file, package, version),
            Self::Bundler {
                file,
                package,
                version,
                ..
            } => ("bundler", file, package, version),
        }
    }

    fn record(&self) -> Value {
        match self {
            Self::Npm {
                package,
                version,
                resolved,
                integrity,
                ..
            } => {
                json!({ "package":package,"version":version,"resolved":resolved,"integrity":integrity })
            }
            Self::Cargo {
                package,
                version,
                checksum,
                ..
            }
            | Self::Bundler {
                package,
                version,
                checksum,
                ..
            } => json!({"package":package,"version":version,"checksum":checksum}),
        }
    }
}

fn check_encoded_size(value: &impl Serialize, limit: usize) -> Result<(), String> {
    struct Budget(usize);
    impl std::io::Write for Budget {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 = self
                .0
                .checked_sub(bytes.len())
                .ok_or_else(|| std::io::Error::other("request exceeds budget"))?;
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(Budget(limit), value).map_err(|_| "invalid release batch".into())
}

#[test]
fn batch_size_includes_escaping_and_multibyte_payloads() {
    let input = ["line\n\t\0", "é", r#"\""#];
    let exact = serde_json::to_vec(&input).unwrap().len();
    assert!(check_encoded_size(&input, exact).is_ok());
    assert!(check_encoded_size(&input, exact - 1).is_err());
}

/// The checked candidate files cannot be mutated while this evidence exists.
/// Consumers must use the associated manifests, never a second patch.
pub struct VerifiedLocks<'a> {
    manifests: &'a publish::VerifiedPatch,
    files: &'a Files,
}

impl VerifiedLocks<'_> {
    pub fn manifests(&self) -> &publish::VerifiedPatch {
        self.manifests
    }
    pub fn revision(&self) -> &str {
        self.manifests.revision()
    }
    pub fn files(&self) -> &Files {
        self.files
    }
}

fn sibling(update: &Update) -> Result<String, String> {
    let dep = &update.dep;
    let (manifest, lock) = match dep.manager.as_str() {
        "npm" => ("package.json", "package-lock.json"),
        "cargo" => ("Cargo.toml", "Cargo.lock"),
        "bundler" => ("Gemfile", "Gemfile.lock"),
        _ => return Err("unsupported lockfile manager".into()),
    };
    let name = dep.file.rsplit('/').next().unwrap_or_default();
    if name != manifest || !git::valid_path(&dep.file) {
        return Err("invalid lockfile manifest path".into());
    }
    Ok(format!(
        "{}{lock}",
        &dep.file[..dep.file.len() - manifest.len()]
    ))
}

/// Sorted, deduplicated sibling locks to capture alongside all planned manifests.
pub fn paths(group: &Group) -> Result<Vec<String>, String> {
    if group.updates.is_empty() {
        return Err("empty lockfile plan".into());
    }
    let files = group
        .updates
        .iter()
        .map(sibling)
        .collect::<Result<BTreeSet<_>, _>>()?;
    Ok(files.into_iter().collect())
}

type Partitions<'a> = BTreeMap<String, (&'a str, &'a str, Vec<&'a Release>)>;

fn partition<'a>(group: &'a Group, trusted: &'a [Release]) -> Result<Partitions<'a>, String> {
    if group.updates.is_empty() || group.updates.len() != trusted.len() {
        return Err("incomplete authorization coverage".into());
    }
    let mut grants = BTreeMap::new();
    for release in trusted {
        if grants.insert(release.key(), release).is_some() {
            return Err("duplicate release authorization".into());
        }
    }
    let mut partitions = Partitions::new();
    for update in &group.updates {
        let dep = &update.dep;
        let next = if dep.manager == "cargo" && dep.current.starts_with('=') {
            update.next.strip_prefix('=').unwrap_or(&update.next)
        } else {
            &update.next
        };
        let release = grants
            .remove(&(
                dep.manager.as_str(),
                dep.file.as_str(),
                dep.name.as_str(),
                next,
            ))
            .ok_or("missing matching release authorization")?;
        let (_, _, records) = partitions
            .entry(sibling(update)?)
            .or_insert_with(|| (&dep.manager, &dep.file, Vec::new()));
        if records.len() >= 256 {
            return Err("too many upgrades for one lockfile".into());
        }
        records.push(release);
    }
    if !grants.is_empty() {
        return Err("incomplete authorization coverage".into());
    }
    Ok(partitions)
}

/// Check the exact locked resolver's captured inputs before worker dispatch.
/// Publication still requires full semantic validation of each candidate.
pub fn resolver_inputs(
    group: &Group,
    originals: &Files,
    trusted: &[Release],
) -> Result<(), String> {
    const BAD: &str = "invalid locked resolver input";
    let paths = group.updates.iter().map(|u| u.dep.file.as_str());
    crate::workspace::NpmTargets::new(paths)
        .for_npm()
        .check(originals)
        .map_err(|_| BAD)?;
    if group.updates.iter().any(|u| {
        !matches!(
            (u.dep.manager.as_str(), u.dep.datasource.as_str()),
            ("npm", "npm") | ("cargo", "crate") | ("bundler", "rubygems")
        )
    }) {
        return Err(BAD.into());
    }
    for (path, (manager, file, records)) in partition(group, trusted)? {
        let manifest = originals.get(file).ok_or(BAD)?;
        let previous = originals.get(&path).ok_or(BAD)?;
        if [manifest, previous]
            .iter()
            .any(|s| s.is_empty() || s.len() > 8 * 1024 * 1024 || s.contains('\0'))
        {
            return Err(BAD.into());
        }
        match manager {
            "npm" => {
                let mut approvals = Vec::with_capacity(records.len());
                for record in records {
                    let Release::Npm {
                        package,
                        version,
                        resolved,
                        integrity,
                        ..
                    } = record
                    else {
                        return Err(BAD.into());
                    };
                    approvals.push(super::NpmRelease {
                        package,
                        version,
                        resolved,
                        integrity,
                    });
                }
                super::expected_npm(manifest, previous, &approvals).map_err(|_| BAD)?;
            }
            "cargo" | "bundler" => {
                let mut approvals = Vec::with_capacity(records.len());
                for record in records {
                    let (Release::Cargo {
                        package,
                        version,
                        checksum,
                        ..
                    }
                    | Release::Bundler {
                        package,
                        version,
                        checksum,
                        ..
                    }) = record
                    else {
                        return Err(BAD.into());
                    };
                    approvals.push(super::CheckedRelease {
                        package,
                        version,
                        checksum,
                    });
                }
                if manager == "cargo" {
                    super::cargo::check_lock(manifest, previous, &approvals, None)
                } else {
                    super::bundler::preflight(file, manifest, previous, &approvals)
                }
                .map_err(|_| BAD)?;
            }
            _ => return Err(BAD.into()),
        }
    }
    Ok(())
}

/// Require complete candidate coverage and a one-to-one match with the
/// supervisor's grants. The supervisor obtains snapshot and observed_revision
/// together from the SCM, independently of candidate bytes.
pub fn validate<'a>(
    group: &Group,
    snapshot: &Files,
    candidates: &'a Files,
    trusted: &[Release],
    manifests: &'a publish::VerifiedPatch,
    observed_revision: &str,
) -> Result<VerifiedLocks<'a>, String> {
    crate::workspace::ensure_independent(
        snapshot,
        group.updates.iter().map(|u| u.dep.file.as_str()),
    )?;
    if manifests.revision() != observed_revision
        || trusted.len() != group.updates.len()
        || paths(group)?.iter().ne(candidates.keys())
        || publish::reconstruct(group, snapshot)? != *manifests.files()
    {
        return Err("incomplete or stale lockfile batch".into());
    }
    let partitions = partition(group, trusted)?;
    if partitions.len() != candidates.len() {
        return Err("incomplete authorization coverage".into());
    }
    #[derive(Serialize)]
    struct Envelope<'s> {
        file: &'s str,
        original_manifest: &'s str,
        original_lock: &'s str,
        candidate_lock: &'s str,
        trusted: Vec<Value>,
    }
    for (lock, (manager, file, records)) in partitions {
        let original = snapshot.get(&lock).ok_or("missing original lockfile")?;
        let candidate = candidates.get(&lock).ok_or("missing candidate lockfile")?;
        let manifest = snapshot.get(file).ok_or("missing original manifest")?;
        if [original, candidate, manifest]
            .iter()
            .any(|s| s.len() > 8 * 1024 * 1024)
        {
            return Err("oversized lockfile input".into());
        }
        let envelope = Envelope {
            file,
            original_manifest: manifest,
            original_lock: original,
            candidate_lock: candidate,
            trusted: records.into_iter().map(Release::record).collect(),
        };
        // Keep the same encoded request ceiling as the independent wire
        // validator without allocating or decoding a second pair of locks.
        check_encoded_size(&envelope, 32 * 1024 * 1024)?;
        let approved =
            serde_json::to_vec(&envelope.trusted).map_err(|_| "invalid release batch")?;
        match manager {
            "npm" => {
                let approvals: Vec<super::NpmRelease<'_>> = serde_json::from_slice(&approved)
                    .map_err(|_| "invalid npm validation request")?;
                super::validate_parts(file, manifest.clone(), original, candidate, &approvals)?;
            }
            "cargo" | "bundler" => {
                let approvals: Vec<super::CheckedRelease<'_>> =
                    serde_json::from_slice(&approved).map_err(|_| "invalid release batch")?;
                let validate = if manager == "cargo" {
                    super::cargo::validate_parts
                } else {
                    super::bundler::validate_parts
                };
                validate(file, manifest.clone(), original, candidate, &approvals)?;
            }
            _ => return Err("unsupported lockfile manager".into()),
        }
    }
    Ok(VerifiedLocks {
        manifests,
        files: candidates,
    })
}

/// Opaque package bytes, independently bound to one file-scoped receipt.
/// A shared package in two scopes must arrive via two authorized grants.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Payload {
    pub manager: String,
    pub file: String,
    pub package: String,
    pub version: String,
    pub data_base64: String,
}

/// Require byte evidence and the same complete, validated lockfile batch.
pub fn validate_archived<'a>(
    group: &Group,
    snapshot: &Files,
    candidates: &'a Files,
    trusted: &[Release],
    manifests: &'a publish::VerifiedPatch,
    observed_revision: &str,
    payloads: &[Payload],
) -> Result<VerifiedLocks<'a>, String> {
    let locks = validate(
        group,
        snapshot,
        candidates,
        trusted,
        manifests,
        observed_revision,
    )?;
    verify_payloads(trusted, payloads)?;
    Ok(locks)
}

fn verify_payloads(trusted: &[Release], payloads: &[Payload]) -> Result<(), String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha256, Sha512};
    const ERROR: &str = "invalid package evidence";
    if trusted.len() != payloads.len() || trusted.is_empty() {
        return Err(ERROR.into());
    }
    let mut pending: BTreeMap<_, _> = trusted.iter().map(|r| (r.key(), r)).collect();
    let mut remaining = 12usize << 20;
    for payload in payloads {
        let key = (
            payload.manager.as_str(),
            payload.file.as_str(),
            payload.package.as_str(),
            payload.version.as_str(),
        );
        let receipt = pending.remove(&key).ok_or(ERROR)?;
        remaining = remaining
            .checked_sub(payload.data_base64.len())
            .ok_or(ERROR)?;
        let data = STANDARD.decode(&payload.data_base64).map_err(|_| ERROR)?;
        if data.is_empty() || data.len() > 8 << 20 {
            return Err(ERROR.into());
        }
        let matched = match receipt {
            Release::Npm { integrity, .. } => {
                data.starts_with(&[31, 139, 8])
                    && integrity.strip_prefix("sha512-")
                        == Some(STANDARD.encode(Sha512::digest(&data)).as_str())
            }
            Release::Cargo { checksum, .. } | Release::Bundler { checksum, .. } => {
                *checksum == format!("{:x}", Sha256::digest(&data))
            }
        };
        if !matched {
            return Err(ERROR.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod evidence_tests {
    use super::*;
    #[test]
    fn identical_names_do_not_share_receipts() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use sha2::{Digest, Sha256, Sha512};
        let mut payloads: Vec<_> = [
            ("cargo", "Cargo.toml"),
            ("bundler", "Gemfile"),
            ("npm", "package.json"),
        ]
        .into_iter()
        .map(|(manager, file)| Payload {
            manager: manager.into(),
            file: file.into(),
            package: "demo".into(),
            version: "1.0.0".into(),
            data_base64: STANDARD.encode(manager),
        })
        .collect();
        let npm = [31, 139, 8, 1, 2, 3];
        payloads[2].data_base64 = STANDARD.encode(npm);
        let receipts = [
            Release::Npm {
                file: "package.json".into(),
                package: "demo".into(),
                version: "1.0.0".into(),
                resolved: "https://example.invalid/demo.tgz".into(),
                integrity: format!("sha512-{}", STANDARD.encode(Sha512::digest(npm))),
            },
            Release::Cargo {
                file: "Cargo.toml".into(),
                package: "demo".into(),
                version: "1.0.0".into(),
                checksum: format!("{:x}", Sha256::digest(b"cargo")),
            },
            Release::Bundler {
                file: "Gemfile".into(),
                package: "demo".into(),
                version: "1.0.0".into(),
                checksum: format!("{:x}", Sha256::digest(b"bundler")),
            },
        ];
        verify_payloads(&receipts, &payloads).unwrap();
        assert!(verify_payloads(&receipts, &payloads[..2]).is_err());
        payloads[1].file = "nested/Gemfile".into();
        assert!(verify_payloads(&receipts, &payloads).is_err());
        payloads[1].file = "Gemfile".into();
        payloads[0].data_base64 = payloads[1].data_base64.clone();
        assert!(verify_payloads(&receipts, &payloads).is_err());
    }
}
