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
    custom: crate::custom::CustomManagers,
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
    let groups = report.groups;
    drop(graph);
    // Do not disclose a valid prefix if a later local edit is impossible.
    // Replay once here, discarding replacements per group, rather than
    // retaining every version of a potentially large manifest.
    let mut edits = 0;
    for group in &groups {
        publish::reconstruct_observed(group, files, &custom, |_, _, _| {
            if edits >= 1024 {
                return Err(DIFFERENT.into());
            }
            edits += 1;
            Ok(())
        })
        .map_err(|_| DIFFERENT)?;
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
    Ok(Prepared {
        files,
        deps,
        spans,
        rebound,
        groups,
        custom,
        report,
    })
}

impl Prepared<'_> {
    pub fn compare(self, peer: &impl Provider) -> Result<Report, &'static str> {
        let Self {
            files,
            deps,
            spans,
            rebound,
            groups,
            custom,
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
