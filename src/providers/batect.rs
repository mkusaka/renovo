//! Verify a reviewed pair of wrapper assets without interpreting either script.
use semver::Version;
use sha2::{Digest, Sha256};

/// The supervisor authenticates both versions and all associated hashes.
/// The two wrapper hashes cover complete files, including their line endings.
#[derive(Clone, Copy)]
pub struct Release<'a> {
    pub version: &'a str,
    pub jar: [u8; 32],
    pub unix: [u8; 32],
    pub windows: [u8; 32],
}

pub struct Approval<'a> {
    pub file: &'a str,
    pub current: Release<'a>,
    pub next: Release<'a>,
}

pub struct Pair {
    pub unix: String,
    pub windows: String,
}

fn version(value: &str) -> Option<Version> {
    Version::parse(value)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

fn matches_hash(data: &[u8], expected: [u8; 32]) -> bool {
    <[u8; 32]>::from(Sha256::digest(data)) == expected
}

fn declarations(release: Release<'_>) -> [String; 5] {
    let version = release.version;
    let checksum = format!("{:x}", sha2::digest::Output::<Sha256>::from(release.jar));
    [
        format!("    VERSION=\"{version}\""),
        format!("    CHECKSUM=\"${{BATECT_DOWNLOAD_CHECKSUM:-{checksum}}}\""),
        format!("set \"version={version}\""),
        format!("$Version='{version}'^"),
        format!(
            "$ExpectedChecksum = getValueOrDefault $env:BATECT_DOWNLOAD_CHECKSUM '{checksum}'^"
        ),
    ]
}

fn patch(
    text: &str,
    before: &[String],
    after: &[String],
    expected: [u8; 32],
) -> Result<String, String> {
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        if let Some(position) = before.iter().position(|marker| marker == body) {
            if position != index {
                return Err("unexpected wrapper declaration order".into());
            }
            output.push_str(&after[index]);
            output.push_str(&line[body.len()..]);
            index += 1;
        } else {
            output.push_str(line);
        }
    }
    if index != before.len() || !matches_hash(output.as_bytes(), expected) {
        return Err("wrapper differs from reviewed release".into());
    }
    Ok(output)
}

/// Reconstruct the exact approved release assets or return neither file.
/// The companion path is always the same directory's batect.cmd.
pub fn apply(
    file: &str,
    unix: &str,
    windows: &str,
    jar: &[u8],
    approval: &Approval<'_>,
) -> Result<Pair, String> {
    let current = approval.current;
    let next = approval.next;
    if file != approval.file
        || file.rsplit('/').next() != Some("batect")
        || !file.split('/').all(|s| {
            !matches!(s, "" | "." | "..")
                && !s.eq_ignore_ascii_case(".git")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
        || !(1..=524288).contains(&unix.len())
        || !(1..=524288).contains(&windows.len())
        || !(1..=268435456).contains(&jar.len())
        || current.jar == next.jar
        || version(next.version).ok_or("invalid new release")?
            <= version(current.version).ok_or("invalid prior release")?
        || !matches_hash(unix.as_bytes(), current.unix)
        || !matches_hash(windows.as_bytes(), current.windows)
        || !matches_hash(jar, next.jar)
    {
        return Err("invalid wrapper asset approval".into());
    }
    let before = declarations(current);
    let after = declarations(next);
    Ok(Pair {
        unix: patch(unix, &before[..2], &after[..2], next.unix)?,
        windows: patch(windows, &before[2..], &after[2..], next.windows)?,
    })
}
