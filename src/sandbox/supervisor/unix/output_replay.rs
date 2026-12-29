//! Replay all order-preserving merges of two five-step worker histories.
//! Each chunk has a separate cancellation check. The final check gates
//! return of the buffered result, as in supervise_stream.
use super::{Cancellation, SandboxError, append_chunk, finish_output};

const DATA: [&[u8]; 2] = [b"abcd", b"XYZ"];
const FIRST: [usize; 2] = [1, 2];

fn replay(order: u16, cancel_at: usize, capacity: usize, limits: [usize; 2]) {
    let signal = Cancellation::with_output_limit(capacity);
    let workers = [signal.clone(), signal.clone()];
    let mut buffers = [Vec::new(), Vec::new()];
    let mut steps = [0; 2];
    let mut finished = [false; 2];
    // The oracle uses accepted prefix lengths and addition. Production
    // uses checked subtraction on an atomic counter shared by both workers.
    let mut accepted = [0; 2];
    let mut cancelled = false;
    for tick in 0..=10 {
        if tick == cancel_at {
            signal.cancel();
            cancelled = true;
        }
        if tick < 10 {
            let i = usize::from((order >> tick) & 1);
            let step = steps[i];
            steps[i] += 1;
            let token = &workers[i];
            if !finished[i] {
                if step % 2 == 0 {
                    if cancelled {
                        assert_eq!(token.check(), Err(SandboxError::Cancelled));
                        finished[i] = true;
                    } else {
                        assert_eq!(token.check(), Ok(()));
                        finished[i] = step == 4;
                    }
                } else {
                    let end = if step == 1 { FIRST[i] } else { DATA[i].len() };
                    let chunk = &DATA[i][accepted[i]..end];
                    let result = append_chunk(
                        &mut buffers[i],
                        chunk,
                        limits[i],
                        token.0.remaining_output.as_ref(),
                        token,
                    );
                    if end > limits[i] || end + accepted[1 - i] > capacity {
                        assert_eq!(result, Err(SandboxError::InvalidArtifact));
                        cancelled = true;
                        finished[i] = true;
                    } else {
                        assert_eq!(result, Ok(()));
                        accepted[i] = end;
                    }
                }
            }
        }
        let used = accepted[0] + accepted[1];
        assert_eq!(signal.remaining_output_bytes().unwrap() + used, capacity);
        assert_eq!(signal.is_cancelled(), cancelled);
        for i in 0..2 {
            assert_eq!(buffers[i], &DATA[i][..accepted[i]]);
            assert!(buffers[i].len() <= limits[i]);
            assert!(buffers[i].capacity() <= limits[i]);
        }
    }
    assert_eq!(steps, [5, 5]);
    assert_eq!(finished, [true, true]);
}

#[test]
fn bounded_output_interleavings() {
    let mut count = 0;
    for order in (0u16..1024).filter(|mask| mask.count_ones() == 5) {
        // Cancel before any step, after both completions, or never.
        for cancel_at in 0..=11 {
            for capacity in 0..=7 {
                for limits in [[4, 3], [3, 3], [4, 2], [0, 0]] {
                    replay(order, cancel_at, capacity, limits);
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 96_768);
}

#[test]
fn control_overflow_preserves_the_batch_and_prior_bytes() {
    let token = Cancellation::with_output_limit(0);
    let mut buffer = Vec::new();
    assert_eq!(append_chunk(&mut buffer, b"abc", 3, None, &token), Ok(()));
    assert_eq!(
        append_chunk(&mut buffer, b"x", 3, None, &token),
        Err(SandboxError::InvalidArtifact)
    );
    assert_eq!(buffer, b"abc");
    assert_eq!(token.remaining_output_bytes(), Some(0));
    assert!(!token.is_cancelled());
}

const MIB: usize = 1024 * 1024;
const ARTIFACT: usize = 8 * MIB;

fn replay_size(signal: &Cancellation, size: usize, step: usize) -> (usize, usize) {
    let data = [b'x'; 16 * 1024];
    let mut incoming = Vec::new();
    let mut growths = 0;
    while incoming.len() < size {
        let n = step.min(size - incoming.len());
        let capacity = incoming.capacity();
        append_chunk(
            &mut incoming,
            &data[..n],
            ARTIFACT,
            signal.0.remaining_output.as_ref(),
            signal,
        )
        .unwrap();
        growths += usize::from(incoming.capacity() != capacity);
        assert!(incoming.capacity() <= ARTIFACT);
        assert!(incoming.capacity() - incoming.len() <= (incoming.len() / 4).min(MIB));
    }
    let completed = finish_output(incoming);
    assert_eq!(completed.len(), size);
    assert!(completed.iter().all(|&byte| byte == b'x'));
    (completed.capacity(), growths)
}

#[test]
fn full_batch_compacts_every_output_without_returning_byte_credits() {
    let signal = Cancellation::with_output_limit(32 * MIB);
    let mut retained = 0;
    // Replay sequentially to avoid allocating an entire batch in the test.
    for size in std::iter::repeat_n(4 * MIB + 1, 7).chain([4 * MIB - 7]) {
        let (capacity, growths) = replay_size(&signal, size, 16 * 1024);
        assert_eq!(capacity, size);
        assert!(growths <= 32);
        retained += capacity;
        assert_eq!(signal.remaining_output_bytes(), Some(32 * MIB - retained));
    }
    assert_eq!(retained, 32 * MIB);
    let mut next = Vec::new();
    assert_eq!(
        append_chunk(
            &mut next,
            b"x",
            ARTIFACT,
            signal.0.remaining_output.as_ref(),
            &signal
        ),
        Err(SandboxError::InvalidArtifact)
    );
    assert!(signal.is_cancelled());
    assert_eq!(next.capacity(), 0);
}

#[test]
fn fragmented_reads_limit_growth_and_impossible_reservations_fail() {
    let signal = Cancellation::with_output_limit(ARTIFACT);
    let (capacity, growths) = replay_size(&signal, ARTIFACT, 7777);
    assert_eq!(capacity, ARTIFACT);
    assert!(growths <= 40);
    assert!(!signal.is_cancelled());
    let mut empty = Vec::new();
    assert!(!super::reserve_chunk(&mut empty, usize::MAX, usize::MAX));
    assert_eq!(empty.capacity(), 0);
}
