//! Standalone Kani target. Use the production queue and destructor.
#![forbid(unsafe_code)]

#[path = "../src/budget.rs"]
mod budget;

use budget::Scheduler;
use std::num::NonZeroU64;

#[kani::proof]
#[kani::unwind(8)]
fn permit_restoration() {
    let capacity: u64 = kani::any();
    kani::assume(capacity != 0);
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    let amount = u64::from(kani::any::<u16>());
    let Some(bytes) = NonZeroU64::new(amount) else {
        assert_eq!(queue.available(), capacity);
        assert_eq!(queue.pending(), 0);
        return;
    };
    let accepted = queue.enqueue(0_u8, bytes).is_ok();
    assert_eq!(accepted, amount <= capacity);
    assert_eq!(queue.available(), capacity);
    if accepted {
        let (_, first) = queue.dispatch().unwrap();
        assert_eq!(queue.available(), capacity - amount);
        let second_amount = u64::from(kani::any::<u16>());
        if let Some(second_bytes) = NonZeroU64::new(second_amount) {
            let queued = queue.enqueue(1, second_bytes).is_ok();
            assert_eq!(queued, second_amount <= capacity);
            let second = queue.dispatch();
            assert_eq!(second.is_some(), second_amount <= capacity - amount);
            if let Some((_, permit)) = second {
                assert_eq!(queue.available(), capacity - amount - second_amount);
                if kani::any::<bool>() {
                    drop(first);
                    assert_eq!(queue.available(), capacity - second_amount);
                    drop(permit);
                } else {
                    drop(permit);
                    assert_eq!(queue.available(), capacity - amount);
                    drop(first);
                }
                assert_eq!(queue.available(), capacity);
                assert_eq!(queue.pending(), 0);
                return;
            }
            assert_eq!(queue.pending(), usize::from(queued));
            queue.cancel_pending(|_| true);
            assert_eq!(queue.available(), capacity - amount);
        }
        drop(first);
    }
    assert_eq!(queue.available(), capacity);
    assert_eq!(queue.pending(), 0);
}
