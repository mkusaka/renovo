//! Shared lock graph inspections and independently approved local review branches.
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
    crate::unique_json::read_object(input, 16 * 1024 * 1024)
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
pub(super) fn rewrite(source: &str, edits: Vec<(&str, &str)>) -> Option<String> {
    rewrite_bounded(source, edits, usize::MAX)
}

pub(super) fn rewrite_bounded(
    source: &str,
    mut edits: Vec<(&str, &str)>,
    limit: usize,
) -> Option<String> {
    edits.sort_unstable_by_key(|(old, _)| old.as_ptr());
    let mut size = source.len();
    for (old, new) in &edits {
        size = size.checked_sub(old.len())?.checked_add(new.len())?;
    }
    if size > limit {
        return None;
    }
    let mut output = String::with_capacity(size);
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
    project_policy(&req.manifest, &req.lock, &req.config, project, selected)
}

fn project_policy(
    manifest: &str,
    lock: &str,
    config: &str,
    project: Projection,
    selected: bool,
) -> Option<PolicyPreview> {
    let mut excluded = std::collections::BTreeSet::new();
    let policy_source =
        crate::planner::operations::ranges::dev_pin_source(config, manifest, &mut excluded)?;
    if !selected && !excluded.is_empty() {
        return None;
    }
    let preview = project(manifest, lock, &excluded)?;
    Some(PolicyPreview {
        preview,
        policy_source,
        full_config_supported: false,
        excluded_declarations: selected.then_some(excluded.len()),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    schema: u8,
    manifest: String,
    lock: String,
    config: String,
    candidate_manifest: String,
    candidate_lock: String,
}

/// Evidence of consistency with the supplied inputs only. No registry trust,
/// release authorization or proof of how the original files were obtained.
#[derive(serde::Serialize)]
pub struct Consistency {
    pub schema: u8,
    pub pins: usize,
    pub excluded_declarations: usize,
    pub repeat_pins: usize,
    pub full_config_supported: bool,
}

pub(super) fn consistency(
    input: impl Read,
    project: Projection,
    selected: bool,
) -> Option<Consistency> {
    check(envelope(input)?, project, selected).map(|(report, _)| report)
}

fn check(
    candidate: Candidate,
    project: Projection,
    selected: bool,
) -> Option<(Consistency, Candidate)> {
    let Candidate {
        schema,
        manifest,
        lock,
        config,
        candidate_manifest,
        candidate_lock,
    } = candidate;
    if schema != 1 {
        return None;
    }
    let (pins, excluded_declarations) = {
        let expected = project_policy(&manifest, &lock, &config, project, selected)?;
        if expected.preview.pins == 0
            || expected.preview.manifest != candidate_manifest
            || expected.preview.lock != candidate_lock
        {
            return None;
        }
        (
            expected.preview.pins,
            expected.excluded_declarations.unwrap_or_default(),
        )
    };
    // Re-evaluate the policy and graph after applying the proposed changes.
    // Exact pins are still checked, including the unmodified sibling records.
    let repeat = project_policy(
        &candidate_manifest,
        &candidate_lock,
        &config,
        project,
        selected,
    )?;
    if repeat.preview.pins != 0
        || repeat.preview.manifest != candidate_manifest
        || repeat.preview.lock != candidate_lock
        || repeat.excluded_declarations.unwrap_or_default() != excluded_declarations
    {
        return None;
    }
    Some((
        Consistency {
            schema,
            pins,
            excluded_declarations,
            repeat_pins: repeat.preview.pins,
            full_config_supported: false,
        },
        Candidate {
            schema,
            manifest,
            lock,
            config,
            candidate_manifest,
            candidate_lock,
        },
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeadCandidate {
    schema: u8,
    candidate_manifest: String,
    candidate_lock: String,
}

pub(super) fn committed(
    input: impl Read,
    project: Projection,
    selected: bool,
    base: &str,
    filename: &str,
) -> Option<Consistency> {
    verified_pair(input, project, selected, base, filename).map(|(report, _)| report)
}

fn verified_pair(
    input: impl Read,
    project: Projection,
    selected: bool,
    base: &str,
    filename: &str,
) -> Option<(Consistency, Candidate)> {
    let HeadCandidate {
        schema,
        candidate_manifest,
        candidate_lock,
    } = envelope(input)?;
    if schema != 1 {
        return None;
    }
    let (manifest, lock, config) = crate::git::pin_inputs(base, filename)?;
    let value = super::parse(&manifest).ok()?;
    let root = value.as_object()?;
    if [
        "renovate",
        "workspaces",
        "catalog",
        "catalogs",
        "devEngines",
    ]
    .iter()
    .any(|key| root.contains_key(*key))
    {
        return None;
    }
    drop(value);
    let verified = check(
        Candidate {
            schema,
            manifest,
            lock,
            config,
            candidate_manifest,
            candidate_lock,
        },
        project,
        selected,
    )?;
    crate::git::pin_head(base)?;
    Some(verified)
}

/// Only this module can construct a review proof. Both filenames are fixed
/// by the trusted manager, and both outputs were independently reconstructed.
pub(crate) struct ReviewedPins {
    base: String,
    originals: std::collections::BTreeMap<String, String>,
    candidates: std::collections::BTreeMap<String, String>,
}

impl ReviewedPins {
    pub(crate) fn base(&self) -> &str {
        &self.base
    }
    pub(crate) fn originals(&self) -> &std::collections::BTreeMap<String, String> {
        &self.originals
    }
    pub(crate) fn candidates(&self) -> &std::collections::BTreeMap<String, String> {
        &self.candidates
    }
}

pub(super) fn review_branch(
    input: impl Read,
    project: Projection,
    selected: bool,
    base: &str,
    filename: &str,
    expected: &str,
) -> Option<crate::git::Published> {
    use sha2::{Digest, Sha256};
    if expected.len() != 64
        || !expected
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    let (_, pair) = verified_pair(input, project, selected, base, filename)?;
    let mut digest = Sha256::new();
    for field in [
        "renovo-dev-pins-v1",
        filename,
        if selected { "selected" } else { "all" },
        base,
        &pair.config,
        &pair.manifest,
        &pair.lock,
        &pair.candidate_manifest,
        &pair.candidate_lock,
    ] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    if format!("{:x}", digest.finalize()) != expected {
        return None;
    }
    let files = |manifest, lock| {
        std::collections::BTreeMap::from([
            ("package.json".to_owned(), manifest),
            (filename.to_owned(), lock),
        ])
    };
    let proof = ReviewedPins {
        base: base.into(),
        originals: files(pair.manifest, pair.lock),
        candidates: files(pair.candidate_manifest, pair.candidate_lock),
    };
    crate::git::create_pin_branch(&proof).ok()
}

#[cfg(test)]
mod tests {
    use super::{Candidate, HeadCandidate, PolicyRequest, Request, envelope, rewrite_bounded};

    #[test]
    fn all_inspection_and_candidate_envelopes_require_named_fields() {
        assert!(envelope::<Request>(br#"[1,"a","b"]"#.as_slice()).is_none());
        assert!(envelope::<PolicyRequest>(br#"[1,"a","b","c"]"#.as_slice()).is_none());
        assert!(envelope::<Candidate>(br#"[1,"a","b","c","d","e"]"#.as_slice()).is_none());
        assert!(envelope::<HeadCandidate>(br#"[1,"a","b"]"#.as_slice()).is_none());
        for invalid in [
            r#"{"schema":1,"manifest":"a","m\u0061nifest":"b","lock":"c"}"#,
            r#"{"schema":1,"manifest":"a","lock":"b"} null"#,
        ] {
            assert!(envelope::<Request>(invalid.as_bytes()).is_none());
        }
    }

    #[test]
    fn wire_budget_includes_trailing_whitespace() {
        use std::io::Read;
        let data = br#"{"schema":1,"manifest":"m","lock":"l"}"#;
        let limit = 16 * 1024 * 1024 - data.len() as u64;
        let stream = |n| data.as_slice().chain(std::io::repeat(b' ').take(n));
        assert!(envelope::<Request>(stream(limit)).is_some());
        assert!(envelope::<Request>(stream(limit + 1)).is_none());
    }

    #[test]
    fn batch_limits_apply_to_final_size_and_original_offsets() {
        let source = "a -- aaa -- a";
        let edits = || vec![(&source[5..8], "b"), (&source[..1], "ccccc")];
        let expected = "ccccc -- b -- a";
        let output = rewrite_bounded(source, edits(), expected.len()).unwrap();
        assert_eq!(output, expected);
        assert!(rewrite_bounded(source, edits(), expected.len() - 1).is_none());
        let overlap = vec![(&source[5..8], "a"), (&source[6..7], "b")];
        assert!(rewrite_bounded(source, overlap, source.len()).is_none());
    }
}
