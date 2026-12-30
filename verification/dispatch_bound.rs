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
