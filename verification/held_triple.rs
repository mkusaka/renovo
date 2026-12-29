// Appended to the production scheduler in a temporary crate. Start from
// two valid reservations and admit the third through the real FIFO.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn held_triple_restoration() {
    let order: u8 = kani::any();
    kani::assume(order < 6);
    let capacity = kani::any::<u64>();
    let a = kani::any::<u64>();
    let b = kani::any::<u64>();
    let c = kani::any::<u64>();
    kani::assume(a > 0 && a < capacity);
    kani::assume(b > 0 && b < capacity - a);
    kani::assume(c > 0 && c <= capacity - a - b);
    check_held_triple(order, capacity, a, b, c);
}

fn check_held_triple(order: u8, capacity: u64, a: u64, b: u64, c: u64) {
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    let free = capacity - a - b;
    queue.available.store(free, Ordering::Relaxed);
    let first = Permit {
        available: Arc::clone(&queue.available),
        reserved: a,
    };
    let second = Permit {
        available: Arc::clone(&queue.available),
        reserved: b,
    };
    queue.enqueue((), NonZeroU64::new(c).unwrap()).unwrap();
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), free);
    let (_, third) = queue.dispatch().unwrap();
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.available(), free - c);
    let (early, middle, late, refund, remaining) = match order {
        0 => (first, second, third, a, c),
        1 => (first, third, second, a, b),
        2 => (second, first, third, b, c),
        3 => (second, third, first, b, a),
        4 => (third, first, second, c, b),
        5 => (third, second, first, c, a),
        _ => unreachable!(),
    };
    drop(early);
    assert_eq!(queue.available(), free - c + refund);
    drop(middle);
    assert_eq!(queue.available(), capacity - remaining);
    drop(late);
    assert_eq!(queue.available(), capacity);
}

#[test]
fn all_held_triple_orders() {
    for order in 0..6 {
        for capacity in 3..=12 {
            for a in 1..capacity - 1 {
                for b in 1..capacity - a {
                    for c in 1..=capacity - a - b {
                        check_held_triple(order, capacity, a, b, c);
                    }
                }
            }
        }
        check_held_triple(order, u64::MAX, 1, u64::MAX - 2, 1);
        check_held_triple(order, u64::MAX, 1, 1, 1);
    }
}
