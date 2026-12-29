// Appended to the production scheduler in a temporary crate. Start from
// two valid reservations and admit the third through the real FIFO.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn held_triple_restoration() {
    let order: u8 = kani::any();
    kani::assume(order < 6);
    check_held_triple(order);
}

fn check_held_triple(order: u8) {
    let mut queue = Scheduler::new(NonZeroU64::new(6).unwrap());
    queue.available.store(3, Ordering::Relaxed);
    let first = Permit {
        available: Arc::clone(&queue.available),
        reserved: 1,
    };
    let second = Permit {
        available: Arc::clone(&queue.available),
        reserved: 2,
    };
    queue.enqueue((), NonZeroU64::new(3).unwrap()).unwrap();
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), 3);
    let (_, third) = queue.dispatch().unwrap();
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.available(), 0);
    let (early, middle, late, refund, remaining) = match order {
        0 => (first, second, third, 1, 3),
        1 => (first, third, second, 1, 2),
        2 => (second, first, third, 2, 3),
        3 => (second, third, first, 2, 1),
        4 => (third, first, second, 3, 2),
        5 => (third, second, first, 3, 1),
        _ => unreachable!(),
    };
    drop(early);
    assert_eq!(queue.available(), refund);
    drop(middle);
    assert_eq!(queue.available(), 6 - remaining);
    drop(late);
    assert_eq!(queue.available(), 6);
}

#[test]
fn all_held_triple_orders() {
    for order in 0..6 {
        check_held_triple(order);
    }
}
