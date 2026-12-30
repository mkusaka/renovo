// Concrete stress replay for the single owner and two independent refunders.
// Check the set of legal outcomes, never the timing of a particular worker.
#[test]
fn dispatch_during_independent_refunds_preserves_fifo_and_capacity() {
    use std::sync::mpsc::channel;
    use std::thread;

    let size = |n| NonZeroU64::new(n).unwrap();
    let (ack, done) = channel();
    let pool = [0, 1].map(|_| {
        let (tx, rx) = channel::<Permit>();
        let ack = ack.clone();
        let handle = thread::spawn(move || {
            for permit in rx {
                drop(permit);
                ack.send(()).unwrap();
            }
        });
        (tx, handle)
    });
    drop(ack);
    let mut multiple = 0;
    let mut waiting = 0;
    let mut immediate = 0;
    for capacity in [1, 7, 257, 1_u64 << 32, u64::MAX] {
        let mut queue = Scheduler::with_pending_capacity(size(capacity), 8);
        let mut pending = VecDeque::new();
        let mut live = Vec::<(u64, Permit)>::new();
        let mut seed = 0x67953c02e398a747_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for id in 0..2048_u64 {
            let cost = match next() % 6 {
                0 => capacity,
                1 => capacity.div_ceil(2),
                2 => capacity.saturating_add(1),
                3 => 1,
                _ => 1 + next() % capacity.div_ceil(4),
            };
            let result = queue.enqueue(id, size(cost));
            if cost > capacity {
                assert_eq!(result.unwrap_err().0, id);
            } else {
                result.unwrap();
                pending.push_back((id, cost));
            }
            if id % 7 == 0 {
                let slot = next() % 4;
                let mut seen = Vec::new();
                queue.cancel_pending(|&job| {
                    seen.push(job);
                    job % 4 == slot
                });
                assert!(seen.into_iter().eq(pending.iter().map(|&(job, _)| job)));
                pending.retain(|&(job, _)| job % 4 != slot);
            }
            let before = capacity - live.iter().map(|(cost, _)| cost).sum::<u64>();
            assert_eq!(queue.available(), before);
            let count = (next() % 3) as usize;
            let count = count.min(live.len());
            multiple += usize::from(count == 2);
            let mut after = before;
            for (worker, _) in &pool[..count] {
                let index = (next() % live.len() as u64) as usize;
                let (refund, permit) = live.swap_remove(index);
                after = after.checked_add(refund).unwrap();
                worker.send(permit).unwrap();
            }
            // Refunds only increase available capacity until this dispatch.
            // A refusal must be explainable at the start of the window.
            // A success must be feasible by the end of the window.
            let admitted = queue.dispatch();
            for _ in 0..count {
                done.recv().unwrap();
            }
            if let Some((job, permit)) = admitted {
                let (expected, bytes) = pending.pop_front().unwrap();
                assert_eq!(job, expected);
                after = after.checked_sub(bytes).unwrap();
                live.push((bytes, permit));
                immediate += 1;
            } else if let Some(&(_, cost)) = pending.front() {
                assert!(cost > before);
                waiting += 1;
            }
            assert_eq!(queue.available(), after);
            assert_eq!(queue.pending(), pending.len());
        }
        drop(live);
        for (id, _) in pending {
            let (job, permit) = queue.dispatch().unwrap();
            assert_eq!(job, id);
            drop(permit);
        }
        assert!(queue.dispatch().is_none());
        assert_eq!(queue.available(), capacity);
    }
    for (worker, handle) in pool {
        drop(worker);
        handle.join().unwrap();
    }
    assert!(multiple > 0 && waiting > 0 && immediate > 0);
}

// For each retained pair, refund a live permit at each possible callback.
// A heavy first survivor must continue to block a lighter second survivor.
#[test]
fn stable_pair_under_refund_during_cancellation() {
    let size = |value| NonZeroU64::new(value).unwrap();
    for first in 0..7 {
        for second in first + 1..8 {
            for refund_at in 0..8 {
                let mut queue = Scheduler::with_pending_capacity(size(10), 8);
                for (id, weight) in [(8, 4), (9, 2)] {
                    queue.enqueue(id, size(weight)).unwrap();
                }
                let (_, held) = queue.dispatch().unwrap();
                let mut refund = Some(queue.dispatch().unwrap().1);
                for id in 0..8 {
                    let weight = if id == first { 7 } else { 1 };
                    queue.enqueue(id, size(weight)).unwrap();
                }
                let mut visits = 0;
                queue.cancel_pending(|&id| {
                    assert_eq!(id, visits);
                    visits += 1;
                    if id == refund_at {
                        drop(refund.take().unwrap());
                    }
                    id != first && id != second
                });
                assert_eq!(visits, 8);
                assert_eq!(queue.available(), 6);
                assert!(queue.dispatch().is_none());
                assert_eq!(queue.pending(), 2);
                drop(held);
                let (a, heavy) = queue.dispatch().unwrap();
                let (b, light) = queue.dispatch().unwrap();
                assert_eq!((a, b), (first, second));
                assert_eq!(queue.pending(), 0);
                assert_eq!(queue.available(), 2);
                drop(light);
                assert_eq!(queue.available(), 3);
                drop(heavy);
                assert_eq!(queue.available(), 10);
            }
        }
    }
}

#[test]
fn successful_dispatch_bound_survives_new_arrivals_and_stable_cancellation() {
    let size = |n| NonZeroU64::new(n).unwrap();
    for ahead in 0..=8usize {
        for mask in 0..(1usize << ahead) {
            let mut queue = Scheduler::new(size(8));
            queue.enqueue(usize::MAX, size(1)).unwrap();
            let (_, mut outstanding) = queue.dispatch().unwrap();
            for id in 0..=ahead {
                queue.enqueue(id, size(8)).unwrap();
            }
            let mut sent = 0;
            let mut removed = 0;
            loop {
                queue.enqueue(ahead + 1 + sent, size(1)).unwrap();
                // Cancel at most one predecessor on each pass. Never remove
                // the tracked job, or the later one-unit arrivals.
                let mut selected = false;
                queue.cancel_pending(|id| {
                    if !selected && *id < ahead && mask & (1 << *id) != 0 {
                        selected = true;
                        removed += 1;
                        true
                    } else {
                        false
                    }
                });
                assert!(queue.dispatch().is_none());
                drop(outstanding);
                let (id, permit) = queue.dispatch().unwrap();
                if id == ahead {
                    assert_eq!(sent + removed, ahead);
                    drop(permit);
                    break;
                }
                assert!(id < ahead);
                sent += 1;
                assert!(sent + removed <= ahead);
                outstanding = permit;
            }
            assert_eq!(queue.available(), 8);
            assert_eq!(queue.pending(), sent + 1);
        }
    }
}
