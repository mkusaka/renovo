//! Pure reviewed local identity, changed roster and raw modification checks.
//! No Git calls, receipt authority, ref operations or filesystem effects.
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;

/// Git object identities must all have the same valid algorithm width.
/// Checking all three before byte traversal preserves the former rule
/// while avoiding scanning input of a mismatched width.
pub(super) fn valid_identity_widths(base: usize, tree: usize, commit: usize) -> bool {
    matches!(base, 40 | 64) && tree == base && commit == base
}

/// Actual per-byte admission used by the production identity validator.
pub(super) fn identity_byte_allowed(byte: u8) -> bool {
    byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()
}

pub(super) fn valid_identity(base: &str, tree: &str, commit: &str) -> bool {
    valid_identity_widths(base.len(), tree.len(), commit.len())
        && [base, tree, commit]
            .iter()
            .all(|id| id.bytes().any(|byte| byte != b'0') && id.bytes().all(identity_byte_allowed))
}

pub(super) fn expected_paths<'a>(
    originals: &Files,
    changes: &'a Files,
) -> Option<BTreeSet<&'a str>> {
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

/// Same regular file mode and exactly the Git M status. The two raw oid
/// text fields are Git-produced evidence, not independently authenticated
/// by this parser.
pub(super) fn valid_mode_status(old: &str, mode: &str, status: &str) -> bool {
    matches!(mode, "100644" | "100755") && old == mode && status == "M"
}

pub(super) fn valid_modification_header(header: &str) -> bool {
    let Some(header) = header.strip_prefix(':') else {
        return false;
    };
    let mut parts = header.split(' ');
    let (Some(old), Some(mode), Some(_), Some(_), Some(status), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return false;
    };
    valid_mode_status(old, mode, status)
}

pub(super) fn exact_paths(raw: &[u8], expected: &BTreeSet<&str>) -> bool {
    let Some(text) = std::str::from_utf8(raw)
        .ok()
        .and_then(|v| v.strip_suffix('\0'))
    else {
        return false;
    };
    let mut fields = text.split('\0');
    let mut actual = BTreeSet::new();
    while let Some(header) = fields.next() {
        if !valid_modification_header(header) {
            return false;
        }
        let Some(path) = fields.next() else {
            return false;
        };
        if !expected.contains(path) || !actual.insert(path) {
            return false;
        }
    }
    &actual == expected
}
