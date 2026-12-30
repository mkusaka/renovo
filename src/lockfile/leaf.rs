//! Paired archive checks shared by exact npm leaf transactions.
use crate::{Group, lockfile::shared::verify_archive};
use semver::Version;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "unverified package evidence";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub package: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    pub old: Evidence,
    #[serde(deserialize_with = "crate::unique_json::object")]
    pub new: Evidence,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub version: String,
    pub resolved: String,
    pub integrity: String,
    pub script_free_leaf: bool,
    pub tgz_base64: String,
}

impl Evidence {
    fn validate(
        &self,
        package: &str,
        expected: &str,
        remaining: &mut usize,
        origin: impl Fn(&str, &str, &str, &str) -> bool,
    ) -> Result<(), String> {
        *remaining = remaining.checked_sub(self.tgz_base64.len()).ok_or(BAD)?;
        if !self.script_free_leaf
            || self.version != expected
            || !origin(package, expected, &self.resolved, &self.integrity)
        {
            return Err(BAD.into());
        }
        verify_archive(&self.tgz_base64, &self.integrity).map_err(|_| BAD.into())
    }
}

fn version(raw: &str) -> Option<Version> {
    Version::parse(raw)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

pub(super) fn approvals<'a>(
    manager: &str,
    group: &Group,
    trusted: &'a [Pair],
    expected: &mut serde_json::Value,
    origin: impl Fn(&str, &str, &str, &str) -> bool,
) -> Result<BTreeMap<&'a str, &'a Pair>, String> {
    if !(1..=256).contains(&trusted.len()) || trusted.len() != group.updates.len() {
        return Err(BAD.into());
    }
    let mut targets = BTreeMap::new();
    for pair in trusted {
        if targets.insert(pair.package.as_str(), pair).is_some() {
            return Err(BAD.into());
        }
    }
    let mut remaining = 12 * 1024 * 1024;
    let mut planned = BTreeSet::new();
    for update in &group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        let pair = targets.get(name).ok_or(BAD)?;
        if dep.file != "package.json"
            || dep.manager != manager
            || dep.datasource != "npm"
            || !planned.insert(name)
            || version(&dep.current).ok_or(BAD)? >= version(&update.next).ok_or(BAD)?
            || pair.old.integrity == pair.new.integrity
        {
            return Err(BAD.into());
        }
        let section = ["dependencies", "devDependencies"]
            .into_iter()
            .find(|s| expected[*s][name] == dep.current)
            .ok_or(BAD)?;
        pair.old
            .validate(name, &dep.current, &mut remaining, &origin)?;
        pair.new
            .validate(name, &update.next, &mut remaining, &origin)?;
        expected[section][name] = update.next.as_str().into();
    }
    Ok(targets)
}
