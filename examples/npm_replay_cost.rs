//! Synthetic-only helper for scripts/paired_npm_replay.py.
//! Parsing, one warm invocation, result comparison and emission are not timed.
#![forbid(unsafe_code)]

use renovo::{Group, custom::CustomManagers, publish};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, hint::black_box, io, time::Instant};

type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    files: Files,
    group: Group,
    expected: Files,
    iterations: usize,
}

#[derive(Serialize)]
struct Measurements {
    patch: Files,
    samples_ns: Vec<u128>,
}

fn main() -> Result<(), String> {
    let Trial {
        files,
        group,
        expected,
        iterations,
    } = serde_json::from_reader(io::stdin().lock()).map_err(|_| "invalid replay trial")?;
    if !matches!(iterations, 1 | 16 | 512) {
        return Err("unsupported trial count".into());
    }
    let custom = CustomManagers::default();
    let replay =
        || publish::reconstruct_with(black_box(&group), black_box(&files), black_box(&custom));
    let patch = replay()?;
    if patch != expected {
        return Err("warm patch mismatch".into());
    }
    let mut samples_ns = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let result = black_box(replay());
        let elapsed = start.elapsed().as_nanos();
        if result? != expected {
            return Err("measured patch mismatch".into());
        }
        samples_ns.push(elapsed);
    }
    serde_json::to_writer(io::stdout().lock(), &Measurements { patch, samples_ns })
        .map_err(|_| "failed to emit replay sample".into())
}
