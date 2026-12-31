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

// Two independent worker drops can occur at any pair of cancellation
// callbacks. Retain an arbitrary subset and drain it through the real FIFO.
#[test]
fn cancellation_subsets_with_two_worker_refunds() {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    let size = |n| NonZeroU64::new(n).unwrap();
    let workers = [0, 1].map(|_| {
        let (send, permits) = channel::<Permit>();
        let (done, receive) = channel();
        let thread = std::thread::spawn(move || {
            for permit in permits {
                drop(permit);
                done.send(()).unwrap();
            }
        });
        (send, receive, thread)
    });
    for capacity in [15, u64::MAX] {
        let costs = [capacity / 3, capacity / 5];
        let remaining = capacity - costs[0] - costs[1];
        for mask in 0..64_u32 {
            for left in 0..6 {
                for right in 0..6 {
                    let mut queue = Scheduler::with_pending_capacity(size(capacity), 6);
                    let mut permits = costs.map(|cost| {
                        queue.enqueue(6, size(cost)).unwrap();
                        Some(queue.dispatch().unwrap().1)
                    });
                    for id in 0..6 {
                        queue.enqueue(id, size(capacity - id)).unwrap();
                    }
                    let balance = Arc::clone(&queue.available);
                    let mut expected = remaining;
                    let mut seen = 0;
                    queue.cancel_pending(|&id| {
                        assert_eq!(id, seen);
                        seen += 1;
                        for (i, at) in [left, right].into_iter().enumerate() {
                            if id == at {
                                workers[i].0.send(permits[i].take().unwrap()).unwrap();
                                expected += costs[i];
                            }
                        }
                        for (i, at) in [left, right].into_iter().enumerate() {
                            if id == at {
                                workers[i].1.recv_timeout(Duration::from_secs(30)).unwrap();
                            }
                        }
                        assert_eq!(balance.load(Ordering::Acquire), expected);
                        mask & (1_u32 << id) == 0
                    });
                    assert_eq!(seen, 6);
                    assert_eq!(queue.available(), capacity);
                    assert_eq!(queue.pending(), mask.count_ones() as usize);
                    for id in 0..6 {
                        if mask & (1_u32 << id) != 0 {
                            let (job, permit) = queue.dispatch().unwrap();
                            assert_eq!(job, id);
                            assert_eq!(queue.available(), id);
                            assert!(queue.dispatch().is_none());
                            drop(permit);
                        }
                    }
                    assert_eq!(queue.available(), capacity);
                    assert_eq!(queue.pending(), 0);
                }
            }
        }
    }
    for (send, _, thread) in workers {
        drop(send);
        thread.join().unwrap();
    }
}
