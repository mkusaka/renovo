//! The actual Unity editor manager has two separate version/revision
//! declaration identities, not the historical local package manifest fixture.
//! A reviewed exact pair is a byte preview only, never publication authority.
use super::{Hit, hit};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, ops::Range};

const VERSION: &str = "m_EditorVersion";
const REVISION: &str = "m_EditorVersionWithRevision";
pub(crate) const HOLD: &str = "Unity editor requires reviewed version and revision pair";

pub(super) fn exact_manifest(path: &str) -> bool {
    path == "ProjectSettings/ProjectVersion.txt"
        || path.ends_with("/ProjectSettings/ProjectVersion.txt")
}

pub(crate) fn manifest(path: &str) -> bool {
    let mut components = path.rsplit('/');
    components.next().is_some_and(|name| {
        name.trim_end_matches([' ', '.'])
            .eq_ignore_ascii_case("ProjectVersion.txt")
    }) && components.next().is_some_and(|name| {
        name.trim_end_matches([' ', '.'])
            .eq_ignore_ascii_case("ProjectSettings")
    })
}

fn rows(source: &str) -> Result<BTreeMap<&'static str, Range<usize>>, String> {
    let mut result = BTreeMap::new();
    let mut offset = 0;
    for raw in source.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        for key in [VERSION, REVISION] {
            if let Some(value) = line
                .strip_prefix(key)
                .and_then(|tail| tail.strip_prefix(": "))
            {
                if value.is_empty()
                    || value.chars().any(char::is_control)
                    || result
                        .insert(key, offset + key.len() + 2..offset + line.len())
                        .is_some()
                {
                    return Err(HOLD.into());
                }
            } else if line
                .split_once(':')
                .is_some_and(|(name, _)| name.trim().eq_ignore_ascii_case(key))
            {
                return Err(HOLD.into());
            }
        }
        offset += raw.len();
    }
    Ok(result)
}

pub(super) fn extract(file: &str, source: &str) -> Result<Vec<Hit>, String> {
    Ok(rows(source)?
        .into_iter()
        .map(|(key, span)| hit(file, source, ("unity3d", "unity3d"), key, span))
        .collect())
}

fn number(raw: &str) -> Option<u64> {
    if raw.is_empty()
        || raw.len() > 16
        || !raw.bytes().all(|b| b.is_ascii_digit())
        || (raw.len() > 1 && raw.starts_with('0'))
    {
        return None;
    }
    raw.parse().ok().filter(|&value| value < 1u64 << 53)
}

fn label(raw: &str) -> Option<[u64; 5]> {
    let (position, stream) = raw.char_indices().find(|(_, ch)| matches!(ch, 'f' | 'c'))?;
    let (core, build) = raw.split_at(position);
    let mut parts = core.split('.');
    let result = [
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
        if stream == 'f' { 4 } else { 5 },
        number(build.get(1..)?)?,
    ];
    parts.next().is_none().then_some(result)
}

fn hex(raw: &str, length: usize) -> bool {
    raw.len() == length
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn sha(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    revision: String,
}
impl Release {
    fn value(&self) -> String {
        format!("{} ({})", self.version, self.revision)
    }
    fn valid(&self) -> bool {
        label(&self.version).is_some() && hex(&self.revision, 12)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    base: String,
    file: String,
    source: String,
    source_sha256: String,
    releases: Vec<Release>,
    catalog_sha256: String,
    target: Release,
}

#[derive(Serialize)]
pub struct Preview {
    schema: u8,
    base: String,
    file: String,
    source_sha256: String,
    catalog_sha256: String,
    current: Release,
    target: Release,
    new_sha256: String,
    new_source: String,
    executable: bool,
    full_config_supported: bool,
    artifact_complete: bool,
}

fn pair(source: &str, spans: &BTreeMap<&'static str, Range<usize>>) -> Option<Release> {
    let plain = source.get(spans.get(VERSION)?.clone())?;
    let full = source.get(spans.get(REVISION)?.clone())?;
    let revision = full
        .strip_prefix(plain)?
        .strip_prefix(" (")?
        .strip_suffix(')')?;
    let pair = Release {
        version: plain.into(),
        revision: revision.into(),
    };
    pair.valid().then_some(pair)
}

pub fn review(request: Request) -> Result<Preview, String> {
    if !matches!(request.base.len(), 40 | 64)
        || !hex(&request.base, request.base.len())
        || !crate::git::valid_path(&request.file)
        || !exact_manifest(&request.file)
        || request.source.len() > 64 * 1024
        || request
            .source
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\r' | '\n' | '\t'))
        || request.source_sha256 != sha(&request.source)
        || !(1..=4096).contains(&request.releases.len())
        || !request.target.valid()
    {
        return Err(HOLD.into());
    }
    let captured = serde_json::to_vec(&request.releases).map_err(|_| HOLD)?;
    if request.catalog_sha256 != format!("{:x}", Sha256::digest(captured)) {
        return Err(HOLD.into());
    }
    let mut observed = BTreeMap::new();
    for release in &request.releases {
        if !release.valid() || observed.insert(release.version.as_str(), release).is_some() {
            return Err(HOLD.into());
        }
    }
    let spans = rows(&request.source)?;
    let current = pair(&request.source, &spans).ok_or(HOLD)?;
    let old = label(&current.version).ok_or(HOLD)?;
    let next = label(&request.target.version).ok_or(HOLD)?;
    // Same numeric tuple stream/build changes have not been proven through
    // the pinned lookup update-kind grouping. Revision-only changes are
    // never authorized here. Require a strict later major/minor/patch tuple.
    if next[..3] <= old[..3]
        || observed.get(current.version.as_str()) != Some(&&current)
        || observed.get(request.target.version.as_str()) != Some(&&request.target)
    {
        return Err(HOLD.into());
    }
    let mut edits = [
        (spans[VERSION].clone(), request.target.version.clone()),
        (spans[REVISION].clone(), request.target.value()),
    ];
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    let mut new_source = request.source;
    for (span, replacement) in edits {
        new_source.replace_range(span, &replacement);
    }
    if pair(&new_source, &rows(&new_source)?) != Some(request.target.clone()) {
        return Err(HOLD.into());
    }
    Ok(Preview {
        schema: 1,
        base: request.base,
        file: request.file,
        source_sha256: request.source_sha256,
        catalog_sha256: request.catalog_sha256,
        current,
        target: request.target,
        new_sha256: sha(&new_source),
        new_source,
        executable: false,
        full_config_supported: false,
        artifact_complete: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(source: &str) -> Request {
        let releases = vec![
            Release {
                version: "2022.3.11f1".into(),
                revision: "abcdef123456".into(),
            },
            Release {
                version: "2022.3.12f1".into(),
                revision: "abcdee123456".into(),
            },
        ];
        Request {
            base: "1".repeat(40),
            file: "app/ProjectSettings/ProjectVersion.txt".into(),
            source: source.into(),
            source_sha256: sha(source),
            catalog_sha256: format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&releases).unwrap())
            ),
            target: releases[1].clone(),
            releases,
        }
    }

    #[test]
    fn pair_binds_true_lookup_identity_and_both_exact_values() {
        let source = "other: keep\r\nm_EditorVersionWithRevision: 2022.3.11f1 (abcdef123456)\r\nm_EditorVersion: 2022.3.11f1\r\n";
        let extracted = extract("app/ProjectSettings/ProjectVersion.txt", source).unwrap();
        assert_eq!(extracted.len(), 2);
        assert!(
            extracted
                .iter()
                .all(|row| row.dep.manager == "unity3d" && row.dep.datasource == "unity3d")
        );
        let out = review(request(source)).unwrap();
        assert_eq!(
            out.new_source,
            source
                .replace("2022.3.11f1", "2022.3.12f1")
                .replace("abcdef123456", "abcdee123456")
        );
        assert_eq!(out.new_sha256, sha(&out.new_source));
        assert!(!out.executable && !out.full_config_supported && !out.artifact_complete);
        for malformed in [
            source.replace(
                "m_EditorVersion: 2022.3.11f1",
                "m_EditorVersion: 2022.3.10f1",
            ),
            source.replace("m_EditorVersionWithRevision", "m_editOrVersionWithRevision"),
            source.replace("abcdef123456", "000000000000"),
            format!("{source}m_EditorVersion: 2022.3.11f1\n"),
        ] {
            assert!(review(request(&malformed)).is_err());
        }
    }

    #[test]
    fn numeric_stream_build_grammar_and_artifact_scope_do_not_guess() {
        assert!(label("2022.3.11f1") < label("2022.3.11f2"));
        assert!(label("2022.3.11f2") < label("2022.3.11c1"));
        for invalid in [
            "2022.3.11b1",
            "2022.03.11f1",
            "2022.3.011f1",
            "2022.3.11f01",
            "2022.3.11f1 (abc)",
            "2022.3.11f1x",
            "9007199254740992.1.1f1",
        ] {
            assert!(label(invalid).is_none(), "{invalid}");
        }
        assert!(manifest("x/PROJECTSETTINGS/ProjectVersion.txt."));
        assert!(!exact_manifest("x/PROJECTSETTINGS/ProjectVersion.txt."));
        assert!(!manifest("x/ProjectSettings/ProjectVersion.txt.backup"));
        assert!(!manifest("x/Packages/ProjectVersion.txt"));
    }
}
