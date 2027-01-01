//! One supplied Node distribution index, shared by plain NVM and nodenv
//! pins or bound to a mixed asdf manifest. Not the npm staged-lock mode.
use super::{Age, PreparedPlan, TimeContext, Versioning, release_owners::Owners};
use crate::{Dependency, Group, custom::CustomManagers, registry::node_index};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const KEY: &str = "node-version:node";
const INVALID: &str = "unsupported Node literal snapshot";
const SOURCE: &str = "https://github.com/nodejs/node";
type Files = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(transparent)]
pub struct SuppliedNodeIndex(#[serde(deserialize_with = "crate::unique_json::object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    registry_url: String,
    body: String,
}

fn owner(file: &str) -> Option<&'static str> {
    match file.rsplit('/').next()? {
        ".nvmrc" => Some("nvm"),
        ".node-version" => Some("nodenv"),
        _ => None,
    }
}

fn matches_file(manager: &str, text: &str, current: &str) -> bool {
    if manager == "nodenv" {
        return text.trim() == current;
    }
    // NVM alone removes # comments. Hold repeated occurrences inside
    // comments rather than guessing which bytes the worker would choose.
    text.lines()
        .map(|line| {
            line.split_once('#')
                .map_or(line, |(prefix, _)| prefix)
                .trim()
        })
        .filter(|line| !line.is_empty())
        .eq([current])
        && text.matches(current).count() == 1
}

/// Offsets can only be obtained for observed declarations in this
/// snapshot. Generic provider edits and branch validation keep the
/// original spelling; only these two offline commands normalize a pin.
#[derive(Default)]
pub struct ObservedNodeEdits {
    leading_v: BTreeMap<String, usize>,
}

impl ObservedNodeEdits {
    /// Reconstruct with the ordinary checks first. Remove one byte only
    /// if the result retained the source prefix and changed exactly the
    /// observed literal, leaving all surrounding bytes intact.
    pub fn normalize(
        &self,
        group: &Group,
        originals: &Files,
        staged: &mut Files,
    ) -> Result<(), &'static str> {
        for update in &group.updates {
            let dep = &update.dep;
            let Some(&offset) = self.leading_v.get(&dep.file) else {
                continue;
            };
            if owner(&dep.file) != Some(dep.manager.as_str())
                || dep.datasource != "node-version"
                || dep.name != "node"
                || !dep.current.starts_with('v')
                || Versioning::Npm.current(&update.next).is_none()
            {
                return Err(INVALID);
            }
            let (before, rest) = originals
                .get(&dep.file)
                .and_then(|file| file.split_at_checked(offset))
                .ok_or(INVALID)?;
            let after = rest.strip_prefix(&dep.current).ok_or(INVALID)?;
            let output = staged.get_mut(&dep.file).ok_or(INVALID)?;
            if output
                .strip_prefix(before)
                .and_then(|s| s.strip_prefix('v'))
                .and_then(|s| s.strip_prefix(&update.next))
                != Some(after)
            {
                return Err(INVALID);
            }
            output.remove(offset);
        }
        Ok(())
    }

    /// A dry run must check the same normalization as the real patch.
    pub fn check(
        &self,
        group: &Group,
        files: &Files,
        custom: &CustomManagers,
    ) -> Result<(), String> {
        if !self.leading_v.is_empty()
            && group
                .updates
                .iter()
                .any(|u| self.leading_v.contains_key(&u.dep.file))
        {
            let mut staged = crate::publish::reconstruct_with(group, files, custom)?;
            self.normalize(group, files, &mut staged)?;
        }
        Ok(())
    }
}

impl PreparedPlan {
    #[doc(hidden)]
    pub fn with_node_index(
        self,
        index: SuppliedNodeIndex,
        deps: &[Dependency],
        files: &Files,
        releases: &mut BTreeMap<String, Vec<String>>,
        time: Option<&mut TimeContext>,
        sources: &mut Option<BTreeMap<String, Option<String>>>,
    ) -> Result<(Self, ObservedNodeEdits), &'static str> {
        self.with_node_owners(index, Owners::plain(deps, files), releases, time, sources)
    }

    pub(super) fn with_node_owners(
        mut self,
        index: SuppliedNodeIndex,
        owners: Owners<'_>,
        releases: &mut BTreeMap<String, Vec<String>>,
        time: Option<&mut TimeContext>,
        sources: &mut Option<BTreeMap<String, Option<String>>>,
    ) -> Result<(Self, ObservedNodeEdits), &'static str> {
        let Owners { deps, files, asdf } = owners;
        let clock = time.ok_or(INVALID)?;
        let Observation {
            registry_url,
            observed_at,
            body,
        } = index.0;
        if registry_url != "https://nodejs.org/dist"
            || observed_at > clock.now
            || clock.now > 253_402_300_799
            || self.node_non_lts.is_some()
            || releases.contains_key(KEY)
            || clock.published.contains_key(KEY)
            || sources.as_ref().is_some_and(|map| map.contains_key(KEY))
        {
            return Err(INVALID);
        }
        let mut labels = BTreeSet::new();
        let mut non_lts = BTreeSet::new();
        let mut dates = BTreeMap::new();
        for row in node_index::decode(&body, clock.now, 4096)? {
            let label = row.version.strip_prefix('v').ok_or(INVALID)?;
            if Versioning::Npm.current(label).is_none()
                || !labels.insert(label.to_owned())
                || row.published.is_some_and(|date| date > observed_at)
            {
                return Err(INVALID);
            }
            if !row.stable {
                non_lts.insert(label.to_owned());
            }
            if let Some(date) = row.published {
                dates.insert(label.to_owned(), date);
            }
        }
        let mut edits = ObservedNodeEdits::default();
        let mut seen = BTreeSet::new();
        for dep in deps {
            let manager = owner(&dep.file);
            if dep.datasource != "node-version" || dep.name != "node" {
                if manager.is_some() {
                    return Err(INVALID);
                }
                continue;
            }
            let manager = if let Some(path) = asdf {
                if dep.file != path {
                    return Err(INVALID);
                }
                "asdf"
            } else {
                manager.ok_or(INVALID)?
            };
            let text = files.get(&dep.file).ok_or(INVALID)?;
            let current = dep.current.strip_prefix('v').unwrap_or(&dep.current);
            if dep.manager != manager
                || !seen.insert(dep.file.as_str())
                || (asdf.is_none() && !matches_file(manager, text, &dep.current))
                || !labels.contains(current)
            {
                return Err(INVALID);
            }
            if dep.current.starts_with('v') {
                let offset = text.find(&dep.current).ok_or(INVALID)?;
                edits.leading_v.insert(dep.file.clone(), offset);
            }
            if self.cfg.minimum_release_age_buffer.is_none() {
                self.cfg
                    .managers
                    .entry(manager)
                    .or_default()
                    .minimum_release_age_buffer
                    .get_or_insert(Age(30 * 60));
            }
        }
        if seen.is_empty()
            || files
                .keys()
                .any(|f| owner(f).is_some() && !seen.contains(f.as_str()))
        {
            return Err(INVALID);
        }
        releases.insert(KEY.into(), labels.into_iter().collect());
        clock.published.insert(KEY.into(), dates);
        sources
            .get_or_insert_default()
            .insert(KEY.into(), Some(SOURCE.into()));
        self.node_non_lts = Some(non_lts);
        Ok((self, edits))
    }
}
