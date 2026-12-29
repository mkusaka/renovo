//! Persistent worker for scripts/group_benchmark.py. Only synthetic snapshots.
#![forbid(unsafe_code)]

use renovo::{planner, providers};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    files: BTreeMap<String, String>,
    config: String,
    releases: BTreeMap<String, Vec<String>>,
}

fn main() -> Result<(), String> {
    let dense = std::env::var("RENOVO_BENCH_DENSE").ok();
    let bytes = dense.as_ref().map_or(
        include_bytes!("../fixtures/oracle/groups.snapshot.json").as_slice(),
        |text| text.as_bytes(),
    );
    let mut output = io::stdout().lock();
    let mut input = io::stdin().lock();
    let mut command = [0_u8];
    writeln!(output, "ready").map_err(|_| "failed to signal readiness")?;
    output.flush().map_err(|_| "flush failed")?;
    while input.read(&mut command).map_err(|_| "read failed")? != 0 {
        if command != *b"+" {
            return Err("unknown benchmark command".into());
        }
        let snapshot: Snapshot =
            serde_json::from_slice(std::hint::black_box(bytes)).map_err(|_| "invalid snapshot")?;
        let deps = providers::extract("package.json", &snapshot.files["package.json"])?;
        let (groups, warnings) =
            planner::plan_with_diagnostics(&snapshot.config, &deps, &snapshot.releases)?;
        let report = serde_json::json!({"groups":groups,"warnings":warnings});
        writeln!(output, "{report}").map_err(|_| "write failed")?;
        output.flush().map_err(|_| "flush failed")?;
    }
    Ok(())
}
