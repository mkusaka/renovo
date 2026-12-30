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

#[test]
fn long_histories_match_independent_full_width_accounting() {
    // The model stores only live costs. Recompute their sum in a wider type
    // after every operation, independent of incremental debits and refunds.
    let mut events = 0;
    for capacity in [1, 3, 255, 1 << 32, (1 << 63) + 1, u64::MAX] {
        for seed in 1..=16_u64 {
            let mut state = seed;
            let mut pending = VecDeque::<(u32, u64)>::new();
            let mut live = Vec::new();
            let mut scheduler = Scheduler::new(bytes(capacity));
            let mut free = u128::from(capacity);
            for id in 0..4096_u32 {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let choice = state >> 32;
                match choice % 8 {
                    0..=2 => {
                        let cost = match (choice / 8) % 6 {
                            0 => 1,
                            1 => capacity,
                            2 => capacity.saturating_add(1),
                            3 => capacity.div_ceil(2),
                            4 => u64::try_from(free).unwrap().max(1),
                            _ => 1 + state % capacity,
                        };
                        let result = scheduler.enqueue(id, bytes(cost));
                        if cost > capacity {
                            assert_eq!(result.unwrap_err().0, id);
                        } else {
                            result.unwrap();
                            pending.push_back((id, cost));
                        }
                    }
                    3..=5 => {
                        let expected = pending
                            .front()
                            .filter(|(_, cost)| u128::from(*cost) <= free);
                        let actual = scheduler.dispatch();
                        assert_eq!(actual.as_ref().map(|p| p.0), expected.map(|p| p.0));
                        if let Some((_, permit)) = actual {
                            let (_, cost) = pending.pop_front().unwrap();
                            live.push((cost, permit));
                        }
                    }
                    6 => {
                        let target = (state >> 16) as u32 % 4;
                        scheduler.cancel_pending(|id| id % 4 == target);
                        pending.retain(|(id, _)| id % 4 != target);
                    }
                    _ if !live.is_empty() => {
                        drop(live.swap_remove(state as usize % live.len()));
                    }
                    _ => {}
                }
                let held: u128 = live.iter().map(|(cost, _)| u128::from(*cost)).sum();
                free = u128::from(capacity).checked_sub(held).unwrap();
                assert_eq!(scheduler.pending(), pending.len());
                assert_eq!(u128::from(scheduler.available()), free);
                events += 1;
            }
            drop(live);
            for (id, cost) in pending {
                let (actual, permit) = scheduler.dispatch().unwrap();
                assert_eq!(actual, id);
                assert_eq!(scheduler.available(), capacity - cost);
                drop(permit);
            }
            assert_eq!(scheduler.pending(), 0);
            assert_eq!(scheduler.available(), capacity);
        }
    }
    assert_eq!(events, 393_216);
}
