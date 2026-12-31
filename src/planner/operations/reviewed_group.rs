//! Shared complete binding for read-only policy projections on ordinary npm groups.
//! Provenance, group selection and artifact authorization remain external.
use super::{INVALID, Review, candidates::kind, checked_with, ranges};
use crate::{Dependency, lockfile::package_name, planner::versioning::Versioning};
use semver::{Version, VersionReq};
use serde::Deserialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const MAX_MEMBERS: usize = 4096;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    profile: Profile,
    group: Group,
    observed: Observed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    base: String,
    config: String,
    config_sha256: String,
    manifest: String,
    manifest_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    updates: Vec<Update>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    dep: Declaration,
    next: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    file: String,
    manager: String,
    datasource: String,
    name: String,
    current: String,
}

impl Update {
    fn key(&self) -> [&str; 6] {
        [
            &self.dep.file,
            &self.dep.manager,
            &self.dep.datasource,
            &self.dep.name,
            &self.dep.current,
            &self.next,
        ]
    }

    fn dependency(&self) -> Dependency {
        Dependency {
            file: self.dep.file.clone(),
            manager: self.dep.manager.clone(),
            datasource: self.dep.datasource.clone(),
            name: self.dep.name.clone(),
            current: self.dep.current.clone(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    base: String,
    group: String,
    members: Vec<Release>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    update: Update,
    current_version: String,
    new_version: String,
}

impl Request {
    pub(super) fn base(&self) -> &str {
        &self.base
    }
    pub(super) fn manifest(&self) -> &str {
        &self.profile.manifest
    }
}
fn valid_base(base: &str) -> bool {
    matches!(base.len(), 40 | 64)
        && base.bytes().all(|b| b.is_ascii_hexdigit())
        && base.bytes().any(|b| b != b'0')
}

fn valid_digest(text: &str, digest: &str) -> bool {
    text.len() <= 1_048_576 && format!("{:x}", Sha256::digest(text.as_bytes())) == digest
}

fn prefix(raw: &str) -> (&str, &str) {
    if let Some(rest) = raw.strip_prefix('^') {
        ("^", rest)
    } else if let Some(rest) = raw.strip_prefix('~') {
        ("~", rest)
    } else {
        ("", raw)
    }
}

fn validate_release(update: &Update, release: &Release) -> Option<&'static str> {
    let dep = &update.dep;
    let (old_prefix, old) = prefix(&dep.current);
    let (new_prefix, new) = prefix(&update.next);
    if dep.file != "package.json"
        || dep.manager != "npm"
        || dep.datasource != "npm"
        || !package_name(&dep.name)
        || dep.current.len() > 128
        || update.next.len() > 128
        || release.current_version.len() > 128
        || release.new_version.len() > 128
        || old_prefix != new_prefix
        || new != release.new_version
    {
        return None;
    }
    let observed = Version::parse(&release.current_version).ok()?;
    let lower = Version::parse(old).ok()?;
    if !lower.pre.is_empty()
        || !lower.build.is_empty()
        || !observed.pre.is_empty()
        || !observed.build.is_empty()
        || (if old_prefix.is_empty() {
            observed != lower
        } else {
            !VersionReq::parse(&dep.current).ok()?.matches(&observed)
        })
    {
        return None;
    }
    // Exact old values only, or a separately observed installed version
    // satisfying the declaration. Never present a range lower bound as
    // installed without that observation.
    kind(&release.current_version, &release.new_version)
}

pub(super) struct Member<T> {
    local_name: String,
    pub(super) package: String,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) effect: T,
}
pub(super) fn derive<T, E>(
    request: &Request,
    capture: fn(&Map<String, Value>) -> Option<T>,
    mut effect: impl FnMut(&Review, &T, &Dependency, &str, &str, &str) -> Result<E, String>,
) -> Result<Vec<Member<E>>, String> {
    let group = &request.group;
    let scope = &request.observed;
    let profile = &request.profile;
    if request.schema != 1
        || !valid_base(&request.base)
        || profile.base != request.base
        || scope.base != request.base
        || scope.group != group.name
        || group.name.trim().is_empty()
        || group.name.len() > 4096
        || group.name.chars().any(char::is_control)
        || group.updates.is_empty()
        || group.updates.len() > MAX_MEMBERS
        || group.updates.len() != scope.members.len()
        || !valid_digest(&profile.config, &profile.config_sha256)
        || !valid_digest(&profile.manifest, &profile.manifest_sha256)
    {
        return Err(INVALID.into());
    }
    let (review, local) = checked_with(&profile.config, capture).ok_or(INVALID)?;
    let settings = &review.settings;
    if settings.enabled == Some(false)
        || settings
            .enabled_managers
            .as_ref()
            .is_some_and(|names| !names.iter().any(|name| name == "npm"))
    {
        return Err(INVALID.into());
    }
    let mut by_key = BTreeMap::new();
    for member in &scope.members {
        if by_key.insert(member.update.key(), member).is_some() {
            return Err(INVALID.into());
        }
    }
    let mut wanted = BTreeMap::<(&str, &str), Vec<_>>::new();
    for (index, update) in group.updates.iter().enumerate() {
        // Removing a match prevents an identical desired member from
        // consuming the same independently observed version twice.
        let release = by_key.remove(&update.key()).ok_or(INVALID)?;
        let update_type = validate_release(update, release).ok_or(INVALID)?;
        wanted
            .entry((&update.dep.name, &update.dep.current))
            .or_default()
            .push((index, update, release, update_type));
    }
    if !by_key.is_empty() {
        return Err(INVALID.into());
    }
    let mut rows = (0..group.updates.len())
        .map(|_| None)
        .collect::<Vec<Option<Member<E>>>>();
    ranges::visit(&profile.manifest, |section, name, package, current| {
        let Some(items) = wanted.get(&(package, current)) else {
            return Ok(());
        };
        if section == "packageManager" {
            return Err(INVALID.into());
        }
        for &(index, update, release, update_type) in items {
            let dep = update.dependency();
            let ignored = settings.file_scope(&dep).ok_or(INVALID)?;
            if rows[index].is_some()
                || settings
                    .ignore_deps
                    .iter()
                    .chain(ignored)
                    .any(|ignored| ignored == name)
            {
                return Err(INVALID.into());
            }
            let matching = || {
                settings
                    .package_rules
                    .iter()
                    .filter(|rule| rule.matches(&dep, None, name, Some(section)))
            };
            let versioning = matching()
                .rev()
                .find_map(|rule| rule.versioning)
                .unwrap_or(settings.versioning);
            if !matches!(versioning, Versioning::Npm | Versioning::Semver)
                || !settings
                    .policy_for_rules(&dep, name, update_type, None, None, matching())
                    .enabled
            {
                return Err(INVALID.into());
            }
            rows[index] = Some(Member {
                local_name: name.into(),
                package: package.into(),
                from: release.current_version.clone(),
                to: release.new_version.clone(),
                effect: effect(&review, &local, &dep, name, section, update_type)?,
            });
        }
        Ok(())
    })?;
    let mut rows = rows
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(INVALID)?;
    let mut names = BTreeSet::new();
    if rows
        .iter()
        .any(|row| !names.insert(row.local_name.as_str()))
    {
        return Err(INVALID.into());
    }
    drop(names);
    // Ordinary npm branches are sorted by depName, not registry name. For
    // a two-member @types pair, keep the regular dependency first.
    let base_name = rows[0]
        .local_name
        .strip_prefix("@types/")
        .unwrap_or(&rows[0].local_name)
        .to_owned();
    let types_group = rows.iter().any(|row| row.local_name.starts_with("@types/"))
        && rows.iter().all(|row| {
            row.local_name
                .strip_prefix("@types/")
                .unwrap_or(&row.local_name)
                == base_name
        });
    if types_group {
        rows.sort_by_key(|row| row.local_name.starts_with("@types/"));
    } else {
        rows.sort_by(|a, b| a.local_name.cmp(&b.local_name));
    }
    Ok(rows)
}
