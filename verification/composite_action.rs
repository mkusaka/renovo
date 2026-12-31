//! Direct source Action proposal priority, filtering and bounded bucket choice.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/action_stage/condition.rs"]
mod condition;

use condition::{
    MemberChoice, keep_selected_member, member_choice, pending_alternative, presentation_group,
    select_bucket,
};

fn check_member(
    ordinary: bool,
    digest: bool,
    any_ready: bool,
    pending: bool,
    selected_index: usize,
    index: usize,
    selected_pending: bool,
    grouped: bool,
    count: usize,
) {
    let observed = member_choice(ordinary, digest);
    let expected = match (ordinary, digest) {
        (true, _) => Some(MemberChoice::Ordinary),
        (false, true) => Some(MemberChoice::Digest),
        (false, false) => None,
    };
    assert_eq!(observed, expected);
    assert_eq!(observed.is_none(), !ordinary && !digest);
    assert_eq!(observed == Some(MemberChoice::Digest), !ordinary && digest);
    let kept = keep_selected_member(any_ready, pending);
    assert_eq!(kept, !(any_ready && pending));
    if ordinary && digest && pending && any_ready {
        assert_eq!(observed, Some(MemberChoice::Ordinary));
        assert!(!kept);
        // The initial selection is orthogonal to filtering: the pure
        // filter does not create a fallback digest when dropping it.
    }
    assert_eq!(
        pending_alternative(selected_index, selected_pending, index, pending),
        !selected_pending && index > selected_index && pending
    );
    assert!(!pending_alternative(index, false, index, true));
    assert!(!pending_alternative(0, true, usize::MAX, true));
    assert_eq!(presentation_group(grouped, count), grouped && count >= 2);
}

fn check_bucket(flags: [bool; 8], len: usize) {
    let pending = &flags[..len];
    let mut largest_ready = None;
    for (index, &flag) in pending.iter().enumerate() {
        if !flag {
            largest_ready = Some((index, false));
        }
    }
    let expected = if largest_ready.is_some() {
        largest_ready
    } else if len == 0 {
        None
    } else {
        Some((len - 1, true))
    };
    let observed = select_bucket(pending);
    assert!(match (observed, expected) {
        (None, None) => true,
        (Some((i, p)), Some((j, q))) => i == j && p == q,
        _ => false,
    });
    if let Some((i, p)) = observed {
        assert!(i < len);
        assert_eq!(p, pending[i]);
        if p {
            assert_eq!(i, len - 1);
            assert!(pending.iter().all(|x| *x));
        } else {
            assert!(pending[i + 1..].iter().all(|x| *x));
        }
    } else {
        assert_eq!(len, 0);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_action_member_conditions() {
    check_member(
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(12)]
fn composite_action_bucket_conditions() {
    check_bucket(kani::any(), usize::from(kani::any::<u8>() % 9));
}

#[test]
fn concrete_composite_action_conditions() {
    for mask in 0..64u8 {
        let bit = |index: u32| mask & (1u8 << index) != 0u8;
        for selected in [0, 1, 2, usize::MAX] {
            for index in [0, 1, 2, usize::MAX] {
                for count in [0, 1, 2, usize::MAX] {
                    check_member(
                        bit(0),
                        bit(1),
                        bit(2),
                        bit(3),
                        selected,
                        index,
                        bit(4),
                        bit(5),
                        count,
                    );
                }
            }
        }
    }
    for mask in 0..=255u8 {
        let flags = std::array::from_fn(|index| mask & (1u8 << index) != 0u8);
        for len in 0..=8 {
            check_bucket(flags, len);
        }
    }
}
