//! Fixed UTC Node LTS schedule from the pinned upstream source. No host clock.
pub(crate) fn lts_start(major: u64) -> Option<u64> {
    Some(match major {
        4 => 1_444_608_000,
        6 => 1_476_748_800,
        8 => 1_509_408_000,
        10 => 1_540_857_600,
        12 => 1_571_616_000,
        14 => 1_603_756_800,
        16 => 1_635_206_400,
        18 => 1_666_656_000,
        20 => 1_698_105_600,
        22 => 1_730_160_000,
        24 => 1_761_609_600,
        26 => 1_793_145_600,
        27 => 1_823_990_400,
        _ => return None,
    })
}

pub(crate) fn stable_major(major: u64, now: u64) -> bool {
    lts_start(major).is_some_and(|start| now > start)
}

/// The pinned Node filter considers prereleases or not-yet-LTS major
/// lines unstable. A present stable current only advances to stable
/// releases. An absent or unstable current still permits unstable
/// releases in its own major (`allowUnstableMajorUpgrades`).
pub(crate) fn candidate_allowed(
    current_major: u64,
    current_present: bool,
    current_prerelease: bool,
    next_major: u64,
    next_prerelease: bool,
    ignore_unstable: bool,
    now: u64,
) -> bool {
    if !ignore_unstable {
        return true;
    }
    let current_stable = !current_prerelease && stable_major(current_major, now);
    let next_stable = !next_prerelease && stable_major(next_major, now);
    next_stable || (!(current_present && current_stable) && next_major == current_major)
}

#[cfg(test)]
mod tests {
    use super::{candidate_allowed, lts_start, stable_major};

    #[test]
    fn exact_lts_edges_and_current_presence() {
        let start = lts_start(26).unwrap();
        let next_start = lts_start(27).unwrap();
        assert!(!stable_major(26, start));
        assert!(stable_major(26, start + 1));
        assert!(!stable_major(27, next_start));
        assert!(stable_major(27, next_start + 1));
        assert!(!stable_major(28, u64::MAX));
        for present in [false, true] {
            assert!(candidate_allowed(26, present, false, 26, true, true, start));
            assert_eq!(
                candidate_allowed(26, present, false, 26, true, true, start + 1),
                !present
            );
            assert!(!candidate_allowed(
                26, present, false, 27, false, true, next_start
            ));
            assert!(candidate_allowed(
                26,
                present,
                false,
                27,
                false,
                true,
                next_start + 1
            ));
            assert!(candidate_allowed(
                26, present, false, 28, true, false, start
            ));
        }
    }
}
