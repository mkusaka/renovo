//! Standalone check over the production, dependency-free merge intent fold.
#![forbid(unsafe_code)]

#[path = "../src/reconcile/lifecycle/merge_intent/condition.rs"]
mod condition;

use condition::{Flags, Summary};

fn check_flags(members: &[Flags], trusted: bool) {
    let expected = members.first().map(|first| {
        if members.iter().any(|member| !member.automerge) {
            Summary::MemberOptOut
        } else if members
            .iter()
            .any(|member| !member.pr || member.platform != first.platform)
        {
            Summary::UnsupportedMode
        } else if !trusted {
            Summary::DisabledByTrustedPolicy {
                platform: first.platform,
            }
        } else {
            Summary::Requested {
                platform: first.platform,
            }
        }
    });
    let actual = condition::summarize(members.iter().copied(), trusted);
    assert_eq!(actual, expected);
    // All members must agree to choose a platform, so reversing the
    // group cannot grant a different intent or a different mode.
    assert_eq!(
        actual,
        condition::summarize(members.iter().rev().copied(), trusted)
    );
    let restricted = condition::summarize(members.iter().copied(), false);
    assert!(!matches!(restricted, Some(Summary::Requested { .. })));
    if let Some(Summary::Requested { platform }) = actual {
        assert_eq!(
            restricted,
            Some(Summary::DisabledByTrustedPolicy { platform })
        );
    }
}

#[cfg(kani)]
fn symbolic_flag() -> Flags {
    Flags {
        automerge: kani::any(),
        platform: kani::any(),
        pr: kani::any(),
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(5)]
fn merge_intent_members() {
    let members = [
        symbolic_flag(),
        symbolic_flag(),
        symbolic_flag(),
        symbolic_flag(),
    ];
    let count: u8 = kani::any();
    kani::assume(count <= 4);
    check_flags(&members[..usize::from(count)], kani::any());
}

#[test]
fn concrete_merge_intent_members() {
    for mask in 0_u16..1 << 12 {
        let members: [Flags; 4] = std::array::from_fn(|index| {
            let bits = mask >> (index * 3);
            Flags {
                automerge: bits & 1 != 0,
                platform: bits & 2 != 0,
                pr: bits & 4 != 0,
            }
        });
        for count in 0..=members.len() {
            for trusted in [false, true] {
                check_flags(&members[..count], trusted);
            }
        }
    }
}
