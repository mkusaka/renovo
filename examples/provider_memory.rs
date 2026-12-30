//! One synthetic v1 inventory per process. No registry or peer process.
#![forbid(unsafe_code)]
use renovo::protocol::{Provider, client::Client};
use std::io::Write;

const HELLO: &[u8] = br#"{"schema":1,"id":1,"result":{"Ok":{"op":"describe","max_bytes":16777216,"operations":["describe","extract","edit","releases"]}}}"#;

fn fixture(valid: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(1_300_000);
    out.extend_from_slice(br#"{"schema":1,"id":2,"result":{"Ok":{"versions":["#);
    if valid {
        for index in 0..131_072 {
            if index > 0 {
                out.push(b',');
            }
            write!(out, r#""{index:06}""#).expect("write to vector");
        }
    } else {
        out.extend_from_slice(br#""b","a""#);
        for _ in 0..262_144 {
            out.extend_from_slice(br#","z""#);
        }
    }
    out.extend_from_slice(br#"],"op":"releases"}}}"#);
    out
}

fn check_peak(valid: bool, kib: u64) -> Result<(), &'static str> {
    // Linux process high-water mark includes the synthetic transport.
    let limit = if valid { 24 * 1024 } else { 12 * 1024 };
    if (1..=limit).contains(&kib) {
        Ok(())
    } else {
        Err("provider process outside memory budget")
    }
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let valid = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("valid") => true,
        Some("invalid") => false,
        _ => return Err("expected valid or invalid"),
    };
    let gate = match args.next() {
        Some(flag) if flag == "--gate" && args.next().is_none() => true,
        None => false,
        _ => return Err("expected optional --gate"),
    };
    let payload = fixture(valid);
    let client = Client::connect(|input, output| {
        let frame: serde_json::Value = serde_json::from_slice(input)?;
        match frame["request"]["op"].as_str() {
            Some("describe") => output.write_all(HELLO),
            Some("releases") => output.write_all(&payload),
            _ => Err(std::io::Error::other("unexpected operation")),
        }
    })
    .map_err(|_| "negotiation failed")?;
    let result = client.releases("npm", b"{}");
    if valid {
        let names = result.map_err(|_| "inventory rejected")?;
        if names.len() != 131_072
            || names
                .iter()
                .enumerate()
                .any(|(index, name)| name != &format!("{index:06}"))
        {
            return Err("inventory changed");
        }
    } else if result.as_deref().err().map(String::as_str) != Some("invalid provider response") {
        return Err("expected invalid inventory");
    }
    let status = std::fs::read_to_string("/proc/self/status").map_err(|_| "Linux required")?;
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|line| line.split_whitespace().next())
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or("peak unavailable")?;
    println!("valid={valid} bytes={} peak_kib={peak}", payload.len());
    if gate {
        check_peak(valid, peak)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn requires_a_measured_peak_within_each_absolute_budget() {
        for (valid, limit) in [(true, 24_576), (false, 12_288)] {
            assert!(super::check_peak(valid, 0).is_err());
            assert!(super::check_peak(valid, limit).is_ok());
            assert!(super::check_peak(valid, limit + 1).is_err());
        }
    }
}
