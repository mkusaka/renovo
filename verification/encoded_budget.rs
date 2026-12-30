#![forbid(unsafe_code)]
#[path = "../src/lockfile/batch/encoded.rs"]
mod encoded;

// Start after any prefix. Check two chunks, including retry after refusal.
fn check(limit: usize, prior: usize, first: usize, second: usize) {
    assert!(prior <= limit);
    let mut budget = encoded::Budget(limit - prior);
    let mut used = prior as u128;
    for size in [first, second] {
        let total = used + size as u128;
        if total <= limit as u128 {
            assert_eq!(budget.charge(size), Some(size));
            used = total;
        } else {
            assert_eq!(budget.charge(size), None);
        }
        assert_eq!(used + budget.0 as u128, limit as u128);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(3)]
fn encoded_budget() {
    let limit: usize = kani::any();
    let prior: usize = kani::any();
    kani::assume(prior <= limit);
    check(limit, prior, kani::any(), kani::any());
}

#[test]
fn include_machine_word_extremes() {
    let sizes = [0, 1, 2, 3, 1 << 24, 1 << 25, usize::MAX - 1, usize::MAX];
    for limit in sizes {
        for prior in sizes.into_iter().filter(|&n| n <= limit) {
            for first in sizes {
                for second in sizes {
                    check(limit, prior, first, second);
                }
            }
        }
    }
}
