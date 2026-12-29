// One arbitrary transition. Unaffected live permits are represented by their sum.
// The standalone copy uses the production dispatch and Permit destructor.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn reservation_conservation() {
    let capacity: u64 = kani::any();
    let outstanding: u64 = kani::any();
    let amount: u64 = kani::any();
    let release: bool = kani::any();
    kani::assume(capacity > 0 && outstanding <= capacity && amount > 0);
    kani::assume(!release || amount <= outstanding);
    conservation_step(capacity, outstanding, amount, release);
}

fn conservation_step(capacity: u64, outstanding: u64, amount: u64, release: bool) {
    let mut state = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    let free = capacity - outstanding;
    state.available.store(free, Ordering::Relaxed);
    if release {
        let selected = Permit {
            available: Arc::clone(&state.available),
            reserved: amount,
        };
        drop(selected);
        assert_eq!(state.available(), capacity - (outstanding - amount));
        return;
    }
    let accepted = state.enqueue((), NonZeroU64::new(amount).unwrap());
    assert_eq!(accepted.is_ok(), amount <= capacity);
    let dispatched = state.dispatch();
    assert_eq!(dispatched.is_some(), amount <= free);
    if let Some((_, permit)) = dispatched {
        assert_eq!(state.available(), capacity - (outstanding + amount));
        assert_eq!(permit.reserved, amount);
        assert!(Arc::ptr_eq(&permit.available, &state.available));
        assert_eq!(state.pending(), 0);
        drop(permit);
    } else {
        assert_eq!(state.pending(), usize::from(amount <= capacity));
    }
    assert_eq!(state.available(), free);
}

#[test]
fn conservation_small_states_and_limits() {
    for capacity in 1..=32 {
        for held in 0..=capacity {
            for amount in 1..=capacity + 1 {
                conservation_step(capacity, held, amount, false);
                if amount <= held {
                    conservation_step(capacity, held, amount, true);
                }
            }
        }
    }
    conservation_step(u64::MAX, 0, u64::MAX, false);
    conservation_step(u64::MAX, u64::MAX, u64::MAX, true);
    conservation_step(u64::MAX, 1, u64::MAX, false);
}
