//! Read-only Go module checksum coverage. This never verifies archive contents.
use crate::planner::numeric_pin;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use semver::Version;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported Go checksum evidence";

#[derive(Debug, serde::Serialize)]
pub struct Report {
    schema: u8,
    requirements: usize,
    checksum_rows: usize,
    both: usize,
    go_mod_only: usize,
    zip_only: usize,
    missing: usize,
    complete: bool,
}

fn module(path: &str) -> bool {
    path.len() <= 512
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && !segment.starts_with('.')
                && !segment.ends_with('.')
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_.~-".contains(&byte))
        })
}

fn pin(path: &str, value: &str) -> Option<()> {
    if !module(path) || value.len() > 256 {
        return None;
    }
    let release = Version::parse(value.strip_prefix('v')?).ok()?;
    (release.build.is_empty() || release.build.as_str() == "incompatible").then_some(())
}

fn requirements(text: &str) -> Option<BTreeMap<&str, &str>> {
    let mut pins = BTreeMap::new();
    let mut root = None;
    let mut go = None;
    let mut toolchain = None;
    let mut block = None;
    for line in text.lines() {
        let code = line.split_once("//").map_or(line, |(left, _)| left).trim();
        if code.is_empty() {
            continue;
        }
        let mut fields = code.split_ascii_whitespace();
        let first = fields.next()?;
        if block.is_some() && first == ")" {
            if fields.next().is_some() || block.take()? == pins.len() {
                return None;
            }
            continue;
        }
        let second = fields.next()?;
        let requirement = match (block, first, second) {
            (None, "module", id) if module(id) && root.is_none() => {
                root = Some(id);
                None
            }
            (None, "go", raw) if go.is_none() => {
                let (version, parts) = numeric_pin(raw)?;
                if parts < 2 {
                    return None;
                }
                go = Some(version);
                None
            }
            (None, "toolchain", raw) if toolchain.is_none() => {
                let (version, 3) = numeric_pin(raw.strip_prefix("go")?)? else {
                    return None;
                };
                toolchain = Some(version);
                None
            }
            (None, "require", "(") => {
                block = Some(pins.len());
                None
            }
            (None, "require", path) => Some((path, fields.next()?)),
            (Some(_), path, value) => Some((path, value)),
            _ => return None,
        };
        if fields.next().is_some() {
            return None;
        }
        if let Some((path, value)) = requirement {
            pin(path, value)?;
            if pins.len() >= 16384 || pins.insert(path, value).is_some() {
                return None;
            }
        }
    }
    let minimum = go?;
    if block.is_some()
        || pins.is_empty()
        || pins.contains_key(root?)
        || toolchain.is_some_and(|v| v < minimum)
    {
        return None;
    }
    Some(pins)
}

fn audit(manifest: &str, lock: &str) -> Option<Report> {
    let pins = requirements(manifest)?;
    let mut seen = BTreeSet::new();
    for line in lock.lines() {
        let mut fields = line.split_ascii_whitespace();
        let path = fields.next()?;
        let raw = fields.next()?;
        let digest = fields.next()?.strip_prefix("h1:")?;
        let mut bytes = [0u8; 32];
        if fields.next().is_some()
            || digest.len() != 44
            || STANDARD.decode_slice(digest, &mut bytes).ok()? != 32
        {
            return None;
        }
        let version = raw.strip_suffix("/go.mod");
        let value = version.unwrap_or(raw);
        pin(path, value)?;
        if seen.len() >= 65536 || !seen.insert((path, value, version.is_some())) {
            return None;
        }
    }
    let mut report = Report {
        schema: 1,
        requirements: pins.len(),
        checksum_rows: seen.len(),
        both: 0,
        go_mod_only: 0,
        zip_only: 0,
        missing: 0,
        complete: false,
    };
    for (path, value) in pins {
        match (
            seen.contains(&(path, value, false)),
            seen.contains(&(path, value, true)),
        ) {
            (true, true) => report.both += 1,
            (true, false) => report.zip_only += 1,
            (false, true) => report.go_mod_only += 1,
            (false, false) => report.missing += 1,
        }
    }
    report.complete = report.both == report.requirements;
    Some(report)
}

pub fn inspect(manifest: &str, lock: &str) -> Result<Report, &'static str> {
    if manifest.len() > 1024 * 1024
        || lock.len() > 8 * 1024 * 1024
        || [manifest, lock].iter().any(|s| {
            s.bytes()
                .any(|b| b.is_ascii_control() && !matches!(b, b'\n' | b'\t'))
                || s.lines().any(|line| line.len() > 4096)
        })
    {
        return Err(BAD);
    }
    audit(manifest, lock).ok_or(BAD)
}

pub fn read_report(input: impl Read) -> Result<Report, &'static str> {
    let (manifest, lock) = super::graph::read(input).ok_or(BAD)?;
    inspect(&manifest, &lock)
}
