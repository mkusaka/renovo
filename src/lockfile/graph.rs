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

/// Bound decoded payload memory independently of the number of approvals.
pub(super) fn archive_sha256(encoded: &str, magic: &[u8], expected: &str) -> bool {
    use base64::{engine::general_purpose::STANDARD, read::DecoderReader};
    use sha2::{Digest, Sha256};
    let mut decoder = DecoderReader::new(encoded.as_bytes(), &STANDARD);
    let mut header = [0; 4];
    let Some(header) = header.get_mut(..magic.len()) else {
        return false;
    };
    if decoder.read_exact(header).is_err() || header != magic {
        return false;
    }
    let mut digest = Sha256::new();
    digest.update(magic);
    let mut len = magic.len();
    let mut buffer = [0u8; 8192];
    loop {
        let Ok(n) = decoder.read(&mut buffer) else {
            return false;
        };
        if n == 0 {
            break;
        }
        len += n;
        if len > 8 * 1024 * 1024 {
            return false;
        }
        digest.update(&buffer[..n]);
    }
    len > magic.len() && format!("{:x}", digest.finalize()) == expected
}

#[derive(serde::Serialize)]
pub struct Preview {
    pub schema: u8,
    pub pins: usize,
    pub manifest: String,
    pub lock: String,
}

/// The old literals must be borrowed directly from the verified input. Bind
/// by byte position so identical values in unrelated fields are untouched.
pub(super) fn rewrite(source: &str, mut edits: Vec<(&str, &str)>) -> Option<String> {
    edits.sort_unstable_by_key(|(old, _)| old.as_ptr());
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    for (old, new) in edits {
        let start = (old.as_ptr() as usize).checked_sub(source.as_ptr() as usize)?;
        let end = start.checked_add(old.len())?;
        if source.get(start..end)? != old {
            return None;
        }
        output.push_str(source.get(cursor..start)?);
        output.push_str(new);
        cursor = end;
    }
    output.push_str(source.get(cursor..)?);
    Some(output)
}
