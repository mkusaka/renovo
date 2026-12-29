//! Pure validation of replacement contents for existing regular manifests.
//! Trusted callers must supply an immutable snapshot and a plan for its revision.
//! Filesystem metadata and SCM compare-and-swap belong to the eventual publisher.
use crate::{Group, providers};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;

/// A checked manifest-only patch. Does not confer permission to publish.
pub struct VerifiedPatch {
    revision: String,
    files: Files,
}

impl VerifiedPatch {
    pub fn revision(&self) -> &str {
        &self.revision
    }

    pub fn files(&self) -> &Files {
        &self.files
    }
}

/// Derive the entire expected diff using the trusted provider code. Do not use
/// worker output as the input to any subsequent manifest edits.
pub fn reconstruct(group: &Group, files: &Files) -> Result<Files, String> {
    reconstruct_with(group, files, &crate::custom::CustomManagers::default())
}

pub fn reconstruct_with(
    group: &Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
) -> Result<Files, String> {
    reconstruct_observed(group, files, custom, |_, _, _| Ok(()))
}

/// Check each non-custom transformation before it feeds the next one.
/// An observer can veto a native transformation but cannot substitute its own.
pub(crate) fn reconstruct_observed(
    group: &Group,
    files: &Files,
    custom: &crate::custom::CustomManagers,
    mut observe: impl FnMut(&str, &crate::Update, &str) -> Result<(), String>,
) -> Result<Files, String> {
    if group.updates.is_empty() {
        return Err("empty update group".into());
    }
    let mut staged = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for update in &group.updates {
        let dep = &update.dep;
        let file = &dep.file;
        if file.contains(['\\', ':'])
            || file.chars().any(char::is_control)
            || file.split('/').any(|part| {
                matches!(part, "" | "." | "..")
                    || part
                        .trim_end_matches(['.', ' '])
                        .eq_ignore_ascii_case(".git")
            })
        {
            return Err("invalid manifest path".into());
        }
        if !seen.insert((file, &dep.manager, &dep.name)) {
            return Err("duplicate planned dependency".into());
        }
        let original = files.get(file).ok_or("missing manifest")?;
        let current = staged.get(file).unwrap_or(original);
        let changed = if matches!(
            dep.manager.as_str(),
            crate::custom::MANAGER | crate::custom::JSON_MANAGER
        ) {
            custom.edit(current, update)?
        } else {
            let native = providers::edit(current, update)?;
            observe(current, update, &native)?;
            native
        };
        if changed == *current {
            return Err("empty manifest edit".into());
        }
        staged.insert(file.clone(), changed);
    }
    Ok(staged)
}

/// Compare exact bytes for every replacement. Reject stale, missing, extra,
/// partially updated or reformatted content. Retain only trusted reconstruction.
pub fn validate(
    group: &Group,
    files: &Files,
    proposed: &Files,
    expected_revision: &str,
    observed_revision: &str,
) -> Result<VerifiedPatch, String> {
    validate_with(
        group,
        files,
        proposed,
        expected_revision,
        observed_revision,
        &crate::custom::CustomManagers::default(),
    )
}

pub fn validate_with(
    group: &Group,
    files: &Files,
    proposed: &Files,
    expected_revision: &str,
    observed_revision: &str,
    custom: &crate::custom::CustomManagers,
) -> Result<VerifiedPatch, String> {
    if !matches!(expected_revision.len(), 40 | 64)
        || !expected_revision.bytes().all(|b| b.is_ascii_hexdigit())
        || expected_revision.bytes().all(|b| b == b'0')
        || observed_revision != expected_revision
    {
        return Err("invalid or stale revision".into());
    }
    let expected = reconstruct_with(group, files, custom)?;
    if expected != *proposed {
        return Err("patch does not match the complete group".into());
    }
    Ok(VerifiedPatch {
        revision: expected_revision.to_owned(),
        files: expected,
    })
}

/// Bind validated artifacts to the precise manifest patch used during verification.
/// The publisher must compare both kinds of original blob with the same base.
pub fn with_locks(
    locks: &crate::lockfile::batch::VerifiedLocks<'_>,
) -> Result<VerifiedPatch, String> {
    let patch = locks.manifests();
    let mut files = patch.files.clone();
    for (path, lock) in locks.files() {
        if files.insert(path.clone(), lock.clone()).is_some() {
            return Err("artifact overlaps manifest".into());
        }
    }
    Ok(VerifiedPatch {
        revision: patch.revision.clone(),
        files,
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormulaGroup {
    name: String,
    updates: [crate::Update; 1],
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormulaInput<'a> {
    revision: &'a str,
    group: FormulaGroup,
    source: String,
    manifest_sha256: &'a str,
    #[serde(borrow)]
    approval: crate::lockfile::homebrew::Approval<'a>,
    archive_base64: &'a str,
}

fn check_homebrew(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<(VerifiedPatch, Files), &'static str> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha256};
    use zeroize::Zeroizing;

    const INVALID: &str = "invalid Homebrew transaction";
    const MAX_ARCHIVE: usize = 8 * 1024 * 1024;
    if input.len() > 16 * 1024 * 1024
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|v| v.is_ascii_digit() || matches!(v, b'a'..=b'f'))
        || base.bytes().all(|v| v == b'0')
        || name.trim().is_empty()
    {
        return Err(INVALID);
    }
    let request: FormulaInput<'_> = serde_json::from_slice(input).map_err(|_| INVALID)?;
    if request.group.name != name
        || request.revision != base
        || request.source.len() > 16 * 1024
        || request.archive_base64.len() > MAX_ARCHIVE.div_ceil(3) * 4
        || format!("{:x}", Sha256::digest(request.source.as_bytes())) != request.manifest_sha256
    {
        return Err(INVALID);
    }
    let archive = Zeroizing::new(
        STANDARD
            .decode(request.archive_base64)
            .map_err(|_| INVALID)?,
    );
    if archive.len() > MAX_ARCHIVE {
        return Err(INVALID);
    }
    let replacement = crate::lockfile::homebrew::edit(
        &request.source,
        &request.group.updates[0],
        &request.approval,
        &archive,
    )
    .map_err(|_| INVALID)?;
    let path = request.approval.file.to_owned();
    let patch = VerifiedPatch {
        revision: base.into(),
        files: Files::from([(path.clone(), replacement)]),
    };
    Ok((patch, Files::from([(path, request.source)])))
}

/// Reconstruct a single reviewed Formula change from a trusted private
/// envelope. No Git access. The caller must independently approve the
/// revision, manifest digest, URLs and archive digest.
pub fn homebrew_proposal(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<VerifiedPatch, &'static str> {
    check_homebrew(input, name, base).map(|(patch, _)| patch)
}

/// Bind the complete proposal to the actual committed blob and current HEAD.
/// Creates a local branch only. The working tree and index remain untouched.
pub fn branch_homebrew(
    input: &[u8],
    name: &str,
    base: &str,
) -> Result<crate::git::Published, &'static str> {
    let (patch, originals) = check_homebrew(input, name, base)?;
    crate::git::create_branch(&patch, &originals).map_err(|_| "Homebrew publication failed")
}

/// A separate opt-in transaction for a reviewed, complete npm workspace.
/// The supervisor must bind the requested group and revision to the input.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceInput {
    revision: String,
    group: Group,
    files: Files,
    members: Vec<String>,
    candidates: Files,
    trusted: Vec<crate::lockfile::batch::Release>,
    archives: Vec<crate::lockfile::shared::Archive>,
}

pub fn workspace(
    input: &[u8],
    name: &str,
    base: &str,
    write_branch: bool,
) -> Result<serde_json::Value, &'static str> {
    const INVALID: &str = "invalid workspace transaction";
    let request: WorkspaceInput = serde_json::from_slice(input).map_err(|_| INVALID)?;
    let members: BTreeSet<_> = request.members.iter().cloned().collect();
    if members.is_empty()
        || members.len() > 64
        || members.len() != request.members.len()
        || request.group.name != name
        || name.trim().is_empty()
        || request.revision != base
        || request.files.len() != members.len() + 2
        || request.candidates.len() != 1
        || !request.candidates.contains_key("package-lock.json")
    {
        return Err(INVALID);
    }
    let manifests = reconstruct(&request.group, &request.files).map_err(|_| INVALID)?;
    let mut patch = validate(
        &request.group,
        &request.files,
        &manifests,
        &request.revision,
        base,
    )
    .map_err(|_| INVALID)?;
    let review = crate::lockfile::shared::Review {
        root: "package.json",
        members: &members,
        snapshot: &request.files,
        revision: base,
    };
    crate::lockfile::shared::validate(
        &review,
        &request.group,
        &request.candidates,
        &request.trusted,
        &patch,
    )
    .map_err(|_| INVALID)?;
    crate::lockfile::shared::verify_archives(&request.group, &request.trusted, &request.archives)
        .map_err(|_| INVALID)?;
    if !write_branch {
        return Ok(
            serde_json::json!({"verified":true,"members":members.len(),"updates":request.group.updates.len()}),
        );
    }
    crate::git::check_workspace(base, &request.files, &members).map_err(|_| INVALID)?;
    for (path, body) in request.candidates {
        if patch.files.insert(path, body).is_some() {
            return Err(INVALID);
        }
    }
    let published = crate::git::create_branch(&patch, &request.files)
        .map_err(|_| "workspace publication failed")?;
    serde_json::to_value(published).map_err(|_| INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Update;

    fn fixture() -> Result<(Group, Files), String> {
        let path = "web/package.json";
        let source = r#"{"dependencies":{"one":"1.0.0","two":"1.1.0"}}"#;
        let updates = providers::extract(path, source)?
            .into_iter()
            .map(|dep| Update {
                dep,
                next: "1.2.0".into(),
            })
            .collect();
        Ok((
            Group {
                name: "web".into(),
                updates,
            },
            Files::from([(path.into(), source.into())]),
        ))
    }

    #[test]
    fn accepts_complete_group_only() -> Result<(), String> {
        let (group, files) = fixture()?;
        let rev = "a".repeat(40);
        let mut proposed = Files::from([(
            "web/package.json".into(),
            r#"{"dependencies":{"one":"1.2.0","two":"1.2.0"}}"#.into(),
        )]);
        let verified = validate(&group, &files, &proposed, &rev, &rev)?;
        assert_eq!(verified.files(), &proposed);
        assert_eq!(verified.revision(), rev);
        assert!(validate(&group, &files, &proposed, &rev, &"b".repeat(40)).is_err());
        assert!(validate(&group, &files, &proposed, "", "").is_err());
        proposed.insert("extra".into(), String::new());
        assert!(validate(&group, &files, &proposed, &rev, &rev).is_err());
        proposed.remove("extra");
        proposed.insert(
            "web/package.json".into(),
            files["web/package.json"].replace("1.0.0", "1.2.0"),
        );
        assert!(validate(&group, &files, &proposed, &rev, &rev).is_err());
        Ok(())
    }

    #[test]
    fn rejects_ambiguous_and_unsafe_plans() -> Result<(), String> {
        let (mut group, files) = fixture()?;
        group.updates.push(group.updates[0].clone());
        assert!(reconstruct(&group, &files).is_err());
        group.updates.truncate(1);
        for path in [
            ".git/package.json",
            "../package.json",
            "a/.GIT/package.json",
        ] {
            group.updates[0].dep.file = path.into();
            let snapshot = Files::from([(path.into(), files["web/package.json"].clone())]);
            assert!(reconstruct(&group, &snapshot).is_err());
        }
        Ok(())
    }
}
