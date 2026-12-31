//! Read-only local reviewed pair inspection. No GitHub approval, token,
//! remote calls, ref mutations or generic stage-policy exceptions.
use crate::lockfile::{
    go_sums::leaf::GoLeafProposal,
    nuget::{LeafProposal, graph::GraphProposal},
    pip::LegacyProposal,
    terraform::MirrorProposal,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

type Files = BTreeMap<String, String>;
const BAD: &str = "reviewed local candidate mismatch";

/// Only a sealed independently verified receipt can select the typed
/// local inspection. This enum is private to the Git implementation.
pub(super) enum Pair<'a> {
    Nuget(&'a LeafProposal),
    NugetGraph(&'a GraphProposal),
    Go(&'a GoLeafProposal),
    TerraformMirror(&'a MirrorProposal),
}

impl Pair<'_> {
    fn checked_inputs(&self, base: &str) -> Result<(&Files, &Files), String> {
        match self {
            Pair::Nuget(proposal) => {
                super::nuget_leaf::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::NugetGraph(proposal) => {
                super::nuget_leaf::check_graph(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::Go(proposal) => {
                super::go_leaf::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
            Pair::TerraformMirror(proposal) => {
                super::terraform_mirror::check(base, proposal)?;
                Ok((proposal.originals(), proposal.changes()))
            }
        }
    }
}

fn valid_identity(base: &str, tree: &str, commit: &str) -> bool {
    matches!(base.len(), 40 | 64)
        && [base, tree, commit].iter().all(|id| {
            id.len() == base.len()
                && id.bytes().any(|b| b != b'0')
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
}

fn expected_paths<'a>(originals: &Files, changes: &'a Files) -> Option<BTreeSet<&'a str>> {
    // The proposal contains exactly the manifest and lock. The original
    // NuGet scope can additionally include reviewed unchanged MSBuild props.
    if changes.len() != 2 {
        return None;
    }
    let mut result = BTreeSet::new();
    for (path, candidate) in changes {
        if originals.get(path)? != candidate {
            result.insert(path.as_str());
        }
    }
    // The Go target's checksum pair may already be recorded exactly, so
    // one valid candidate can modify only its manifest. Both candidate
    // blobs (including the unchanged sum) must still be inspected.
    (!result.is_empty()).then_some(result)
}

fn exact_paths(raw: &[u8], expected: &BTreeSet<&str>) -> bool {
    let Some(text) = std::str::from_utf8(raw)
        .ok()
        .and_then(|v| v.strip_suffix('\0'))
    else {
        return false;
    };
    let mut fields = text.split('\0');
    let mut actual = BTreeSet::new();
    while let Some(header) = fields.next() {
        let Some(header) = header.strip_prefix(':') else {
            return false;
        };
        let mut parts = header.split(' ');
        let (Some(old), Some(mode @ ("100644" | "100755")), Some(_), Some(_), Some("M"), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return false;
        };
        let Some(path) = fields.next() else {
            return false;
        };
        if old != mode || !expected.contains(path) || !actual.insert(path) {
            return false;
        }
    }
    &actual == expected
}

fn exact_live(
    index: &Path,
    base: &str,
    commit: &str,
    branch: &str,
    recovery: &str,
) -> Result<(), String> {
    if super::oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base
        || super::candidate_tip(index, branch, recovery)?.as_deref() != Some(commit)
    {
        return Err(BAD.into());
    }
    Ok(())
}

fn checked_pair_bytes(
    index: &Path,
    base: &str,
    commit: &str,
    originals: &Files,
    changes: &Files,
) -> Result<usize, String> {
    let expected = expected_paths(originals, changes).ok_or(BAD)?;
    if !exact_paths(&super::staged_diff(index, base, commit)?, &expected) {
        return Err(BAD.into());
    }
    let paths = changes.keys().cloned().collect::<Vec<_>>();
    let observed = super::read_blobs(index, commit, &paths, 8 * 1024 * 1024)?;
    if &observed != changes {
        return Err(BAD.into());
    }
    Ok(expected.len())
}

/// The explicit local Go recovery also consumes the same sealed receipt
/// and checks the exact expected modified set, including the case where
/// the fully verified target sum already existed. The caller checks the
/// committed roster and active recovery identity before the CAS.
pub(super) fn check_go_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &GoLeafProposal,
) -> Result<(), String> {
    checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )
    .map(|_| ())
}

/// Explicit graph-preserving recovery requires a separate sealed graph
/// proposal. The caller checks the closed committed roster and recovery
/// identity before the CAS; the candidate must change precisely both files.
pub(super) fn check_graph_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &GraphProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// The legacy hashed requirements receipt changes exactly one file.
/// The caller independently binds the exact original committed blob.
pub(super) fn check_pip_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &LegacyProposal,
) -> Result<(), String> {
    let (path, candidate) = proposal.changes().first_key_value().ok_or(BAD)?;
    if proposal.originals().len() != 1
        || proposal.changes().len() != 1
        || proposal
            .originals()
            .get(path)
            .is_none_or(|source| source == candidate)
        || !exact_paths(
            &super::staged_diff(index, base, commit)?,
            &BTreeSet::from([path.as_str()]),
        )
        || &super::read_blobs(index, commit, std::slice::from_ref(path), 8 * 1024 * 1024)?
            != proposal.changes()
    {
        return Err(BAD.into());
    }
    Ok(())
}

/// Read-only legacy one-file receipt observation. This does not evaluate
/// the package graph, broad repository config, or grant remote authority.
pub(super) fn check_pip_stage(
    base: &str,
    tree: &str,
    commit: &str,
    proposal: &LegacyProposal,
) -> Result<(), String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    super::pip_hashes::check_legacy(base, proposal)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    check_pip_candidate(&index, base, commit, proposal)?;
    exact_live(&index, base, commit, &branch, &recovery)
}

/// Explicit provider mirror recovery reuses the exact changed pair
/// checker after the full same sealed original mirror roster is bound.
pub(super) fn check_terraform_mirror_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &MirrorProposal,
) -> Result<(), String> {
    let changed = checked_pair_bytes(
        index,
        base,
        commit,
        proposal.originals(),
        proposal.changes(),
    )?;
    (changed == 2).then_some(()).ok_or_else(|| BAD.into())
}

/// Compare an exact live immutable pair against a sealed receipt. The
/// read-only result is not an authorization token or a ref/state lease.
/// A future actual publishing operation needs to redo every check within
/// its own separately authenticated authority.
pub(super) fn check(base: &str, tree: &str, commit: &str, pair: Pair<'_>) -> Result<usize, String> {
    if !valid_identity(base, tree, commit) {
        return Err(BAD.into());
    }
    let (originals, changes) = pair.checked_inputs(base)?;
    let dir = tempfile::tempdir().map_err(|_| "private index unavailable")?;
    let index = dir.path().join("index");
    let branch = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    exact_live(&index, base, commit, &branch, &recovery)?;
    if super::git(
        &index,
        &["show", "--no-patch", "--format=%T %P", commit],
        b"",
    )?
    .trim_ascii()
        != format!("{tree} {base}").as_bytes()
    {
        return Err(BAD.into());
    }
    let changed = checked_pair_bytes(&index, base, commit, originals, changes)?;
    exact_live(&index, base, commit, &branch, &recovery)?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_changed_pair_refuses_extra_paths_and_keeps_unchanged_sum_binding() {
        let originals = Files::from([
            ("go.mod".into(), "old manifest".into()),
            ("go.sum".into(), "old sum".into()),
            ("other".into(), "unchanged".into()),
        ]);
        let manifest_only = Files::from([
            ("go.mod".into(), "new manifest".into()),
            ("go.sum".into(), "old sum".into()),
        ]);
        let both = Files::from([
            ("go.mod".into(), "new manifest".into()),
            ("go.sum".into(), "new sum".into()),
        ]);
        let one = expected_paths(&originals, &manifest_only).unwrap();
        let two = expected_paths(&originals, &both).unwrap();
        let good = b":100644 100644 old new M\0go.mod\0";
        let complete = b":100644 100644 old new M\0go.mod\0:100755 100755 old new M\0go.sum\0";
        assert!(exact_paths(good, &one));
        assert!(exact_paths(complete, &two));
        assert!(!exact_paths(good, &two));
        assert!(!exact_paths(complete, &one));
        for raw in [
            &b":100644 100755 old new M\0go.mod\0"[..],
            &b":100644 100644 old new A\0go.mod\0"[..],
            &b":100644 100644 old new M\0go.mod\0:100644 100644 old new M\0other\0"[..],
            &b":100644 100644 old new M\0go.mod\0:100644 100644 old new M\0go.mod\0"[..],
            &b":100644 100644 old new M\0go.mod"[..],
        ] {
            assert!(!exact_paths(raw, &one));
        }
        let missing = Files::from([
            ("go.mod".into(), "new manifest".into()),
            ("missing".into(), "new".into()),
        ]);
        assert!(expected_paths(&originals, &missing).is_none());
        let unchanged = Files::from([
            ("go.mod".into(), "old manifest".into()),
            ("go.sum".into(), "old sum".into()),
        ]);
        assert!(expected_paths(&originals, &unchanged).is_none());
    }
}
