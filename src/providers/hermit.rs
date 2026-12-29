//! Offline Hermit link inventory. The caller supplies a complete directory
//! listing without following links. This module never invokes the launcher.
use semver::Version;
use std::collections::{BTreeMap, BTreeSet};

/// Entries are (basename, literal link target). None denotes a regular file.
/// The supervisor must reject other file types before constructing a snapshot.
pub struct Snapshot<'a> {
    pub launcher: &'a str,
    pub entries: &'a [(&'a str, Option<&'a str>)],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Package<'a> {
    pub name: &'a str,
    pub current: &'a str,
    pub marker: &'a str,
    pub commands: Vec<&'a str>,
}

/// Bind an independent release decision to one exact set of command names.
pub struct Approval<'a> {
    pub launcher: &'a str,
    pub name: &'a str,
    pub current: &'a str,
    pub next: &'a str,
    pub commands: &'a [&'a str],
}

/// Relative repository path and exact before/after link targets.
/// None means the path must be absent. Apply only as one reviewed tree.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

fn simple(name: &str) -> bool {
    (1..=255).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
}

fn marker(value: &str) -> Option<Package<'_>> {
    let raw = value.strip_prefix('.')?.strip_suffix(".pkg")?;
    let (name, current) = if let Some((name, channel)) = raw.split_once('@') {
        if !simple(channel) {
            return None;
        }
        (name, &raw[name.len()..])
    } else {
        let sep = raw
            .as_bytes()
            .windows(2)
            .position(|pair| pair[0] == b'-' && pair[1].is_ascii_digit())?;
        let version = &raw[sep + 1..];
        if !simple(version) {
            return None;
        }
        (&raw[..sep], version)
    };
    simple(name).then(|| Package {
        name,
        current,
        marker: value,
        commands: Vec::new(),
    })
}

pub fn inventory<'a>(snapshot: &Snapshot<'a>) -> Result<Vec<Package<'a>>, String> {
    let file = snapshot.launcher;
    if file.len() > 4096
        || !(file == "bin/hermit" || file.ends_with("/bin/hermit"))
        || !file.split('/').all(simple)
        || snapshot.entries.len() > 4096
    {
        return Err("invalid Hermit directory".into());
    }
    let mut names = BTreeSet::new();
    let mut packages = BTreeMap::new();
    let mut links = Vec::new();
    let mut unique = BTreeSet::new();
    for &(name, target) in snapshot.entries {
        if name.len() > 255
            || target.is_some_and(|t| t.len() > 255)
            || !names.insert(name.to_ascii_lowercase())
        {
            return Err("invalid or conflicting Hermit basename".into());
        }
        if name.starts_with('.') && name.ends_with(".pkg") {
            let package = marker(name).ok_or("invalid Hermit marker")?;
            if target != Some("hermit") || !unique.insert(package.name.to_ascii_lowercase()) {
                return Err("ambiguous Hermit package".into());
            }
            packages.insert(name, package);
        } else if let Some(target) = target {
            if name == "hermit" || !simple(name) {
                return Err("invalid Hermit command".into());
            }
            links.push((name, target));
        } else if !simple(name.strip_prefix('.').unwrap_or(name))
            || name.eq_ignore_ascii_case(".git")
        {
            return Err("invalid regular file in Hermit inventory".into());
        }
    }
    if !snapshot.entries.contains(&("hermit", None)) {
        return Err("missing regular Hermit launcher".into());
    }
    links.sort_unstable();
    for (command, target) in links {
        packages
            .get_mut(target)
            .ok_or("unresolved Hermit command")?
            .commands
            .push(command);
    }
    Ok(packages.into_values().collect())
}

fn stable(version: &str) -> Option<Version> {
    Version::parse(version)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

/// Propose a stable version transition that preserves every command name.
pub fn plan(snapshot: &Snapshot<'_>, approved: &Approval<'_>) -> Result<Vec<Change>, String> {
    if approved.launcher != snapshot.launcher
        || approved.commands.is_empty()
        || stable(approved.next).ok_or("invalid Hermit release")?
            <= stable(approved.current).ok_or("invalid Hermit pin")?
    {
        return Err("invalid Hermit approval".into());
    }
    let package = inventory(snapshot)?
        .into_iter()
        .find(|p| p.name == approved.name)
        .ok_or("missing Hermit package")?;
    if package.current != approved.current || package.commands != approved.commands {
        return Err("stale Hermit approval".into());
    }
    let new = format!(".{}-{}.pkg", package.name, approved.next);
    if new.len() > 255
        || snapshot
            .entries
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(&new))
    {
        return Err("invalid Hermit destination".into());
    }
    let root = snapshot
        .launcher
        .strip_suffix("hermit")
        .ok_or("invalid launcher")?;
    let mut changes = vec![Change {
        path: format!("{root}{new}"),
        old: None,
        new: Some("hermit".into()),
    }];
    for command in package.commands {
        changes.push(Change {
            path: format!("{root}{command}"),
            old: Some(package.marker.into()),
            new: Some(new.clone()),
        });
    }
    changes.push(Change {
        path: format!("{root}{}", package.marker),
        old: Some("hermit".into()),
        new: None,
    });
    Ok(changes)
}
