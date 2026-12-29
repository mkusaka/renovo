#![forbid(unsafe_code)]

use renovo::budget::Scheduler;
use std::{collections::VecDeque, num::NonZeroU64, sync::Barrier, thread};

fn bytes(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap()
}

#[test]
fn every_order_of_two_releases_cancellation_and_two_dispatches() {
    // Choose distinct slots for release A, release B, and cancel. The
    // two remaining slots poll the queue, preserving the dispatcher's order.
    let mut schedules = 0;
    for a in 0..5 {
        for b in 0..5 {
            for cancel in 0..5 {
                if a == b || cancel == a || cancel == b {
                    continue;
                }
                schedules += 1;
                let mut scheduler = Scheduler::new(bytes(5));
                for size in [2, 3, 4, 1] {
                    scheduler.enqueue(size, bytes(size)).unwrap();
                }
                let mut first = scheduler.dispatch();
                let mut second = scheduler.dispatch();
                let mut expected = VecDeque::from([4, 1]);
                let mut live = Vec::new();
                let mut free = 0;
                for step in 0..5 {
                    if step == a || step == b {
                        let (size, permit) = if step == a {
                            first.take().unwrap()
                        } else {
                            second.take().unwrap()
                        };
                        thread::spawn(move || drop(permit)).join().unwrap();
                        free += size;
                    } else if step == cancel {
                        scheduler.cancel_pending(|size| *size == 4);
                        expected.retain(|size| *size != 4);
                    } else {
                        let next = if expected.front().is_some_and(|&size| size <= free) {
                            expected.pop_front()
                        } else {
                            None
                        };
                        let actual = scheduler.dispatch();
                        assert_eq!(actual.as_ref().map(|pair| pair.0), next);
                        if let Some((size, permit)) = actual {
                            free -= size;
                            live.push(permit);
                        }
                    }
                    assert_eq!(scheduler.pending(), expected.len());
                    assert_eq!(scheduler.available(), free);
                }
                drop(live);
                assert_eq!(scheduler.available(), 5);
            }
        }
    }
    assert_eq!(schedules, 60);
}

#[test]
fn racing_releases_and_admission_conserve_capacity() {
    for _ in 0..16 {
        let mut scheduler = Scheduler::new(bytes(6));
        for size in [2, 3, 1] {
            scheduler.enqueue(size, bytes(size)).unwrap();
        }
        let barrier = Barrier::new(3);
        let running = thread::scope(|scope| {
            for _ in 0..2 {
                let (_, permit) = scheduler.dispatch().unwrap();
                let start = &barrier;
                scope.spawn(move || {
                    start.wait();
                    drop(permit);
                });
            }
            barrier.wait();
            scheduler.dispatch().unwrap()
        });
        assert_eq!(running.0, 1);
        assert_eq!(scheduler.available(), 5);
        drop(running);
        assert_eq!(scheduler.available(), 6);
    }
}
