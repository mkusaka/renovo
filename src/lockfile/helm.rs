//! Read-only consistency of a deliberately strict standalone Helm v3
//! app chart (= apiVersion v2) with exact dependency pins and Chart.lock.
//! No Helm invocation, archive verification, registry request, write or
//! publication. The digest alone is not an artifact hash.
pub mod pair;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported Helm Chart.lock";
const MAX: usize = 256 * 1024;
const MAX_ROWS: usize = 128;

/// Field order is part of Helm v3's Go JSON digest. All admitted strings
/// are a restricted ASCII subset, so Go's HTML escaping does not differ
/// from serde_json in this shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Dependency<'a> {
    name: &'a str,
    version: &'a str,
    repository: &'a str,
}

fn digest(requested: &[Dependency<'_>], locked: &[Dependency<'_>]) -> Option<String> {
    let json = serde_json::to_vec(&(requested, locked)).ok()?;
    Some(format!("sha256:{:x}", Sha256::digest(json)))
}

fn sha(source: &str) -> String {
    format!("{:x}", Sha256::digest(source.as_bytes()))
}

fn name(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte))
        // Avoid YAML 1.1 implicit scalar spellings and ambiguous aliases.
        && !matches!(value, "y" | "n" | "yes" | "no" | "true" | "false" | "on" | "off" | "null")
}

fn stable(value: &str) -> bool {
    value.len() <= 64
        && semver::Version::parse(value).is_ok_and(|version| {
            version.pre.is_empty()
                && version.build.is_empty()
                && version.to_string() == value
                && [version.major, version.minor, version.patch]
                    .into_iter()
                    .all(|number| number <= i32::MAX as u64)
        })
}

fn domain(value: &str) -> bool {
    value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && part.as_bytes()[0].is_ascii_alphanumeric()
                && part.as_bytes()[part.len() - 1].is_ascii_alphanumeric()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

fn repository(value: &str, explicit_authority: bool) -> bool {
    value.len() <= 512
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b":/._-".contains(&byte))
        && url::Url::parse(value).is_ok_and(|url| {
            url.scheme() == "https"
                && matches!(url.host(), Some(url::Host::Domain(host)) if domain(host))
                && url.username().is_empty()
                && url.password().is_none()
                && (url.port().is_none()
                    || (explicit_authority && url.port().is_some_and(|port| port != 0)))
                && url.query().is_none()
                && url.fragment().is_none()
                && url.as_str() == value
                && {
                    let path = url.path().strip_suffix('/').unwrap_or(url.path());
                    path.is_empty()
                        || path
                            .split('/')
                            .skip(1)
                            .all(|part| !part.is_empty() && !matches!(part, "." | ".."))
                }
        })
}

fn field(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(": ")?;
    (!key.is_empty()
        && key.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && !value.is_empty()
        && value == value.trim()
        && !value.contains(" #"))
    .then_some((key, value))
}

// Exact plain block subset: no tabs, non-ASCII, inline comments,
// directives, anchors, alternate documents, folding or flow mappings.
// Full-line comments and truly blank lines are irrelevant to this digest.
fn lines(source: &str) -> Option<Vec<&str>> {
    if source.len() > MAX || !source.ends_with('\n') || source.contains('\r') {
        return None;
    }
    let mut lines = Vec::new();
    for raw in source.lines() {
        if raw.len() > 1024
            || raw.bytes().any(|byte| !(b' '..=b'~').contains(&byte))
            || raw.ends_with(' ')
            || lines.len() >= 1024
        {
            return None;
        }
        if !raw.is_empty() && !raw.trim_start_matches(' ').starts_with('#') {
            lines.push(raw);
        }
    }
    Some(lines)
}

fn row<'a>(fields: &BTreeMap<&str, &'a str>, explicit_authority: bool) -> Option<Dependency<'a>> {
    if fields.len() != 3 {
        return None;
    }
    let name_value = *fields.get("name")?;
    let version = *fields.get("version")?;
    let repository_value = *fields.get("repository")?;
    if !name(name_value) || !stable(version) || !repository(repository_value, explicit_authority) {
        return None;
    }
    Some(Dependency {
        name: name_value,
        version,
        repository: repository_value,
    })
}

// Helm's own lock serializer uses an indentationless sequence; commonly
// authored Chart.yaml uses exactly two added spaces. Accept either style,
// consistently, without interpreting the rest of YAML.
fn dependencies<'a>(
    lines: &[&'a str],
    mut at: usize,
    explicit_authority: bool,
) -> Option<(Vec<Dependency<'a>>, usize)> {
    let (marker, continuation) = if lines.get(at)?.starts_with("- ") {
        ("- ", "  ")
    } else if lines.get(at)?.starts_with("  - ") {
        ("  - ", "    ")
    } else {
        return None;
    };
    let mut dependencies = Vec::new();
    let mut names = BTreeSet::new();
    while let Some(first) = lines.get(at).and_then(|line| line.strip_prefix(marker)) {
        if dependencies.len() >= MAX_ROWS {
            return None;
        }
        let (key, value) = field(first)?;
        let mut fields = BTreeMap::from([(key, value)]);
        at += 1;
        while let Some(next) = lines.get(at) {
            if next.starts_with(marker) {
                break;
            }
            let Some(next) = next.strip_prefix(continuation) else {
                break;
            };
            let (key, value) = field(next)?;
            if fields.insert(key, value).is_some() || fields.len() > 3 {
                return None;
            }
            at += 1;
        }
        let dep = row(&fields, explicit_authority)?;
        if !names.insert(dep.name) {
            return None;
        }
        dependencies.push(dep);
    }
    (!dependencies.is_empty()).then_some((dependencies, at))
}

struct Document<'a> {
    fields: BTreeMap<&'a str, &'a str>,
    dependencies: Vec<Dependency<'a>>,
}

fn document(source: &str, explicit_authority: bool) -> Option<Document<'_>> {
    let lines = lines(source)?;
    let mut at = 0;
    let mut fields = BTreeMap::new();
    let mut deps = None;
    while let Some(&line) = lines.get(at) {
        if line.starts_with(' ') {
            return None;
        }
        at += 1;
        if line == "dependencies:" {
            if deps.is_some() {
                return None;
            }
            let (rows, end) = dependencies(&lines, at, explicit_authority)?;
            deps = Some(rows);
            at = end;
        } else {
            let (key, value) = field(line)?;
            if fields.len() >= 3 || fields.insert(key, value).is_some() {
                return None;
            }
        }
    }
    Some(Document {
        fields,
        dependencies: deps?,
    })
}

fn chart(source: &str, explicit_authority: bool) -> Option<Vec<Dependency<'_>>> {
    let doc = document(source, explicit_authority)?;
    if doc.fields.len() != 3
        || doc.fields.get("apiVersion") != Some(&"v2")
        || !name(doc.fields.get("name")?)
        || !stable(doc.fields.get("version")?)
    {
        return None;
    }
    Some(doc.dependencies)
}

fn decimal(value: &str, width: usize) -> Option<u32> {
    if value.len() != width || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn time(value: &str) -> Option<()> {
    // The annotation is not hashed, but this narrow inspector still
    // requires a quoted, representable RFC3339 generated value.
    let text = value.strip_prefix('"')?.strip_suffix('"')?;
    let (date, rest) = text.split_once('T')?;
    let mut fields = date.split('-');
    let year = decimal(fields.next()?, 4)?;
    let month = decimal(fields.next()?, 2)?;
    let day = decimal(fields.next()?, 2)?;
    if fields.next().is_some() || year == 0 || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let maximum = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day == 0 || day > maximum {
        return None;
    }
    if rest.len() < 9 || !rest.is_ascii() {
        return None;
    }
    let (clock, suffix) = rest.split_at(8);
    let mut fields = clock.split(':');
    let hour = decimal(fields.next()?, 2)?;
    let minute = decimal(fields.next()?, 2)?;
    let second = decimal(fields.next()?, 2)?;
    if fields.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let suffix = if let Some(rest) = suffix.strip_prefix('.') {
        let count = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&count) {
            return None;
        }
        &rest[count..]
    } else {
        suffix
    };
    if suffix == "Z" {
        return Some(());
    }
    let offset = suffix.strip_prefix(['+', '-'])?;
    let (hour, minute) = offset.split_once(':')?;
    (decimal(hour, 2)? <= 23 && decimal(minute, 2)? <= 59).then_some(())
}

struct Lock<'a> {
    rows: Vec<Dependency<'a>>,
    digest: &'a str,
    generated: &'a str,
}

fn lock(source: &str, explicit_authority: bool) -> Option<Lock<'_>> {
    let doc = document(source, explicit_authority)?;
    let digest = *doc.fields.get("digest")?;
    let hex = digest.strip_prefix("sha256:")?;
    if doc.fields.len() != 2
        || hex.len() != 64
        || !hex
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return None;
    }
    let generated = *doc.fields.get("generated")?;
    time(generated)?;
    Some(Lock {
        rows: doc.dependencies,
        digest,
        generated,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    chart: String,
    lock: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Report {
    schema: u8,
    dependencies: usize,
    chart_sha256: String,
    lock_sha256: String,
    digest: String,
    consistent: bool,
    artifact_verified: bool,
}

/// Validate complete exact requested/locked row identity, preserved order,
/// and the pinned Helm digest. Scope excludes ranges and any auxiliary
/// dependency metadata, archive or repository resolution.
pub fn inspect(input: impl Read) -> Result<Report, &'static str> {
    let request: Request = crate::unique_json::read_object(input, 2 * 1024 * 1024).ok_or(BAD)?;
    if request.schema != 1 {
        return Err(BAD);
    }
    let requested = chart(&request.chart, false).ok_or(BAD)?;
    let locked = lock(&request.lock, false).ok_or(BAD)?;
    let calculated = digest(&requested, &locked.rows).ok_or(BAD)?;
    if requested != locked.rows || calculated != locked.digest {
        return Err(BAD);
    }
    Ok(Report {
        schema: 1,
        dependencies: requested.len(),
        chart_sha256: sha(&request.chart),
        lock_sha256: sha(&request.lock),
        digest: calculated,
        consistent: true,
        artifact_verified: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_helm_source_hash_vector_and_order() {
        // Official Helm v3.19.0 internal/resolver/resolver_test.go.
        // The pure hash is also tested against an HTTP source fixture,
        // although this inspector's admitted repository grammar is HTTPS.
        let upstream = [Dependency {
            name: "alpine",
            version: "0.1.0",
            repository: "http://localhost:8879/charts",
        }];
        assert_eq!(
            digest(&upstream, &upstream).unwrap(),
            "sha256:fb239e836325c5fa14b29d1540a13b7d3ba13151b67fe719f820e0ef6d66aaaf"
        );
        let a = Dependency {
            name: "fixture-a",
            version: "1.0.0",
            repository: "https://charts.example.invalid/stable",
        };
        let b = Dependency {
            name: "fixture-b",
            version: "2.0.1",
            repository: a.repository,
        };
        let original = [a, b];
        let updated = [
            Dependency {
                name: original[0].name,
                version: "1.1.0",
                repository: original[0].repository,
            },
            Dependency {
                name: original[1].name,
                version: original[1].version,
                repository: original[1].repository,
            },
        ];
        assert_eq!(
            digest(&original, &original).unwrap(),
            "sha256:8992d54234999fba026cb2c1eeba2c021fc2fec3d128428c67a4c268dd920b5b"
        );
        assert_eq!(
            digest(&updated, &updated).unwrap(),
            "sha256:f9b75f9830a70904138e28403b0fece49e649b65736848fe3b514225a16d549e"
        );
        assert_eq!(
            digest(&updated, &original).unwrap(),
            "sha256:fbbd2fc4790172b6e88866b44c000dc746819ec553a32b4e7aedbafe438e4b85"
        );
        let reversed = [original[1], original[0]];
        assert_eq!(
            digest(&original, &reversed).unwrap(),
            "sha256:0290b0d1653e210526bfa9dc95e08d804902de0855a135b6299e05803fdc94b7"
        );
        let ranged = [
            Dependency {
                version: "^1.0.0",
                ..original[0]
            },
            original[1],
        ];
        assert_eq!(
            digest(&ranged, &original).unwrap(),
            "sha256:019a5c097e4daa5ed19a8008b0e9559f431fe8c87d877bda19c62b4ed3472c0b"
        );
    }

    #[test]
    fn repository_authority_and_row_bounds_are_literal() {
        for repository_value in [
            "https://charts.example.invalid/",
            "https://charts.example.invalid/stable",
            "https://charts.example.invalid/stable/",
        ] {
            assert!(repository(repository_value, false), "{repository_value}");
        }
        for repository_value in [
            "https://charts.example.invalid",
            "http://charts.example.invalid/stable",
            "https://charts.example.invalid./stable",
            "https://CHARTS.example.invalid/stable",
            "https://charts.example.invalid//stable",
            "https://charts.example.invalid/a/../stable",
            "https://charts.example.invalid/a%2fb",
            "https://charts.example.invalid:8443/stable",
            "https://127.0.0.1/stable",
            "https://user@charts.example.invalid/stable",
            "https://charts.example.invalid/stable?query=x",
        ] {
            assert!(!repository(repository_value, false), "{repository_value}");
        }
        let mut source =
            String::from("apiVersion: v2\nname: fixture\nversion: 1.0.0\ndependencies:\n");
        for i in 0..MAX_ROWS {
            source.push_str(&format!(
                "  - name: chart-{i}\n    version: 1.0.0\n    repository: https://charts.example.invalid/stable\n"
            ));
        }
        assert_eq!(chart(&source, false).unwrap().len(), MAX_ROWS);
        source.push_str("  - name: overflow\n    version: 1.0.0\n    repository: https://charts.example.invalid/stable\n");
        assert!(chart(&source, false).is_none());
    }

    #[test]
    fn timestamp_is_bounded_rfc3339_without_normalizing_digest() {
        for value in [
            "\"2022-01-20T17:48:47.610371241+01:00\"",
            "\"2024-02-29T23:59:59Z\"",
            "\"2026-12-31T00:00:00-09:30\"",
        ] {
            assert!(time(value).is_some(), "{value}");
        }
        for value in [
            "2026-01-01T00:00:00Z",
            "\"2026-02-29T00:00:00Z\"",
            "\"2024-04-31T00:00:00Z\"",
            "\"2024-12-01T24:00:00Z\"",
            "\"2024-12-01T00:00:60Z\"",
            "\"2024-12-01T00:00:00.1234567890Z\"",
            "\"2024-12-01T00:00:00+24:00\"",
        ] {
            assert!(time(value).is_none(), "{value}");
        }
    }
}
