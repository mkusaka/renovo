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
    let mut grants = BTreeMap::new();
    for release in trusted {
        if grants.insert(release.key(), release).is_some() {
            return Err("duplicate release authorization".into());
        }
    }
    let mut partitions = BTreeMap::<String, (&str, &str, Vec<Value>)>::new();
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
        records.push(release.record());
    }
    if partitions.len() != candidates.len() || !grants.is_empty() {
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
        let request = serde_json::to_vec(&Envelope {
            file,
            original_manifest: manifest,
            original_lock: original,
            candidate_lock: candidate,
            trusted: records,
        })
        .map_err(|_| "invalid release batch")?;
        match manager {
            "npm" => super::validate_request(&request)?,
            "cargo" => super::cargo::validate_request(&request)?,
            "bundler" => super::bundler::validate_request(&request)?,
            _ => return Err("unsupported lockfile manager".into()),
        };
    }
    Ok(VerifiedLocks {
        manifests,
        files: candidates,
    })
}
