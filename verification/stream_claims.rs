#![forbid(unsafe_code)]
#[path = "../src/sandbox/supervisor/unix/output.rs"]
mod output;
use output::claim;
use std::sync::atomic::{AtomicUsize, Ordering};

// Two concurrent reads can linearize in either order. The second request
// can already be in flight even if the first one triggers cancellation.
#[kani::proof]
#[kani::unwind(3)]
fn stream_claims() {
    let capacity: usize = kani::any();
    // Inductive hypothesis: an arbitrary valid prefix has already charged
    // exactly stream_a + stream_b bytes, with no wrap in the combined total.
    let stream_a: usize = kani::any();
    let stream_b: usize = kani::any();
    let prior = stream_a as u128 + stream_b as u128;
    kani::assume(prior <= capacity as u128);
    let free = capacity - prior as usize;
    let first: usize = kani::any();
    let second: usize = kani::any();
    let counter = AtomicUsize::new(free);
    let took_first = claim(&counter, first);
    assert_eq!(took_first, first <= free);
    let used = if took_first { first } else { 0 };
    assert_eq!(counter.load(Ordering::Relaxed), free - used);
    let took_second = claim(&counter, second);
    let sum = prior + used as u128 + second as u128;
    assert_eq!(took_second, sum <= capacity as u128);
    let charged = if took_second {
        sum
    } else {
        prior + used as u128
    };
    assert_eq!(
        counter.load(Ordering::Relaxed) as u128 + charged,
        capacity as u128
    );
}
