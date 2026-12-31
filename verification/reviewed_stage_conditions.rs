//! Direct bounded controls for the extracted production reviewed pair checks.
//! Does not model Git-created oid content, blob provenance or read/write authority.
#![forbid(unsafe_code)]

#[path = "../src/git/reviewed_stage/condition.rs"]
mod condition;

use condition::{
    exact_paths, expected_paths, identity_byte_allowed, valid_identity, valid_identity_widths,
    valid_mode_status, valid_modification_header,
};
use std::collections::{BTreeMap, BTreeSet};

const ID40: &str = "1111111111111111111111111111111111111111";
const ID64: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
const ZERO40: &str = "0000000000000000000000000000000000000000";
const ZERO64: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const UPPER40: &str = "A111111111111111111111111111111111111111";
const NONHEX40: &str = "g111111111111111111111111111111111111111";
const UNICODE40: &str = "é11111111111111111111111111111111111111";
const IDS: [(&str, Option<usize>); 10] = [
    (ID40, Some(40)),
    (ID64, Some(64)),
    (ZERO40, None),
    (ZERO64, None),
    (UPPER40, None),
    (NONHEX40, None),
    (UNICODE40, None),
    ("", None),
    ("1234", None),
    ("11111111111111111111111111111111111111111", None),
];

fn identity_representatives(a: usize, b: usize, c: usize) {
    let (base, base_width) = IDS[a];
    let (tree, tree_width) = IDS[b];
    let (commit, commit_width) = IDS[c];
    assert_eq!(
        valid_identity(base, tree, commit),
        base_width.is_some() && base_width == tree_width && base_width == commit_width
    );
}

fn identity_one_ascii(
    width64: bool,
    member: usize,
    position: usize,
    ascii: u8,
    others_nonzero: bool,
) {
    let width = if width64 { 64 } else { 40 };
    assert!(member < 3 && position < width && ascii < 128);
    let baseline = [b'1'; 64];
    let mut varied = [if others_nonzero { b'1' } else { b'0' }; 64];
    varied[position] = ascii;
    let good = std::str::from_utf8(&baseline[..width]).unwrap();
    let candidate = std::str::from_utf8(&varied[..width]).unwrap();
    let mut ids = [good; 3];
    ids[member] = candidate;
    let valid_byte = matches!(ascii, b'0'..=b'9' | b'a'..=b'f');
    let expected = valid_byte && (others_nonzero || ascii != b'0');
    assert_eq!(valid_identity(ids[0], ids[1], ids[2]), expected);
}

fn check_expected(original_mask: u8, proposal_mask: u8, changed_mask: u8) {
    let mut originals = BTreeMap::new();
    let mut changes = BTreeMap::new();
    const PATHS: [&str; 3] = ["a", "b", "c"];
    for (i, path) in PATHS.into_iter().enumerate() {
        let bit = 1u8 << i;
        if original_mask & bit != 0 {
            originals.insert(path.to_owned(), "x".to_owned());
        }
        if proposal_mask & bit != 0 {
            changes.insert(
                path.to_owned(),
                if changed_mask & bit != 0 { "y" } else { "x" }.to_owned(),
            );
        }
    }
    let proposals = proposal_mask & 7;
    let wanted = proposals & changed_mask;
    let valid =
        proposals.count_ones() == 2 && proposals & original_mask == proposals && wanted != 0;
    let observed = expected_paths(&originals, &changes);
    assert_eq!(observed.is_some(), valid);
    if let Some(found) = observed {
        assert_eq!(found.len(), wanted.count_ones() as usize);
        for (i, path) in PATHS.into_iter().enumerate() {
            assert_eq!(found.contains(path), wanted & (1u8 << i) != 0);
        }
    }
}

// Raw Git fields are projected to canonical modified path sets; the two
// old/new oid fields are deliberately *not* an oid authentication test.
const RAWS: [(&[u8], Option<u8>); 22] = [
    (b":100644 100644 old new M\0a\0", Some(1)),
    (b":100755 100755 old new M\0b\0", Some(2)),
    (
        b":100644 100644 old new M\0a\0:100755 100755 old new M\0b\0",
        Some(3),
    ),
    (
        b":100755 100755 old new M\0b\0:100644 100644 old new M\0a\0",
        Some(3),
    ),
    (b":100644 100644   M\0a\0", Some(1)), // oid content is Git's trust boundary
    (b":100644 100755 old new M\0a\0", None),
    (b":120000 120000 old new M\0a\0", None),
    (b":100644 100644 old new A\0a\0", None),
    (b":100644 100644 old new D\0a\0", None),
    (b":100644 100644 old new R100\0a\0b\0", None),
    (b":100644 100644 old new M\0c\0", None),
    (
        b":100644 100644 old new M\0a\0:100644 100644 old new M\0a\0",
        None,
    ),
    (
        b":100644 100644 old new M\0a\0:100644 100644 old new M\0b\0:100644 100644 old new M\0c\0",
        None,
    ),
    (b":100644 100644 old new M\0a", None),
    (b":100644 100644 old new M\0", None),
    (b":100644 100644 old new M extra\0a\0", None),
    (b":100644 100644 old M\0a\0", None),
    (b"100644 100644 old new M\0a\0", None),
    (b":100644 100644 old new M\0\xff\0", None),
    (b":100644 100644 old new M\0a\0\0", None),
    (b"\0", None),
    (b"", None),
];

fn check_exact_raw(index: usize, expected_mask: u8) {
    let (raw, valid_set) = RAWS[index];
    let mask = expected_mask & 3;
    let mut expected = BTreeSet::new();
    if mask & 1 != 0 {
        expected.insert("a");
    }
    if mask & 2 != 0 {
        expected.insert("b");
    }
    assert_eq!(exact_paths(raw, &expected), valid_set == Some(mask));
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(80)]
fn reviewed_stage_identity_representatives() {
    identity_representatives(
        usize::from(kani::any::<u8>() % 10),
        usize::from(kani::any::<u8>() % 10),
        usize::from(kani::any::<u8>() % 10),
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(80)]
fn reviewed_stage_identity_single_ascii() {
    let width64 = kani::any();
    let width = if width64 { 64 } else { 40 };
    identity_one_ascii(
        width64,
        usize::from(kani::any::<u8>() % 3),
        usize::from(kani::any::<u8>()) % width,
        kani::any::<u8>() & 127,
        kani::any(),
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(32)]
fn reviewed_stage_expected_paths() {
    check_expected(
        kani::any::<u8>() & 7,
        kani::any::<u8>() & 7,
        kani::any::<u8>() & 7,
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(128)]
fn reviewed_stage_exact_raw() {
    check_exact_raw(usize::from(kani::any::<u8>() % 22), kani::any::<u8>() & 3);
}

#[test]
fn concrete_reviewed_stage_identity() {
    for a in 0..IDS.len() {
        for b in 0..IDS.len() {
            for c in 0..IDS.len() {
                identity_representatives(a, b, c);
            }
        }
    }
    for width64 in [false, true] {
        for member in 0..3 {
            for position in 0..if width64 { 64 } else { 40 } {
                for ascii in 0..128u8 {
                    for others_nonzero in [true, false] {
                        identity_one_ascii(width64, member, position, ascii, others_nonzero);
                    }
                }
            }
        }
    }
}

#[test]
fn concrete_reviewed_stage_roster_and_raw() {
    for originals in 0..8u8 {
        for proposed in 0..8u8 {
            for changed in 0..8u8 {
                check_expected(originals, proposed, changed);
            }
        }
    }
    for raw in 0..RAWS.len() {
        for mask in 0..4u8 {
            check_exact_raw(raw, mask);
        }
    }
}

// Full domain primitive checks from the production delegates, not a
// claim that arbitrary variable-length identity/roster loops are proved.
fn check_widths_and_byte(base: usize, tree: usize, commit: usize, byte: u8) {
    let expected =
        (base == 40 && tree == 40 && commit == 40) || (base == 64 && tree == 64 && commit == 64);
    assert_eq!(valid_identity_widths(base, tree, commit), expected);
    assert_eq!(
        identity_byte_allowed(byte),
        matches!(byte,b'0'..=b'9'|b'a'..=b'f')
    );
}

const MODES: [&str; 9] = [
    "100644", "100755", "120000", "040000", "160000", "100600", "", "100644 ", "10064X",
];
const STATUSES: [&str; 7] = ["M", "A", "D", "R100", "T", "M ", ""];
const HEADERS: [(&str, bool); 15] = [
    (":100644 100644 old new M", true),
    (":100755 100755 old new M", true),
    (":100644 100644   M", true), // oid text fields remain Git trust
    (":100644 100755 old new M", false),
    (":120000 120000 old new M", false),
    (":100644 100644 old new A", false),
    (":100644 100644 old new D", false),
    (":100644 100644 old new R100", false),
    (":100644 100644 old new M extra", false),
    (":100644 100644 old M", false),
    ("100644 100644 old new M", false),
    (":100644 100644 old new M ", false),
    (":100644 100644 old new ", false),
    ("", false),
    (":", false),
];
fn check_mode_status(old: usize, new: usize, status: usize) {
    let expected = old == new && (new == 0 || new == 1) && status == 0;
    assert_eq!(
        valid_mode_status(MODES[old], MODES[new], STATUSES[status]),
        expected
    );
}
fn check_header(index: usize) {
    let (header, expected) = HEADERS[index];
    assert_eq!(valid_modification_header(header), expected);
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn reviewed_stage_widths_and_ascii_byte() {
    check_widths_and_byte(kani::any(), kani::any(), kani::any(), kani::any());
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(16)]
fn reviewed_stage_mode_status() {
    check_mode_status(
        usize::from(kani::any::<u8>() % 9),
        usize::from(kani::any::<u8>() % 9),
        usize::from(kani::any::<u8>() % 7),
    );
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(64)]
fn reviewed_stage_modification_header() {
    check_header(usize::from(kani::any::<u8>() % 15));
}
#[test]
fn concrete_reviewed_stage_primitives() {
    for a in [0, 39, 40, 41, 63, 64, 65, usize::MAX] {
        for b in [0, 39, 40, 41, 63, 64, 65, usize::MAX] {
            for c in [0, 39, 40, 41, 63, 64, 65, usize::MAX] {
                for byte in 0..=u8::MAX {
                    check_widths_and_byte(a, b, c, byte);
                }
            }
        }
    }
    for old in 0..MODES.len() {
        for new in 0..MODES.len() {
            for status in 0..STATUSES.len() {
                check_mode_status(old, new, status);
            }
        }
    }
    for header in 0..HEADERS.len() {
        check_header(header);
    }
}
