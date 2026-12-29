// Concrete cross-check for the three symbolic handoffs and the unsplit
// production path. Append this to the four fragments listed in README.md.
#[test]
fn full_width_retries_cross_numeric_boundaries() {
    let mut checked = 0;
    for capacity in [
        2,
        3,
        8,
        65_535,
        65_536,
        1 << 32,
        (1 << 63) - 1,
        1 << 63,
        (1 << 63) + 1,
        u64::MAX - 1,
    ] {
        for held in [1, capacity / 2, capacity - 1] {
            let available = capacity - held;
            for refund in [1, available.div_ceil(2), available] {
                let free = available - refund;
                for request in [free + 1, free + refund.div_ceil(2), available] {
                    check_start(capacity, held, refund, request);
                    check_release(capacity, held, refund, request);
                    for new_first in [false, true] {
                        check_finish(capacity, held, request, new_first);
                        check_retry(capacity, held, refund, request, new_first);
                        checked += 1;
                    }
                }
            }
        }
    }
    // Some endpoints coincide for small capacities.
    assert_eq!(checked, 540);
}
