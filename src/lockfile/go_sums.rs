//! Read-only Go module checksum coverage. This never verifies archive contents.
pub mod leaf;
pub mod mvs;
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

// Parse once per declaration so that large release catalogs only compare
// integers. Follow x/mod/module.SplitPathVersion and CheckPathMajor, including
// the historical gopkg.in .v1 pseudo-version exception.
#[derive(Clone, Copy)]
pub(crate) enum PathMajor {
    Unversioned,
    Explicit(u64),
    LegacyOne,
    Invalid,
}

impl PathMajor {
    pub(crate) fn parse(path: &str) -> Self {
        let Some((_, leaf)) = path.rsplit_once('/') else {
            return Self::Unversioned;
        };
        if path.starts_with("gopkg.in/") {
            let stem = leaf.strip_suffix("-unstable").unwrap_or(leaf);
            let Some((_, number)) = stem.rsplit_once(".v") else {
                return Self::Invalid;
            };
            return match number {
                "0" if stem == leaf => Self::Explicit(0),
                "1" => Self::LegacyOne,
                _ => Self::number(number),
            };
        }
        match leaf.strip_prefix('v') {
            Some("1") => Self::Invalid,
            Some(digits)
                if !digits.is_empty()
                    && digits.bytes().all(|c| c.is_ascii_digit() || c == b'.') =>
            {
                Self::number(digits)
            }
            _ => Self::Unversioned,
        }
    }

    fn number(digits: &str) -> Self {
        if digits.starts_with('0') || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return Self::Invalid;
        }
        digits.parse().map_or(Self::Invalid, Self::Explicit)
    }

    pub(crate) fn accepts(self, release: &Version) -> bool {
        let incompatible = release.build.as_str() == "incompatible";
        if !release.build.is_empty() && !incompatible {
            return false;
        }
        match self {
            Self::Unversioned => release.major <= 1 || incompatible,
            Self::Explicit(n) => release.major == n,
            Self::LegacyOne => {
                release.major == 1
                    || ((release.major, release.minor, release.patch) == (0, 0, 0)
                        && !release.pre.is_empty())
            }
            Self::Invalid => false,
        }
    }
}

fn pin(path: &str, value: &str) -> Option<()> {
    if !module(path) || value.len() > 256 {
        return None;
    }
    let release = Version::parse(value.strip_prefix('v')?).ok()?;
    PathMajor::parse(path).accepts(&release).then_some(())
}

#[derive(Clone, Copy)]
enum Block {
    Require(usize),
    Tool(usize),
}

// A tool names a package, not a separately versioned dependency. Stop
// at the longest declared module prefix, including the local project.
fn required_tool(mut path: &str, root: &str, pins: &BTreeMap<&str, &str>) -> bool {
    loop {
        if path == root {
            return false;
        }
        if pins.contains_key(path) {
            return true;
        }
        let Some((parent, _)) = path.rsplit_once('/') else {
            return false;
        };
        path = parent;
    }
}

fn requirements(text: &str) -> Option<BTreeMap<&str, &str>> {
    let mut pins = BTreeMap::new();
    let mut tools = BTreeSet::new();
    let mut root = None;
    let mut go = None;
    let mut toolchain = None;
    let mut block = None;
    for line in text.lines() {
        let before_comment = line.split_once("//").map_or(line, |(left, _)| left);
        let code = before_comment.trim();
        if code.is_empty() {
            continue;
        }
        let mut fields = code.split_ascii_whitespace();
        let first = fields.next()?;
        if first == ")" {
            let empty = match block.take()? {
                Block::Require(before) => before == pins.len(),
                Block::Tool(before) => before == tools.len(),
            };
            if fields.next().is_some() || empty {
                return None;
            }
            continue;
        }
        if matches!(block, Some(Block::Tool(_))) || (block.is_none() && first == "tool") {
            let path = if block.is_some() {
                first
            } else {
                fields.next()?
            };
            if fields.next().is_some()
                || (before_comment.len() != line.len() && !before_comment.ends_with([' ', '\t']))
            {
                return None;
            }
            if path == "(" && block.is_none() {
                block = Some(Block::Tool(tools.len()));
            } else if !module(path)
                || !path.contains('/')
                || path.split('/').count() > 64
                || tools.len() >= 4096
                || !tools.insert(path)
            {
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
                if parts < 2 || version.major != 1 {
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
                block = Some(Block::Require(pins.len()));
                None
            }
            (None, "require", path) => Some((path, fields.next()?)),
            (Some(Block::Require(_)), path, value) => Some((path, value)),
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
    let root = root?;
    if block.is_some()
        || pins.is_empty()
        || pins.contains_key(root)
        || toolchain.is_some_and(|v| v.major != 1 || v < minimum)
        || (!tools.is_empty() && minimum.minor < 24)
        || !tools
            .into_iter()
            .all(|path| required_tool(path, root, &pins))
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
