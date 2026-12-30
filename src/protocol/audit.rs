//! Read-only provider upgrade rehearsal. Only native values enter the planner.
use super::{Native, Provider};
use crate::{planner, publish};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;
const INVALID: &str = "invalid provider snapshot";
const DIFFERENT: &str = "provider comparison failed";

pub struct Snapshot<'a> {
    pub files: &'a Files,
    pub config: &'a str,
    pub presets: &'a Files,
    pub releases: &'a BTreeMap<String, Vec<String>>,
    pub time: Option<&'a planner::TimeContext>,
    pub sources: Option<&'a BTreeMap<String, Option<String>>>,
}

#[derive(serde::Serialize)]
pub struct Report {
    pub schema: u8,
    pub manifests: usize,
    pub dependencies: usize,
    pub groups: usize,
    pub edits: usize,
    pub custom_dependencies: usize,
}

/// Compare ordered extraction and every intermediate edit. The peer never
/// receives the configuration, presets, release index or publishing policy.
pub fn compare(peer: &impl Provider, snapshot: Snapshot<'_>) -> Result<Report, &'static str> {
    prepare(snapshot)?.compare(peer)
}

/// A locally validated comparison. Nothing here grants lookup or publication.
pub struct Prepared<'a> {
    files: &'a Files,
    deps: Vec<crate::Dependency>,
    spans: Vec<std::ops::Range<usize>>,
    rebound: Vec<usize>,
    groups: Vec<crate::Group>,
    report: Report,
}

/// Finish native checks before a supervisor negotiates with the peer.
pub fn prepare(snapshot: Snapshot<'_>) -> Result<Prepared<'_>, &'static str> {
    let Snapshot {
        files,
        config,
        presets,
        releases,
        time,
        sources,
    } = snapshot;
    if !(1..=256).contains(&files.len()) || files.keys().any(|path| !crate::git::valid_path(path)) {
        return Err(INVALID);
    }
    let (policy, custom) = planner::prepare(&[config], presets).map_err(|_| INVALID)?;
    let mut deps = Vec::new();
    let mut local = 0;
    // Protocol v1 only sees a single manifest. Remember which normalized
    // entries came from npm so edits use the same wire identity as extraction.
    let mut rebound = Vec::new();
    let mut spans = Vec::with_capacity(files.len());
    for (path, source) in files {
        let extra = custom.extract(path, source).map_err(|_| INVALID)?;
        local += extra.len();
        deps.extend(extra);
        let mut expected = Native.extract(path, source).map_err(|_| INVALID)?;
        spans.push(deps.len()..deps.len() + expected.len());
        if crate::providers::bun_scope(path, files) {
            for (index, dep) in expected.iter_mut().enumerate() {
                if dep.manager == "npm" {
                    rebound.push(deps.len() + index);
                    crate::providers::bind_bun(dep);
                }
            }
        }
        deps.extend(expected);
    }
    let (report, graph) = policy
        .rehearse(&deps, files, releases, time, sources)
        .map_err(|_| INVALID)?;
    if !report.warnings.is_empty() || !graph.warnings.is_empty() {
        return Err("incomplete provider comparison");
    }
    let mut groups = report.groups;
    drop(graph);
    // Do not disclose a valid prefix if a later local edit is impossible.
    // Replay once here, discarding replacements per group, rather than
    // retaining every version of a potentially large manifest.
    let mut edits = 0;
    for group in &mut groups {
        let canonical = publish::reconstruct_observed(group, files, &custom, |_, _, _| {
            if edits >= 1024 {
                return Err(DIFFERENT.into());
            }
            edits += 1;
            Ok(())
        })
        .map_err(|_| DIFFERENT)?;
        if local > 0 && group.updates.iter().any(is_custom) {
            // Native edit requests carry an intermediate manifest. Never
            // expose a custom replacement as part of that input. Replaying
            // native edits first must yield exactly the same final bytes.
            if group.updates.iter().any(|row| !is_custom(row)) {
                group.updates.sort_by_key(is_custom);
                let reordered =
                    publish::reconstruct_observed(group, files, &custom, |_, _, _| Ok(()))
                        .map_err(|_| DIFFERENT)?;
                if canonical != reordered {
                    return Err(DIFFERENT);
                }
            }
            group.updates.retain(|row| !is_custom(row));
        }
    }
    let report = Report {
        schema: 1,
        manifests: files.len(),
        dependencies: deps.len() - local,
        groups: groups.len(),
        edits,
        custom_dependencies: local,
    };
    // The groups own their planning identities. Restore the original
    // single-manifest manager in place for exact wire comparisons.
    for &index in &rebound {
        deps[index].manager.replace_range(.., "npm");
    }
    groups.retain(|group| !group.updates.is_empty());
    Ok(Prepared {
        files,
        deps,
        spans,
        rebound,
        groups,
        report,
    })
}

fn is_custom(update: &crate::Update) -> bool {
    matches!(
        update.dep.manager.as_str(),
        crate::custom::MANAGER | crate::custom::JSON_MANAGER
    )
}

impl Prepared<'_> {
    pub fn compare(self, peer: &impl Provider) -> Result<Report, &'static str> {
        let Self {
            files,
            deps,
            spans,
            rebound,
            groups,
            report,
        } = self;
        for ((path, source), span) in files.iter().zip(spans) {
            let wire = peer.extract(path, source).map_err(|_| DIFFERENT)?;
            if wire.as_slice() != &deps[span] {
                return Err(DIFFERENT);
            }
        }
        let rebound = rebound
            .into_iter()
            .map(|index| {
                let dep = &deps[index];
                (dep.file.as_str(), dep.name.as_str(), dep.current.as_str())
            })
            .collect::<std::collections::BTreeSet<_>>();
        let custom = crate::custom::CustomManagers::default();
        let mut edits = 0;
        for group in &groups {
            publish::reconstruct_observed(group, files, &custom, |current, update, native| {
                let dep = &update.dep;
                let mut raw;
                let wire = if dep.manager == "bun"
                    && rebound.contains(&(
                        dep.file.as_str(),
                        dep.name.as_str(),
                        dep.current.as_str(),
                    )) {
                    raw = update.clone();
                    raw.dep.manager = "npm".into();
                    &raw
                } else {
                    update
                };
                if edits >= report.edits || peer.edit(current, wire)? != native {
                    return Err(DIFFERENT.into());
                }
                edits += 1;
                Ok(())
            })
            .map_err(|_| DIFFERENT)?;
        }
        if edits != report.edits {
            return Err(DIFFERENT);
        }
        Ok(report)
    }
}
