//! Read-only checks for one unambiguous RubyGems graph. No Ruby evaluation.
use crate::planner::numeric_pin;
use semver::Version;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported Bundler graph";

#[derive(Debug, serde::Serialize)]
pub struct Report {
    schema: u8,
    direct: usize,
    unversioned: usize,
    platform_without_spec: usize,
    specs: usize,
    edges: usize,
}

fn name(value: &str) -> Option<&str> {
    ((1..=128).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && value != "bundler")
        .then_some(value)
}

fn version(value: &str) -> Option<Version> {
    let (v, n) = numeric_pin(value)?;
    (n == 3).then_some(v)
}

fn satisfies(v: &Version, requirement: &str) -> bool {
    if requirement.is_empty() {
        return true;
    }
    let mut terms = requirement.split(", ");
    let valid = terms.by_ref().take(2).all(|term| {
        let Some((op, raw)) = term.split_once(' ') else {
            return false;
        };
        let Some((bound, n)) = numeric_pin(raw) else {
            return false;
        };
        match op {
            "=" => v == &bound,
            "!=" => v != &bound,
            ">" => v > &bound,
            "<" => v < &bound,
            ">=" => v >= &bound,
            "<=" => v <= &bound,
            "~>" => v >= &bound && v.major == bound.major && (n < 3 || v.minor == bound.minor),
            _ => false,
        }
    });
    valid && terms.next().is_none()
}

// RubyGems interprets a bare numeric requirement as equality. Bundler
// records an explicit operator and one space before the original number.
fn append_bound(requirement: &mut String, bound: &str) -> Option<()> {
    if bound.len() > 70 {
        return None;
    }
    let (operator, raw) = ["~>", ">=", "<=", "!=", "=", ">", "<"]
        .into_iter()
        .find_map(|op| bound.strip_prefix(op).map(|number| (op, number)))
        .unwrap_or(("=", bound));
    let number = raw.trim_start_matches(' ');
    numeric_pin(number)?;
    if !requirement.is_empty() {
        requirement.push_str(", ");
    }
    requirement.push_str(operator);
    requirement.push(' ');
    requirement.push_str(number);
    Some(())
}

struct Direct {
    requirement: String,
    inactive: bool,
}

fn quoted(raw: &str) -> Option<(&str, &str)> {
    let quote = raw.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    raw[1..].split_once(quote)
}

fn declarations(
    text: &str,
    ruby: Option<&str>,
    platform: &str,
) -> Option<BTreeMap<String, Direct>> {
    let mut direct = BTreeMap::new();
    let (mut registry, mut runtime, mut github, mut group) = (false, false, false, false);
    for raw in text.lines() {
        let line = raw.trim_matches(' ');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Accept only the inert canonical shorthand. No git declarations
        // or dynamic interpolation in a dependency are admitted.
        if line == r##"git_source(:github) { |repo| "https://github.com/#{repo}.git" }"##
            && !github
            && !group
        {
            github = true;
            continue;
        }
        let line = line
            .split_once(" #")
            .map_or(line, |(head, _)| head.trim_end());
        if let Some(source) = line.strip_prefix("source ") {
            if group || registry || quoted(source)? != ("https://rubygems.org", "") {
                return None;
            }
            registry = true;
        } else if let Some(marker) = line.strip_prefix("ruby ") {
            if group || runtime || quoted(marker)? != (ruby?, "") {
                return None;
            }
            runtime = true;
        } else if matches!(
            line,
            "group :development, :test do" | "group :development do" | "group :test do"
        ) && !group
        {
            group = true;
        } else if line == "end" && group {
            group = false;
        } else {
            let (key, mut rest) = quoted(line.strip_prefix("gem ")?)?;
            let key = name(key)?;
            let mut requirement = String::new();
            let mut bounds = 0;
            let mut inactive = false;
            while !rest.is_empty() {
                let token = rest.strip_prefix(", ")?;
                match token {
                    "require: false" | "groups: [:development]" => break,
                    "platforms: [:mri, :mingw, :x64_mingw]" if platform != "ruby" => break,
                    "platforms: [:mingw, :mswin, :x64_mingw, :jruby]"
                        if platform != "ruby" && bounds == 0 =>
                    {
                        inactive = true;
                        break;
                    }
                    _ => {
                        let (bound, tail) = quoted(token)?;
                        if bounds == 2 {
                            return None;
                        }
                        append_bound(&mut requirement, bound)?;
                        bounds += 1;
                        rest = tail;
                    }
                }
            }
            if direct.len() >= 4096
                || direct
                    .insert(
                        key.to_owned(),
                        Direct {
                            requirement,
                            inactive,
                        },
                    )
                    .is_some()
            {
                return None;
            }
        }
    }
    (registry && runtime == ruby.is_some() && !group && !direct.is_empty()).then_some(direct)
}

fn row(line: &str) -> Option<(&str, &str)> {
    match line.split_once(" (") {
        None => Some((line, "")),
        Some((key, body)) => {
            let req = body.strip_suffix(')')?;
            (!req.is_empty()).then_some((key, req))
        }
    }
}

struct Spec<'a> {
    selected: Version,
    children: BTreeMap<&'a str, &'a str>,
}

// A portable graph must have no native specs or conditional declarations.
// On Linux Bundler can list both a generic target and a libc-qualified one.
fn platform_scope(platforms: &str) -> Option<&'static str> {
    match platforms {
        "x86_64-darwin-19" => return Some("x86_64-darwin"),
        "x86_64-linux" => return Some("x86_64-linux"),
        _ => {}
    }
    let mut linux = None;
    let mut seen = 0u8;
    for label in platforms.split("\n  ") {
        let flag = if label == "ruby" {
            1
        } else {
            let target = label
                .strip_suffix("-gnu")
                .or_else(|| label.strip_suffix("-musl"))
                .unwrap_or(label);
            if !matches!(target, "x86_64-linux" | "aarch64-linux")
                || linux.replace(target).is_some_and(|other| other != target)
            {
                return None;
            }
            if target == label { 2 } else { 4 }
        };
        if seen & flag != 0 {
            return None;
        }
        seen |= flag;
    }
    Some("ruby")
}

// Installed gems can lack an archive digest. Check that all identities
// are present exactly once in sorted order, without granting trust.
fn checksum_inventory(body: &str, specs: &BTreeMap<&str, Spec<'_>>) -> Option<()> {
    let mut lines = body.split('\n');
    for (&name, spec) in specs {
        let line = lines.next()?.strip_prefix("  ")?;
        let identity = if let Some((key, digest)) = line.split_once(" sha256=") {
            super::checksum(digest).then_some(key)?
        } else {
            line
        };
        let (key, raw) = row(identity)?;
        if key != name || version(raw)? != spec.selected {
            return None;
        }
    }
    lines.next().is_none().then_some(())
}

fn audit(manifest: &str, lock: &str) -> Option<Report> {
    let mut sections = lock.strip_suffix('\n')?.split("\n\n");
    let gems = sections
        .next()?
        .strip_prefix("GEM\n  remote: https://rubygems.org/\n  specs:\n")?;
    let platform = platform_scope(sections.next()?.strip_prefix("PLATFORMS\n  ")?)?;
    let dependencies = sections.next()?.strip_prefix("DEPENDENCIES\n")?;
    let mut trailer = sections.next()?;
    let checksums = trailer.strip_prefix("CHECKSUMS\n");
    if checksums.is_some() {
        trailer = sections.next()?;
    }
    let ruby = if let Some(runtime) = trailer.strip_prefix("RUBY VERSION\n   ruby ") {
        let (ruby, patch) = runtime.split_once('p')?;
        version(ruby)?;
        if patch.is_empty() || !patch.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        trailer = sections.next()?;
        Some(ruby)
    } else {
        None
    };
    let bundler = version(trailer.strip_prefix("BUNDLED WITH\n   ")?)?;
    if sections.next().is_some() {
        return None;
    }
    let mut direct = declarations(manifest, ruby, platform)?;
    let mut specs = BTreeMap::<&str, Spec>::new();
    let mut edges = 0;
    let mut parent = None;
    for line in gems.lines() {
        if let Some(child) = line.strip_prefix("      ") {
            let (key, bounds) = row(child)?;
            let from = parent?;
            if key == from
                || (key != "bundler" && name(key).is_none())
                || edges >= 65536
                || specs.get_mut(from)?.children.insert(key, bounds).is_some()
            {
                return None;
            }
            edges += 1;
        } else {
            let (key, raw) = row(line.strip_prefix("    ")?)?;
            let key = name(key)?;
            let selected = match raw.split_once('-') {
                Some((v, tag)) if tag == platform && platform != "ruby" && checksums.is_none() => {
                    version(v)?
                }
                Some(_) => return None,
                None => version(raw)?,
            };
            if specs.len() >= 16384
                || specs
                    .insert(
                        key,
                        Spec {
                            selected,
                            children: BTreeMap::new(),
                        },
                    )
                    .is_some()
            {
                return None;
            }
            parent = Some(key);
        }
    }
    if let Some(body) = checksums {
        if bundler < Version::new(2, 6, 0) || bundler.major > 4 {
            return None;
        }
        checksum_inventory(body, &specs)?;
    }
    let mut report = Report {
        schema: 1,
        direct: direct.len(),
        unversioned: 0,
        platform_without_spec: 0,
        specs: specs.len(),
        edges,
    };
    let mut pending = Vec::new();
    for line in dependencies.lines() {
        let (key, bounds) = row(line.strip_prefix("  ")?)?;
        let decl = direct.remove(key)?;
        if decl.requirement != bounds {
            return None;
        }
        report.unversioned += usize::from(bounds.is_empty());
        if decl.inactive {
            if specs.contains_key(key) {
                return None;
            }
            report.platform_without_spec += 1;
        } else {
            if !satisfies(&specs.get(key)?.selected, bounds) {
                return None;
            }
            pending.push(key);
        }
    }
    if !direct.is_empty() || pending.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    while let Some(key) = pending.pop() {
        if !seen.insert(key) {
            continue;
        }
        for (&child, &bounds) in &specs.get(key)?.children {
            let selected = if child == "bundler" {
                &bundler
            } else {
                pending.push(child);
                &specs.get(child)?.selected
            };
            if !satisfies(selected, bounds) {
                return None;
            }
        }
    }
    (seen.len() == specs.len()).then_some(report)
}

pub fn verify(manifest: &str, lock: &str) -> Result<Report, &'static str> {
    if manifest.len() > 1024 * 1024
        || lock.len() > 8 * 1024 * 1024
        || [manifest, lock].iter().any(|s| {
            s.bytes().any(|b| b.is_ascii_control() && b != b'\n')
                || s.lines().any(|line| line.len() > 4096)
        })
    {
        return Err(BAD);
    }
    audit(manifest, lock).ok_or(BAD)
}

pub fn read_report(input: impl Read) -> Result<Report, &'static str> {
    let (manifest, lock) = super::super::graph::read(input).ok_or(BAD)?;
    verify(&manifest, &lock)
}
