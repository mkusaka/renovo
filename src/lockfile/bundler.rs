//! Verify a single-platform, flat RubyGems graph without evaluating Ruby.
pub mod graph;
use crate::{Group, Update, providers, publish};
use semver::Version;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write;

use super::CheckedRelease as Release;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    file: String,
    original_manifest: String,
    original_lock: String,
    candidate_lock: String,
    #[serde(borrow)]
    trusted: Vec<Release<'a>>,
}

fn version(s: &str) -> Result<Version, String> {
    Version::parse(s)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
        .ok_or_else(|| "expected stable three-part gem version".into())
}

fn checksum(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn manifest(file: &str, text: &str) -> Result<Gems, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'));
    if !matches!(
        lines.next(),
        Some("source 'https://rubygems.org'" | "source \"https://rubygems.org\"")
    ) {
        return Err("expected a single RubyGems source".into());
    }
    let mut gems = BTreeMap::new();
    let deps = providers::extract(file, text).map_err(|_| "invalid Gemfile")?;
    for dep in deps {
        let line = lines.next().ok_or("missing gem declaration")?;
        version(&dep.current)?;
        if dep.manager != "bundler"
            || !dep
                .name
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !['\'', '"'].iter().any(|quote| {
                line == format!(
                    "gem {quote}{}{quote}, {quote}{}{quote}",
                    dep.name, dep.current
                )
            })
            || gems.insert(dep.name.clone(), dep).is_some()
        {
            return Err("unsupported or duplicate gem declaration".into());
        }
    }
    if lines.next().is_some() {
        return Err("unsupported Gemfile statement".into());
    }
    Ok(gems)
}

type Gems = BTreeMap<String, crate::Dependency>;

fn require(lines: &mut std::str::SplitTerminator<'_, char>, expected: &str) -> Result<(), String> {
    if lines.next() != Some(expected) {
        return Err("unsupported Bundler lockfile or stale dependency".into());
    }
    Ok(())
}

fn check_lock(
    original_lock: &str,
    trusted: &[Release<'_>],
    base: &Gems,
    output: Option<(&Gems, &str)>,
) -> Result<(), String> {
    let grants: BTreeMap<_, _> = trusted.iter().map(|r| (r.package, r)).collect();
    let mut lines = original_lock.split_terminator('\n');
    let header = "GEM\n  remote: https://rubygems.org/\n  specs:\n";
    for line in header.lines() {
        require(&mut lines, line)?;
    }
    let mut expected = output.map(|_| header.to_owned());
    for (name, dep) in base {
        let next = grants
            .get(name.as_str())
            .map_or(dep.current.as_str(), |r| r.version);
        if let Some((target, _)) = output
            && target.get(name).is_none_or(|edited| edited.current != next)
        {
            return Err("unexpected target version".into());
        }
        require(&mut lines, &format!("    {name} ({})", dep.current))?;
        if let Some(text) = &mut expected {
            writeln!(text, "    {name} ({next})").unwrap();
        }
    }
    for line in ["", "PLATFORMS", "  ruby", "", "DEPENDENCIES"] {
        require(&mut lines, line)?;
        if let Some(text) = &mut expected {
            writeln!(text, "{line}").unwrap();
        }
    }
    for (name, dep) in base {
        require(&mut lines, &format!("  {name} (= {})", dep.current))?;
        if let (Some(text), Some((target, _))) = (&mut expected, output) {
            writeln!(text, "  {name} (= {})", target[name].current).unwrap();
        }
    }
    require(&mut lines, "")?;
    require(&mut lines, "CHECKSUMS")?;
    if let Some(text) = &mut expected {
        text.push_str("\nCHECKSUMS\n");
    }
    for (name, dep) in base {
        let old = lines
            .next()
            .and_then(|line| line.strip_prefix(&format!("  {name} ({}) sha256=", dep.current)))
            .filter(|digest| checksum(digest))
            .ok_or("missing Bundler checksum")?;
        if let (Some(expected), Some((target, _))) = (&mut expected, output) {
            let hash = grants.get(name.as_str()).map_or(old, |r| r.checksum);
            writeln!(
                expected,
                "  {name} ({}) sha256={hash}",
                target[name].current
            )
            .unwrap();
        }
    }
    require(&mut lines, "")?;
    require(&mut lines, "BUNDLED WITH")?;
    let bundler = lines
        .next()
        .and_then(|l| l.strip_prefix("   "))
        .ok_or("missing Bundler version")?;
    let tool = version(bundler)?;
    if tool < Version::new(2, 6, 0)
        || tool.major > 4
        || lines.next().is_some()
        || !original_lock.ends_with('\n')
    {
        return Err("unsupported Bundler trailer".into());
    }
    if let (Some(mut expected), Some((_, candidate))) = (expected, output) {
        writeln!(expected, "\nBUNDLED WITH\n   {bundler}").unwrap();
        if expected != candidate {
            return Err("unexpected Bundler lockfile change".into());
        }
    }
    Ok(())
}

pub(super) fn preflight(
    file: &str,
    text: &str,
    lock: &str,
    trusted: &[Release<'_>],
) -> Result<(), String> {
    let base = manifest(file, text)?;
    for release in trusted {
        approved(&base, release)?;
    }
    check_lock(lock, trusted, &base, None)
}

fn approved<'a>(base: &'a Gems, release: &Release<'_>) -> Result<&'a crate::Dependency, String> {
    let dep = base.get(release.package).ok_or("unmatched gem release")?;
    if version(release.version)? <= version(&dep.current)? || !checksum(release.checksum) {
        return Err("invalid gem upgrade".into());
    }
    Ok(dep)
}

/// Trusted supervisor entry. Only candidate_lock may originate from a worker.
pub fn validate_request(input: &[u8]) -> Result<serde_json::Value, String> {
    if input.len() > 32 * 1024 * 1024 {
        return Err("Bundler validation request too large".into());
    }
    let request: Request<'_> =
        serde_json::from_slice(input).map_err(|_| "invalid Bundler validation request")?;
    validate_parts(
        &request.file,
        request.original_manifest,
        &request.original_lock,
        &request.candidate_lock,
        &request.trusted,
    )
}

pub(super) fn validate_parts(
    file: &str,
    original_manifest: String,
    original_lock: &str,
    candidate_lock: &str,
    trusted: &[Release<'_>],
) -> Result<serde_json::Value, String> {
    if file.rsplit('/').next() != Some("Gemfile")
        || !(1..=256).contains(&trusted.len())
        || [original_manifest.as_str(), original_lock, candidate_lock]
            .iter()
            .any(|s| s.len() > 8 * 1024 * 1024)
    {
        return Err("invalid Bundler request bounds".into());
    }
    let base = manifest(file, &original_manifest)?;
    let mut updates = Vec::new();
    for release in trusted {
        let dep = approved(&base, release)?;
        updates.push(Update {
            dep: dep.clone(),
            next: release.version.to_owned(),
        });
    }
    let group = Group {
        name: "approved gem upgrades".into(),
        updates,
    };
    let files = BTreeMap::from([(file.to_owned(), original_manifest)]);
    let edited =
        publish::reconstruct(&group, &files).map_err(|_| "unsupported Bundler update plan")?;
    let target = manifest(file, edited.get(file).ok_or("missing target Gemfile")?)?;
    check_lock(
        original_lock,
        trusted,
        &base,
        Some((&target, candidate_lock)),
    )?;
    Ok(serde_json::json!({"schema":1, "verified":true, "updates":group.updates.len()}))
}
