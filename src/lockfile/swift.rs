//! Read-only preview of a narrow reviewed Swift exact-version pin update.
//! No SwiftPM, network lookup, revision authentication or Git write occurs.
use super::{Strict, review};
use crate::{Dependency, Group, providers, unique_json};
use regex::Regex;
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::LazyLock,
};

const BAD: &str = "invalid or unsupported Swift exact pin transaction";
const MAX: usize = 1024 * 1024;
const MAX_PINS: usize = 64;
type Files = BTreeMap<String, String>;

static TOOLS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^// swift-tools-version: [0-9]{1,3}\.[0-9]{1,3}(?:\.[0-9]{1,3})?$")
        .expect("Swift tools header")
});
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^name:[ \t]*"[A-Za-z0-9_-]{1,100}",$"#).expect("Swift package name")
});
static EXACT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^[ \t]*\.package\([ \t]*url:[ \t]*"(https://github\.com/[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+?)"[ \t]*,[ \t]*exact:[ \t]*"([0-9.]+)"[ \t]*\),?[ \t]*$"#,
    )
    .expect("literal exact Swift dependency")
});
static IDENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""identity"[ \t\r\n]*:[ \t\r\n]*"([a-z0-9_.-]+)""#).expect("Swift pin identity")
});
static REVISION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""revision"[ \t\r\n]*:[ \t\r\n]*"([0-9a-f]{40})""#).expect("Swift pin revision")
});
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""version"[ \t\r\n]*:[ \t\r\n]*"([0-9.]+)""#).expect("Swift pin version")
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    package: String,
    // Canonical normalized source identity, obtained by the reviewer.
    source: String,
    old_version: String,
    new_version: String,
    old_revision: String,
    new_revision: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    schema: u8,
    revision: String,
    #[serde(deserialize_with = "review::group")]
    group: Group,
    #[serde(deserialize_with = "review::files::<2, _>")]
    files: Files,
    // A caller-provided complete tracked path roster, not a Git attestation.
    tracked_paths: Vec<String>,
    #[serde(deserialize_with = "review::files::<2, _>")]
    source_sha256: Files,
    #[serde(deserialize_with = "review::files::<2, _>")]
    replacement_sha256: Files,
    #[serde(deserialize_with = "review::objects")]
    trusted: Vec<Receipt>,
}

fn hex(raw: &str, len: usize) -> bool {
    raw.len() == len
        && raw
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && raw.bytes().any(|b| b != b'0')
}

fn stable(raw: &str) -> Option<Version> {
    let parsed = Version::parse(raw).ok()?;
    (parsed.pre.is_empty()
        && parsed.build.is_empty()
        && parsed.to_string() == raw
        && [parsed.major, parsed.minor, parsed.patch]
            .into_iter()
            .all(|n| n <= i32::MAX as u64))
    .then_some(parsed)
}

fn component(raw: &str) -> bool {
    raw.len() <= 100
        && raw
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && raw.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        && !raw.contains("..")
}

fn project(url: &str) -> Option<(&str, &str)> {
    let raw = url.strip_prefix("https://github.com/")?;
    let name = raw.strip_suffix(".git").unwrap_or(raw);
    let (owner, repo) = name.split_once('/')?;
    (component(owner) && component(repo)).then_some((name, repo))
}

fn digest(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}

fn path(raw: &str) -> bool {
    raw.len() <= 512
        && crate::git::valid_path(raw)
        && raw.split('/').count() <= 32
        && raw.split('/').all(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            part.len() <= 128
                && part
                    .as_bytes()
                    .last()
                    .is_some_and(u8::is_ascii_alphanumeric)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                && !part.contains("..")
                && !part.eq_ignore_ascii_case(".swiftpm")
                && !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
                && !stem
                    .strip_prefix("com")
                    .or_else(|| stem.strip_prefix("lpt"))
                    .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        })
}

fn inventory(req: &Review) -> Option<(&str, &str)> {
    if !(2..=1024).contains(&req.tracked_paths.len())
        || req.files.len() != 2
        || req.source_sha256.len() != 2
        || req.replacement_sha256.len() != 2
    {
        return None;
    }
    let mut paths = BTreeMap::new();
    let mut alias_bytes = 2 * MAX;
    let mut manifest = None;
    let mut lock = None;
    for raw in &req.tracked_paths {
        // Reject aliases and case-colliding paths, including an alternate
        // Swift configuration/manifest outside the selected directory.
        if !path(raw) {
            return None;
        }
        let folded = raw.to_ascii_lowercase();
        for end in raw
            .match_indices('/')
            .map(|(end, _)| end)
            .chain(std::iter::once(raw.len()))
        {
            let exact = &raw[..end];
            let key = &folded[..end];
            let file = end == raw.len();
            if let Some((previous, was_file)) = paths.get(key) {
                // Only the same exact directory prefix may be repeated.
                if *previous != exact || *was_file || file {
                    return None;
                }
            } else {
                alias_bytes = alias_bytes.checked_sub(end.saturating_mul(2))?;
                paths.insert(key.to_owned(), (exact, file));
            }
        }
        let basename = raw.rsplit('/').next()?;
        let lower = basename.to_ascii_lowercase();
        if lower.starts_with("package.swift") || lower.starts_with("package@swift-") {
            if basename != "Package.swift" || manifest.replace(raw.as_str()).is_some() {
                return None;
            }
        } else if lower.ends_with("package.resolved")
            && (basename != "Package.resolved" || lock.replace(raw.as_str()).is_some())
        {
            return None;
        }
    }
    let manifest = manifest?;
    let lock = lock?;
    let directory = manifest.strip_suffix("Package.swift")?;
    if lock != format!("{directory}Package.resolved") {
        return None;
    }
    for selected in [manifest, lock] {
        let source = req.files.get(selected)?;
        if digest(source) != *req.source_sha256.get(selected)?
            || !hex(req.replacement_sha256.get(selected)?, 64)
        {
            return None;
        }
    }
    Some((manifest, lock))
}

struct Declaration<'a> {
    dep: Dependency,
    literal: Range<usize>,
    source: String,
    identity: &'a str,
}

// Admit only the complete, declarative, targetless Package(...) subset.
// Anything else requires a separate reviewed grammar, not Swift evaluation.
fn manifest<'a>(file: &str, source: &'a str) -> Option<Vec<Declaration<'a>>> {
    if source.len() > 256 * 1024
        || !source.is_ascii()
        || source
            .bytes()
            .any(|b| b.is_ascii_control() && !b"\t\r\n".contains(&b))
        || source.replace("\r\n", "").contains('\r')
    {
        return None;
    }
    let mut offset = 0;
    let mut lines = source.split_inclusive('\n').filter_map(|line| {
        let start = offset;
        offset += line.len();
        let line = line.trim_end_matches(['\r', '\n']);
        (!line.trim().is_empty()).then_some((start, line))
    });
    if !TOOLS.is_match(lines.next()?.1.trim())
        || lines.next()?.1.trim() != "import PackageDescription"
        || lines.next()?.1.trim() != "let package = Package("
        || !NAME.is_match(lines.next()?.1.trim())
        || lines.next()?.1.trim() != "dependencies: ["
    {
        return None;
    }
    let mut result = Vec::new();
    let mut names = BTreeSet::new();
    let mut identities = BTreeSet::new();
    let mut previous_comma = true;
    loop {
        let (start, line) = lines.next()?;
        if matches!(line.trim(), "]" | "],") {
            break;
        }
        if !previous_comma {
            return None;
        }
        previous_comma = line.trim_end().ends_with(',');
        let caps = EXACT.captures(line)?;
        let (name, identity) = project(caps.get(1)?.as_str())?;
        let literal = caps.get(2)?;
        stable(literal.as_str())?;
        let canonical = name.to_ascii_lowercase();
        if result.len() >= MAX_PINS
            || !names.insert(canonical.clone())
            || !identities.insert(identity.to_ascii_lowercase())
        {
            return None;
        }
        result.push(Declaration {
            dep: Dependency {
                manager: "swift".into(),
                datasource: "github-tags".into(),
                name: name.into(),
                file: file.into(),
                current: literal.as_str().into(),
            },
            literal: start + literal.start()..start + literal.end(),
            source: format!("https://github.com/{canonical}"),
            identity,
        });
    }
    if result.is_empty() || lines.next()?.1.trim() != ")" || lines.next().is_some() {
        return None;
    }
    // The generic native extractor must see precisely the same declaration roster.
    (providers::extract(file, source)
        .ok()?
        .iter()
        .eq(result.iter().map(|row| &row.dep)))
    .then_some(result)
}

struct Pin<'a> {
    source: String,
    identity: String,
    version: &'a str,
    revision: &'a str,
    version_span: Range<usize>,
    revision_span: Range<usize>,
}

fn exact_keys(value: &Value, keys: &[&str]) -> bool {
    value.as_object().is_some_and(|map| {
        map.len() == keys.len() && keys.iter().all(|candidate| map.contains_key(*candidate))
    })
}

// Strict JSON parsing has already established syntactic validity and the
// root permits only scalar metadata and a pins array. Return exactly the
// immediate pin object spans, respecting escaped string delimiters.
fn pin_spans(source: &str) -> Option<Vec<Range<usize>>> {
    let mut depth = 0usize;
    let mut start = 0;
    let mut string = false;
    let mut escaped = false;
    let mut result = Vec::new();
    for (index, byte) in source.bytes().enumerate() {
        if string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                string = false;
            }
        } else if byte == b'"' {
            string = true;
        } else if byte == b'{' {
            if depth == 1 {
                start = index;
            }
            depth = depth.checked_add(1)?;
        } else if byte == b'}' {
            if depth == 2 {
                if result.len() >= MAX_PINS {
                    return None;
                }
                result.push(start..index + 1);
            }
            depth = depth.checked_sub(1)?;
        }
    }
    (depth == 0 && !string && !escaped).then_some(result)
}

fn raw_field<'a>(
    source: &'a str,
    span: Range<usize>,
    matcher: &Regex,
    expected: &str,
) -> Option<(&'a str, Range<usize>)> {
    let mut captures = matcher.captures_iter(source.get(span.clone())?);
    let found = captures.next()?.get(1)?;
    if captures.next().is_some() || found.as_str() != expected {
        return None;
    }
    let field = span.start + found.start()..span.start + found.end();
    Some((source.get(field.clone())?, field))
}

fn lock(source: &str) -> Option<Vec<Pin<'_>>> {
    if source.len() > MAX || !source.is_ascii() {
        return None;
    }
    let Strict(data) = serde_json::from_str::<Strict>(source).ok()?;
    match data.get("version")?.as_u64()? {
        2 if exact_keys(&data, &["pins", "version"]) => {}
        3 if exact_keys(&data, &["pins", "version", "originHash"])
            && hex(data.get("originHash")?.as_str()?, 64) => {}
        _ => return None,
    }
    let pins = data.get("pins")?.as_array()?;
    let spans = pin_spans(source)?;
    if pins.is_empty() || pins.len() != spans.len() {
        return None;
    }
    let mut names = BTreeSet::new();
    let mut identities = BTreeSet::new();
    let mut result = Vec::new();
    for (row, span) in pins.iter().zip(spans) {
        let Strict(raw) = serde_json::from_str::<Strict>(source.get(span.clone())?).ok()?;
        if &raw != row
            || !exact_keys(row, &["identity", "kind", "location", "state"])
            || row.get("kind")?.as_str()? != "remoteSourceControl"
            || !exact_keys(row.get("state")?, &["revision", "version"])
        {
            return None;
        }
        let (name, repo) = project(row.get("location")?.as_str()?)?;
        let name = name.to_ascii_lowercase();
        let identity = row.get("identity")?.as_str()?.to_owned();
        if identity != repo.to_ascii_lowercase()
            || !names.insert(name.clone())
            || !identities.insert(identity.clone())
        {
            return None;
        }
        let (_, identity_span) = raw_field(source, span.clone(), &IDENTITY, &identity)?;
        // The fixed artifact updater finds the pin's opening brace before
        // the literal identity. Hold a reordered state block ahead of it.
        if source
            .get(span.start + 1..identity_span.start)?
            .contains('{')
        {
            return None;
        }
        let (version, version_span) = raw_field(
            source,
            span.clone(),
            &VERSION,
            row["state"]["version"].as_str()?,
        )?;
        let (revision, revision_span) =
            raw_field(source, span, &REVISION, row["state"]["revision"].as_str()?)?;
        stable(version)?;
        if !hex(revision, 40) {
            return None;
        }
        result.push(Pin {
            source: format!("https://github.com/{name}"),
            identity,
            version,
            revision,
            version_span,
            revision_span,
        });
    }
    Some(result)
}

fn splice(source: &str, mut edits: Vec<(Range<usize>, &str)>) -> Option<String> {
    edits.sort_unstable_by_key(|(range, _)| range.start);
    let mut result = String::with_capacity(source.len());
    let mut end = 0;
    for (range, replacement) in edits {
        if range.is_empty() {
            return None;
        }
        result.push_str(source.get(end..range.start)?);
        source.get(range.clone())?;
        result.push_str(replacement);
        end = range.end;
    }
    result.push_str(source.get(end..)?);
    Some(result)
}

fn propose(req: &Review) -> Option<Files> {
    let (manifest_file, lock_file) = inventory(req)?;
    let source = req.files.get(manifest_file)?;
    let raw_lock = req.files.get(lock_file)?;
    let declarations = manifest(manifest_file, source)?;
    let pins = lock(raw_lock)?;
    if declarations.len() != pins.len()
        || !(1..=MAX_PINS).contains(&req.group.updates.len())
        || req.trusted.len() != req.group.updates.len()
    {
        return None;
    }
    let pin_by_source: BTreeMap<_, _> = pins.iter().map(|pin| (pin.source.as_str(), pin)).collect();
    // Demand a complete bijection, including untouched declarations.
    for decl in &declarations {
        let pin = pin_by_source.get(decl.source.as_str())?;
        if pin.identity != decl.identity.to_ascii_lowercase() || pin.version != decl.dep.current {
            return None;
        }
    }
    let mut by_name: BTreeMap<_, _> = declarations
        .iter()
        .map(|decl| (decl.dep.name.as_str(), decl))
        .collect();
    let mut receipts: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|receipt| (receipt.package.as_str(), receipt))
        .collect();
    if receipts.len() != req.trusted.len() {
        return None;
    }
    let mut source_edits = Vec::new();
    let mut lock_edits = Vec::new();
    let mut expected = BTreeMap::new();
    for update in &req.group.updates {
        let decl = by_name.remove(update.dep.name.as_str())?;
        let receipt = receipts.remove(update.dep.name.as_str())?;
        let pin = pin_by_source.get(decl.source.as_str())?;
        if update.dep != decl.dep
            || stable(&update.dep.current)? >= stable(&update.next)?
            || receipt.source != decl.source
            || receipt.old_version != pin.version
            || receipt.new_version != update.next
            || receipt.old_revision != pin.revision
            || !hex(&receipt.new_revision, 40)
            || receipt.new_revision == receipt.old_revision
        {
            return None;
        }
        source_edits.push((decl.literal.clone(), update.next.as_str()));
        lock_edits.push((pin.version_span.clone(), update.next.as_str()));
        lock_edits.push((pin.revision_span.clone(), receipt.new_revision.as_str()));
        expected.insert(
            decl.source.as_str(),
            (update.next.as_str(), receipt.new_revision.as_str()),
        );
    }
    if !receipts.is_empty() {
        return None;
    }
    let new_source = splice(source, source_edits)?;
    let new_lock = splice(raw_lock, lock_edits)?;
    if digest(&new_source) != *req.replacement_sha256.get(manifest_file)?
        || digest(&new_lock) != *req.replacement_sha256.get(lock_file)?
    {
        return None;
    }
    let after_decls = manifest(manifest_file, &new_source)?;
    let after_pins = lock(&new_lock)?;
    if after_decls.len() != declarations.len() || after_pins.len() != pins.len() {
        return None;
    }
    for (after, before) in after_decls.iter().zip(&declarations) {
        let version = expected
            .get(before.source.as_str())
            .map_or(before.dep.current.as_str(), |(version, _)| *version);
        let mut expected_dep = before.dep.clone();
        expected_dep.current = version.into();
        if after.dep != expected_dep
            || after.source != before.source
            || after.identity != before.identity
        {
            return None;
        }
    }
    for (after, before) in after_pins.iter().zip(&pins) {
        let (version, revision) = expected
            .get(before.source.as_str())
            .copied()
            .unwrap_or((before.version, before.revision));
        if after.source != before.source
            || after.identity != before.identity
            || after.version != version
            || after.revision != revision
        {
            return None;
        }
    }
    Some(Files::from([
        (manifest_file.into(), new_source),
        (lock_file.into(), new_lock),
    ]))
}

/// Return an exact source+lock preview. The receipt and path roster are
/// caller-attested inputs; neither authenticates a remote Git object nor
/// establishes SwiftPM's dependency graph, origin hash or lock acceptance.
pub fn verify(bytes: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    if bytes.len() > 16 * MAX
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !hex(base, base.len())
    {
        return Err(BAD);
    }
    let req: Review = unique_json::from_object(bytes).map_err(|_| BAD)?;
    if req.schema != 1 || req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    propose(&req).ok_or(BAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_pin_spans_and_nonoverlapping_edits_preserve_original_bytes() {
        let source = r#"{"pins":[{"identity":"a","quoted":"{}\\\"","state":{"version":"1.0.0"}},{"identity":"b"}],"version":2}"#;
        let spans = pin_spans(source).unwrap();
        assert_eq!(spans.len(), 2);
        assert!(source[spans[0].clone()].starts_with(r#"{"identity":"a""#));
        assert_eq!(&source[spans[1].clone()], r#"{"identity":"b"}"#);
        assert_eq!(
            splice("abcde", vec![(1..2, "X"), (3..4, "Y")]),
            Some("aXcYe".into())
        );
        assert!(splice("abcde", vec![(1..3, "X"), (2..4, "Y")]).is_none());
        assert!(splice("abcde", vec![(1..12, "X")]).is_none());
        assert!(splice("abcde", vec![(1..1, "X")]).is_none());
    }
}
