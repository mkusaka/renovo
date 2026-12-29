//! Shared envelope for read-only lock graph inspections.
use serde::Deserialize;
use std::io::Read;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    manifest: String,
    lock: String,
}

pub(super) fn read(input: impl Read) -> Option<(String, String)> {
    const LIMIT: usize = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    input.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > LIMIT {
        return None;
    }
    let req: Request = serde_json::from_slice(&bytes).ok()?;
    if req.schema != 1 {
        return None;
    }
    Some((req.manifest, req.lock))
}
