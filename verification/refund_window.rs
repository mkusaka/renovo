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
