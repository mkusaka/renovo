// Appended to the production scheduler in a disposable verification crate.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn refund_before_debit() {
    let capacity: u64 = kani::any();
    let held: u64 = kani::any();
    let refund: u64 = kani::any();
    let amount: u64 = kani::any();
    kani::assume(held < capacity && refund > 0 && refund < capacity - held);
    kani::assume(amount > 0 && amount <= capacity - held - refund);
    check_overlap(capacity, held, refund, amount);
}

fn check_overlap(capacity: u64, held: u64, refund: u64, amount: u64) {
    let mut scheduler = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    scheduler
        .available
        .store(capacity - held - refund, Ordering::Relaxed);
    let returning = Permit {
        available: Arc::clone(&scheduler.available),
        reserved: refund,
    };
    scheduler
        .enqueue((), NonZeroU64::new(amount).unwrap())
        .unwrap();
    let mut returned = false;
    let (_, next) = scheduler
        .dispatch_inner(|| {
            drop(returning);
            returned = true;
        })
        .unwrap();
    assert!(returned);
    assert_eq!(scheduler.pending(), 0);
    assert_eq!(scheduler.available(), capacity - held - amount);
    drop(next);
    assert_eq!(scheduler.available(), capacity - held);
}

#[test]
fn overlap_with_held_balance() {
    check_overlap(2, 0, 1, 1);
    check_overlap(u64::MAX, u64::MAX - 2, 1, 1);
    check_overlap(u64::MAX, 0, u64::MAX - 1, 1);
    check_overlap(u64::MAX, 0, 1, u64::MAX - 1);
}
