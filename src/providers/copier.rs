//! Independent review of complete, bounded Copier output snapshots.
//! No YAML evaluation, template rendering, Git commands or script execution.
use semver::Version;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub struct File<'a> {
    pub path: &'a str,
    pub mode: u32,
    pub text: &'a str,
}

pub struct Approval<'a> {
    pub answers: &'a str,
    pub template: &'a str,
    pub current: &'a str,
    pub next: &'a str,
    pub original: [u8; 32],
    pub target: [u8; 32],
}

fn path(value: &str) -> bool {
    value.len() <= 1024
        && crate::git::valid_path(value)
        && value.split('/').all(|part| {
            part.len() <= 255
                && !part.ends_with('.')
                && !part.starts_with('-')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

fn scope(answers: &str) -> Result<&str, String> {
    let name = answers.rsplit('/').next().ok_or("missing answers file")?;
    let body = name
        .strip_suffix(".yml")
        .or_else(|| name.strip_suffix(".yaml"));
    if !path(answers)
        || !body.is_some_and(|s| {
            s == ".copier-answers"
                || s.strip_prefix(".copier-answers.")
                    .is_some_and(|label| !label.is_empty())
        })
    {
        return Err("invalid Copier answers file".into());
    }
    Ok(&answers[..answers.len() - name.len()])
}

fn frame(hash: &mut Sha256, value: &str) {
    hash.update((value.len() as u64).to_be_bytes());
    hash.update(value.as_bytes());
}

/// Hash sorted complete regular-file snapshots. The supervisor must obtain
/// the approved fingerprints independently of any untrusted generator.
pub fn fingerprint(answers: &str, files: &[File<'_>]) -> Result<[u8; 32], String> {
    let root = scope(answers)?;
    if !(1..=2048).contains(&files.len()) {
        return Err("invalid Copier file count".into());
    }
    let mut hash = Sha256::new();
    hash.update(b"renovo-copier-v1\0");
    frame(&mut hash, answers);
    let mut budget = 16 * 1024 * 1024_usize;
    let mut paths = BTreeSet::new();
    let mut previous = "";
    let mut found = false;
    for file in files {
        let name = file.path;
        budget = budget
            .checked_sub(file.text.len())
            .ok_or("Copier byte limit")?;
        if file.mode != 0o100644
            || name <= previous
            || !path(name)
            || !name.starts_with(root)
            || name.ends_with(".rej")
            || name.ends_with(".orig")
            || file.text.contains('\0')
            || file
                .text
                .lines()
                .any(|s| s.starts_with("<<<<<<<") || s.starts_with(">>>>>>>"))
            || !paths.insert(name.to_ascii_lowercase())
        {
            return Err("invalid Copier file or unresolved conflict".into());
        }
        if name == answers {
            found = true;
        } else if name
            .rsplit('/')
            .next()
            .is_some_and(|s| s.starts_with(".copier-answers"))
        {
            return Err("multiple Copier scopes".into());
        }
        frame(&mut hash, name);
        hash.update(file.mode.to_be_bytes());
        frame(&mut hash, file.text);
        previous = name;
    }
    if !found
        || paths
            .iter()
            .any(|p| p.match_indices('/').any(|(at, _)| paths.contains(&p[..at])))
    {
        return Err("incomplete or ambiguous Copier tree".into());
    }
    Ok(hash.finalize().into())
}

fn version(raw: &str) -> Option<Version> {
    Version::parse(raw.strip_prefix('v').unwrap_or(raw))
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

fn source(raw: &str) -> bool {
    let Some(project) = raw
        .strip_prefix("git+")
        .unwrap_or(raw)
        .strip_prefix("https://github.com/")
    else {
        return false;
    };
    path(project)
        && project.split('/').count() == 2
        && project.split('/').all(|p| !p.starts_with('.'))
}

fn answer<'a>(
    files: &[File<'a>],
    approval: &Approval<'_>,
    tag: &str,
) -> Result<(&'a str, &'a str), String> {
    let body = files
        .iter()
        .find(|f| f.path == approval.answers)
        .ok_or("missing answers")?
        .text;
    if body.len() > 64 * 1024 {
        return Err("oversized answers".into());
    }
    let mut keys = BTreeSet::new();
    let mut revision = None;
    let mut offset = 0;
    for raw in body.split_inclusive('\n') {
        let base = offset;
        offset += raw.len();
        let line = raw
            .strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix('\n'))
            .unwrap_or(raw);
        if line.contains('\r') {
            return Err("unsupported answer line ending".into());
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once(": ").ok_or("expected flat answers")?;
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || !keys.insert(key)
        {
            return Err("invalid answer key".into());
        }
        match key {
            "_src_path" if value == approval.template => {}
            "_commit" if value == tag => {
                let (start, end) = body.split_at(base + key.len() + 2);
                revision = Some((start, &end[value.len()..]));
            }
            _ if !key.starts_with('_')
                && !value.trim().is_empty()
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b)) => {}
            _ => return Err("unsupported Copier metadata".into()),
        }
    }
    if !keys.contains("_src_path") {
        return Err("missing template source".into());
    }
    revision.ok_or("missing Copier tag".into())
}

/// Verify an exact independently approved pair. No file or command is returned.
pub fn verify(
    before: &[File<'_>],
    after: &[File<'_>],
    approval: &Approval<'_>,
) -> Result<(), String> {
    if !source(approval.template)
        || approval.current.starts_with('v') != approval.next.starts_with('v')
        || version(approval.next).ok_or("invalid target tag")?
            <= version(approval.current).ok_or("invalid current tag")?
        || fingerprint(approval.answers, before)? != approval.original
        || fingerprint(approval.answers, after)? != approval.target
        || answer(before, approval, approval.current)? != answer(after, approval, approval.next)?
    {
        return Err("unapproved Copier output".into());
    }
    Ok(())
}
