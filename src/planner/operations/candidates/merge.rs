//! Consume only the merge-flag projection for already reviewed direct updates.
//! This neither builds groups nor selects targets, resolves locks or grants authority.
use super::{INVALID, MAX_CANDIDATES, checked_with, groups, kind, ranges};
use crate::{Update, planner::versioning::Versioning};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub(crate) struct MergeFlags {
    pub(crate) automerge: bool,
    pub(crate) platform: bool,
    pub(crate) pr: bool,
}

fn operator(value: &str) -> Option<u8> {
    value
        .as_bytes()
        .first()
        .copied()
        .filter(|b| matches!(b, b'^' | b'~'))
}

/// All queried updates must belong to one unambiguous immutable root npm
/// manifest. Keep the exact declaration and range operator; compare only
/// stable, increasing lower bounds. No caller-supplied local alias or section.
pub(crate) fn derive_merge_flags<'a>(
    config: &str,
    manifest: &str,
    updates: impl IntoIterator<Item = &'a Update>,
) -> Result<Vec<MergeFlags>, String> {
    let (review, local) = checked_with(config, groups::capture).ok_or(INVALID)?;
    let settings = &review.settings;
    let mut wanted = BTreeMap::<(&str, &str), Vec<_>>::new();
    let mut unique = BTreeSet::new();
    for (index, update) in updates.into_iter().enumerate() {
        let dep = &update.dep;
        if index >= MAX_CANDIDATES
            || dep.file != "package.json"
            || dep.manager != "npm"
            || dep.datasource != "npm"
            || dep.name.len() > 214
            || dep.current.len() > 128
            || update.next.len() > 128
            || operator(&dep.current) != operator(&update.next)
            || !unique.insert((
                dep.name.as_str(),
                dep.current.as_str(),
                update.next.as_str(),
            ))
        {
            return Err(INVALID.into());
        }
        let target = update.next.strip_prefix(['^', '~']).unwrap_or(&update.next);
        let update_type = kind(&dep.current, target).ok_or(INVALID)?;
        wanted
            .entry((&dep.name, &dep.current))
            .or_default()
            .push((index, dep, update_type));
    }
    let mut decisions = vec![None; unique.len()];
    if settings.enabled == Some(false)
        || settings
            .enabled_managers
            .as_ref()
            .is_some_and(|names| !names.iter().any(|name| name == "npm"))
    {
        return Err(INVALID.into());
    }
    ranges::visit(manifest, |section, local_name, package, current| {
        let Some(items) = wanted.get(&(package, current)) else {
            return Ok(());
        };
        // packageManager and peer-only wildcard edits have different release
        // selection semantics. This path accepts only ordinary declarations.
        if section == "packageManager" {
            return Err(INVALID.into());
        }
        for &(index, dep, update_type) in items {
            let manager_ignored = settings.file_scope(dep).ok_or(INVALID)?;
            if settings
                .ignore_deps
                .iter()
                .chain(manager_ignored)
                .any(|name| name == local_name)
                || decisions[index].is_some()
            {
                // Multiple names or sections for one registry/current key
                // cannot safely resolve name-specific policy.
                return Err(INVALID.into());
            }
            let matching = || {
                settings
                    .package_rules
                    .iter()
                    .filter(|rule| rule.matches(dep, None, local_name, Some(section)))
            };
            let versioning = matching()
                .rev()
                .find_map(|rule| rule.versioning)
                .unwrap_or(settings.versioning);
            if !matches!(versioning, Versioning::Semver | Versioning::Npm)
                || !settings
                    .policy_for_rules(dep, local_name, update_type, None, None, matching())
                    .enabled
            {
                return Err(INVALID.into());
            }
            let flags =
                groups::merge_policy(&review, &local, dep, local_name, Some(section), update_type)?;
            decisions[index] = Some(MergeFlags {
                automerge: flags.automerge,
                platform: flags.platform_automerge,
                pr: matches!(flags.automerge_type, groups::MergeType::Pr),
            });
        }
        Ok(())
    })?;
    decisions
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| INVALID.into())
}
