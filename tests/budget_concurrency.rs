#![forbid(unsafe_code)]

//! Force overlapping worker releases inside a real queue traversal, then
//! check the legal outcomes of dispatch racing the remaining releases.
use renovo::budget::Scheduler;
use std::{
    num::NonZeroU64,
    sync::{Barrier, mpsc},
    thread,
};

const CAPACITY: u64 = 7;
const RUNNING: [u64; 2] = [2, 5];
const WAITING: [u64; 3] = [6, 3, 1];
const RACE: usize = 4;
const AFTER: usize = 5;

fn check_schedule(slots: [usize; 2], cancel: u64) {
    let mut queue = Scheduler::new(NonZeroU64::new(CAPACITY).unwrap());
    for size in RUNNING.into_iter().chain(WAITING) {
        queue.enqueue(size, NonZeroU64::new(size).unwrap()).unwrap();
    }
    let gate = Barrier::new(1 + slots.iter().filter(|&&slot| slot == RACE).count());
    let survivors: Vec<_> = WAITING.into_iter().filter(|&size| size != cancel).collect();
    let mut retained = survivors.into_iter().peekable();
    let mut held = Vec::new();
    thread::scope(|scope| {
        let mut workers = Vec::new();
        for (slot, expected) in slots.into_iter().zip(RUNNING) {
            let (size, permit) = queue.dispatch().unwrap();
            assert_eq!(size, expected);
            let (start, ready) = mpsc::channel();
            let (finished, done) = mpsc::channel();
            workers.push((slot, start, done));
            let gate = &gate;
            scope.spawn(move || {
                if ready.recv().is_err() {
                    return;
                }
                if slot == RACE {
                    gate.wait();
                }
                drop(permit);
                let _ = finished.send(());
            });
        }

        let start = |phase| {
            for (slot, sender, _) in &workers {
                if *slot == phase {
                    sender.send(()).unwrap();
                }
            }
        };
        let join = |phase| {
            for (slot, _, receiver) in &workers {
                if *slot == phase {
                    receiver.recv().unwrap();
                }
            }
        };
        let released = |through| -> u64 {
            slots
                .into_iter()
                .zip(RUNNING)
                .filter_map(|(slot, size)| (slot <= through).then_some(size))
                .sum()
        };
        assert_eq!(queue.available(), 0);
        assert!(queue.dispatch().is_none());
        start(0);
        join(0);
        assert_eq!(queue.available(), released(0));

        // Worker drops in these phases happen strictly inside retain(), even
        // on a single-core host. The predicate can cancel the head or either
        // later item, including one already moved by queue compaction.
        let mut visited = 0;
        queue.cancel_pending(|size| {
            assert_eq!(*size, WAITING[visited]);
            visited += 1;
            start(visited);
            join(visited);
            *size == cancel
        });
        assert_eq!(visited, WAITING.len());
        assert_eq!(queue.pending(), 2);
        let before = released(RACE - 1);
        let after = released(RACE);
        assert_eq!(queue.available(), before);
        let head = *retained.peek().unwrap();

        // The first poll can observe any subset of the racing refunds.
        // Pending jobs remain FIFO even when a smaller successor fits.
        start(RACE);
        gate.wait();
        let result = queue.dispatch();
        join(RACE);
        let charged = if let Some((size, permit)) = result {
            assert_eq!(Some(size), retained.next());
            assert!(size <= after);
            held.push(permit);
            size
        } else {
            assert!(head > before);
            0
        };
        assert_eq!(queue.available(), after - charged);
        assert_eq!(queue.pending(), retained.len());

        start(AFTER);
        join(AFTER);
        assert_eq!(queue.available(), CAPACITY - charged);
    });

    // Drain every surviving request in order, retrying a blocked head after
    // its predecessor finishes. Cancelled jobs must never reappear.
    for expected in retained {
        if expected > queue.available() {
            assert!(queue.dispatch().is_none());
            held.clear();
            assert_eq!(queue.available(), CAPACITY);
        }
        let free = queue.available();
        let (size, permit) = queue.dispatch().unwrap();
        assert_eq!(size, expected);
        assert_eq!(queue.available(), free - expected);
        held.push(permit);
    }
    assert_eq!(queue.pending(), 0);
    drop(held);
    assert_eq!(queue.available(), CAPACITY);
}

#[test]
fn worker_refunds_during_cancellation_and_contended_admission() {
    let mut checked = 0;
    for first in 0..=AFTER {
        for second in 0..=AFTER {
            for cancel in WAITING {
                check_schedule([first, second], cancel);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 108);
}
