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

// Bind the abstract pending debit to the actual check-to-subtract window.
// The callbacks transfer genuine permits across threads and await their
// destruction before the dispatcher can perform the subtraction.
#[test]
fn every_refund_subset_between_check_and_debit_preserves_the_remaining_balance() {
    use std::sync::mpsc::channel;

    let size = |n| NonZeroU64::new(n).unwrap();
    let (reply, receipts) = channel();
    let workers = [0, 1].map(|_| {
        let (tx, rx) = channel::<Permit>();
        let reply = reply.clone();
        let thread = std::thread::spawn(move || {
            for permit in rx {
                drop(permit);
                reply.send(()).unwrap();
            }
        });
        (tx, thread)
    });
    drop(reply);
    for scale in [1, u64::MAX / 256] {
        let capacity = if scale == 1 { 256 } else { u64::MAX };
        let debit = capacity - 255 * scale;
        for mask in 0..=255_u64 {
            let mut scheduler = Scheduler::with_pending_capacity(size(capacity), 2);
            let mut permits = std::array::from_fn::<_, 8, _>(|index| {
                scheduler.enqueue(index, size(scale << index)).unwrap();
                let (id, permit) = scheduler.dispatch().unwrap();
                assert_eq!(id, index);
                Some(permit)
            });
            assert_eq!(scheduler.available(), debit);
            scheduler.enqueue(8, size(debit)).unwrap();
            scheduler.enqueue(9, size(capacity)).unwrap();
            let counter = Arc::clone(&scheduler.available);
            let refunded = mask * scale;
            let (id, head) = scheduler
                .dispatch_inner(|| {
                    for (slot, permit) in permits.iter_mut().enumerate() {
                        if mask & (1 << slot) != 0 {
                            workers[slot % 2].0.send(permit.take().unwrap()).unwrap();
                        }
                    }
                    for _ in 0..mask.count_ones() {
                        receipts
                            .recv_timeout(std::time::Duration::from_secs(30))
                            .unwrap();
                    }
                    assert_eq!(counter.load(Ordering::Acquire), debit + refunded);
                })
                .unwrap();
            assert_eq!(id, 8);
            assert_eq!(scheduler.available(), refunded);
            assert!(scheduler.dispatch().is_none());
            drop(permits);
            assert_eq!(scheduler.available(), capacity - debit);
            drop(head);
            let (id, last) = scheduler.dispatch().unwrap();
            assert_eq!(id, 9);
            assert_eq!(scheduler.available(), 0);
            drop(last);
            assert_eq!(scheduler.available(), capacity);
            assert_eq!(scheduler.pending(), 0);
        }
    }
    for (worker, thread) in workers {
        drop(worker);
        thread.join().unwrap();
    }
}
