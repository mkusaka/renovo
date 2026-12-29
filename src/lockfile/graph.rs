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

fn envelope<T: serde::de::DeserializeOwned>(input: impl Read) -> Option<T> {
    const LIMIT: usize = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    input.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > LIMIT {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn read(input: impl Read) -> Option<(String, String)> {
    let req: Request = envelope(input)?;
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyRequest {
    schema: u8,
    manifest: String,
    lock: String,
    config: String,
}

#[derive(serde::Serialize)]
pub struct PolicyPreview {
    #[serde(flatten)]
    pub preview: Preview,
    pub policy_source: crate::planner::operations::ranges::DevPinSource,
    pub full_config_supported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded_declarations: Option<usize>,
}

type Projection = fn(&str, &str, &std::collections::BTreeSet<String>) -> Option<Preview>;

pub(super) fn policy_preview(
    input: impl Read,
    project: Projection,
    selected: bool,
) -> Option<PolicyPreview> {
    let req: PolicyRequest = envelope(input)?;
    if req.schema != 1 {
        return None;
    }
    let mut excluded = std::collections::BTreeSet::new();
    let policy_source = crate::planner::operations::ranges::dev_pin_source(
        &req.config,
        &req.manifest,
        &mut excluded,
    )?;
    if !selected && !excluded.is_empty() {
        return None;
    }
    let preview = project(&req.manifest, &req.lock, &excluded)?;
    Some(PolicyPreview {
        preview,
        policy_source,
        full_config_supported: false,
        excluded_declarations: selected.then_some(excluded.len()),
    })
}
