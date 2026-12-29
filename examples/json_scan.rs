//! Isolate JSON validation memory from token extraction and planning.
#![forbid(unsafe_code)]
#[path = "../src/providers/json_check.rs"]
mod json_check;
use std::{
    hint::black_box,
    io::{self, Read},
    time::Instant,
};

fn main() -> Result<(), &'static str> {
    let mode = std::env::args().nth(1).ok_or("expected value or scan")?;
    let mut input = String::new();
    io::stdin()
        .take((16 << 20) + 1)
        .read_to_string(&mut input)
        .map_err(|_| "input error")?;
    if input.len() > 16 << 20 {
        return Err("input too large");
    }
    let mut times = [0u128; 7];
    for elapsed in &mut times {
        let start = Instant::now();
        let object = match mode.as_str() {
            "value" => {
                serde_json::from_str::<serde_json::Value>(black_box(&input)).map(|v| v.is_object())
            }
            "scan" => json_check::object(black_box(&input)),
            _ => return Err("expected value or scan"),
        }
        .map_err(|_| "invalid JSON")?;
        if !object {
            return Err("expected object");
        }
        *elapsed = start.elapsed().as_micros();
    }
    times.sort_unstable();
    let status = std::fs::read_to_string("/proc/self/status").map_err(|_| "Linux required")?;
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|line| line.split_whitespace().next())
        .and_then(|n| n.parse::<u64>().ok())
        .ok_or("peak unavailable")?;
    println!(
        "mode={mode} bytes={} median_us={} peak_kib={peak}",
        input.len(),
        times[3]
    );
    Ok(())
}
