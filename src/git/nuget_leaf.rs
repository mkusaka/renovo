//! Close the actual tracked input roster for an explicit NuGet leaf branch.
//! No MSBuild execution, implicit import evaluation or generic staging authority.
use crate::lockfile::nuget::{LeafProposal, graph::GraphProposal};
use std::{
    collections::{BTreeMap, BTreeSet},
    iter,
    path::Path,
};

type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported NuGet leaf branch layout";

fn lock_name(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".lock.json"))
        .is_some_and(|stem| !stem.is_empty())
}

// The exact reviewed roster and every ancestor directory participate in
// alias detection on a case-insensitive checkout. Build only this bounded
// table rather than allocating all tracked path prefixes in a large tree.
fn aliases(files: &Files) -> Result<BTreeMap<String, &str>, String> {
    let mut result = BTreeMap::new();
    for path in files.keys() {
        for key in path
            .match_indices('/')
            .map(|(end, _)| &path[..end])
            .chain(iter::once(path.as_str()))
        {
            if result
                .insert(key.to_ascii_lowercase(), key)
                .is_some_and(|prior| prior != key)
            {
                return Err(BAD.into());
            }
        }
    }
    Ok(result)
}

// No other project, implicit/explicit MSBuild source, solution, SDK/feed
// config, lock-looking artifact or legacy package declaration is admitted.
// Unrelated regular code/document files are still fine in this local scope.
fn reserved(name: &str) -> bool {
    name.ends_with(".lock.json")
        || name.ends_with(".props")
        || name.ends_with(".targets")
        || name.ends_with(".nuspec")
        || name.ends_with(".rsp")
        || [".sln", ".slnx", ".slnf"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || name
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension.ends_with("proj"))
        || matches!(
            name,
            "packages.config"
                | "nuget.config"
                | "global.json"
                | "project.assets.json"
                | "project.nuget.cache"
        )
}

fn eligible(
    path: &str,
    mode: &str,
    files: &Files,
    known: &BTreeMap<String, &str>,
    folded: &mut String,
) -> bool {
    if !matches!(mode, "100644" | "100755")
        || !path.is_ascii()
        || !super::valid_path(path)
        || path.split('/').any(|part| {
            part.ends_with(['.', ' '])
                || ["bin", "obj", "packages", ".nuget"]
                    .iter()
                    .any(|name| part.eq_ignore_ascii_case(name))
        })
    {
        return false;
    }
    folded.clear();
    folded.push_str(path);
    folded.make_ascii_lowercase();
    for end in path
        .match_indices('/')
        .map(|(end, _)| end)
        .chain(iter::once(path.len()))
    {
        if known
            .get(&folded[..end])
            .is_some_and(|exact| *exact != &path[..end])
        {
            return false;
        }
    }
    if files.contains_key(path) {
        // Every supplied path was independently parsed and selected by the
        // sealed single-project verifier. The Git capture additionally binds its bytes.
        // No reviewed file can be hidden inside another reserved input path.
        return folded
            .rsplit_once('/')
            .is_none_or(|(parent, _)| !parent.split('/').any(reserved));
    }
    !folded.split('/').any(reserved)
}

pub(super) fn check(base: &str, proposal: &LeafProposal) -> Result<(), String> {
    check_layout(
        base,
        proposal.project(),
        proposal.lock(),
        proposal.originals(),
        proposal.changes(),
    )
}

pub(super) fn check_graph(base: &str, proposal: &GraphProposal) -> Result<(), String> {
    check_layout(
        base,
        proposal.project(),
        proposal.lock(),
        proposal.originals(),
        proposal.changes(),
    )
}

pub(super) fn check_package_topology(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::topology::Proposal,
) -> Result<(), String> {
    check_layout(
        base,
        proposal.project(),
        proposal.lock(),
        proposal.originals(),
        proposal.changes(),
    )
}

pub(super) fn check_grouped_package_topology(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::topology::GroupedProposal,
) -> Result<(), String> {
    check_layout(
        base,
        proposal.project(),
        proposal.lock(),
        proposal.originals(),
        proposal.changes(),
    )
}

pub(super) fn check_static_package_topology(
    base: &str,
    proposal: &crate::lockfile::nuget::graph::topology::StaticProposal,
) -> Result<(), String> {
    check_layout(
        base,
        proposal.project(),
        proposal.lock(),
        proposal.originals(),
        proposal.changes(),
    )
}

/// Separate closed CPM root: the unchanged versionless project is included
/// in its sealed input, while only central props and its lock can change.
pub(super) fn check_cpm(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if originals.len() != 3
        || changes.len() != 2
        || !originals.contains_key("App.csproj")
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || !changes.contains_key(crate::lockfile::nuget::cpm::LOCK)
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    // Deliberately no unrelated tracked paths in this initial exact-root mode.
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

/// The shared CPM receipt closes both owner projects and both lockfiles.
pub(super) fn check_cpm_shared(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::shared::Proposal,
) -> Result<(), String> {
    use crate::lockfile::nuget::cpm::shared::{CHANGED, ORIGINALS};
    let originals = proposal.originals();
    let changes = proposal.changes();
    if originals
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        != BTreeSet::from(ORIGINALS)
        || changes.keys().map(String::as_str).collect::<BTreeSet<_>>() != BTreeSet::from(CHANGED)
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

/// Canonical bounded owner roster, including all unchanged projects/locks.
pub(super) fn check_cpm_roster(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::roster::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

pub(super) fn check_cpm_package_graph(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::package_graph::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

pub(super) fn check_cpm_package_topology(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::package_topology::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

pub(super) fn check_cpm_grouped_package_topology(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::grouped_package_topology::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

pub(super) fn check_cpm_project_package_topology(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_package_topology::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

/// Canonical project graph receipt includes all owners, edge inputs and unaffected locks.
pub(super) fn check_cpm_project_graph(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_graph::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

/// Canonical project chain receipt includes all owners, edge inputs and unaffected locks.
pub(super) fn check_cpm_project_chain(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_chain::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

/// Canonical shared-target graph receipt includes all owners, edge inputs and unaffected locks.
pub(super) fn check_cpm_project_fanout(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::project_fanout::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    super::check_tree(base, |path, _, mode| {
        mode == "100644" && originals.contains_key(path)
    })
}

/// Extend only the separately sealed ordinary repository mode's committed
/// roster: exact relevant source plus an explicit regular .md/.cs subset.
/// Every path participates in portable alias checks; unknown files and
/// reserved/implicit MSBuild controls stay outside this mode.
fn repository_entry(
    path: &str,
    mode: &str,
    files: &Files,
    known: &BTreeMap<String, &str>,
    folded: &mut String,
    prefixes: &mut BTreeMap<String, String>,
    count: &mut usize,
) -> bool {
    *count += 1;
    if *count > 4096
        || mode != "100644"
        || !crate::lockfile::nuget::cpm::roster::portable(path)
        || !eligible(path, mode, files, known, folded)
    {
        return false;
    }
    if !files.contains_key(path) && ![".md", ".cs"].iter().any(|suffix| path.ends_with(*suffix)) {
        return false;
    }
    for end in path
        .match_indices('/')
        .map(|(end, _)| end)
        .chain(iter::once(path.len()))
    {
        let prefix = &path[..end];
        let key = prefix.to_ascii_lowercase();
        if let Some(previous) = prefixes.get(&key) {
            if previous != prefix {
                return false;
            }
        } else {
            if prefixes.len() >= 8192 {
                return false;
            }
            prefixes.insert(key, prefix.to_owned());
        }
    }
    true
}

pub(super) fn check_cpm_repository(
    base: &str,
    proposal: &crate::lockfile::nuget::cpm::repository::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    if !(3..=17).contains(&originals.len())
        || originals.len().is_multiple_of(2)
        || !(2..=9).contains(&changes.len())
        || !changes.contains_key(crate::lockfile::nuget::cpm::PROPS)
        || changes.keys().any(|path| !originals.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, actual) = super::capture(&paths)?;
    if observed != base || &actual != originals {
        return Err(BAD.into());
    }
    let known = aliases(originals)?;
    let mut folded = String::new();
    let mut prefixes = BTreeMap::new();
    let mut count = 0;
    super::check_tree(base, |path, _, mode| {
        repository_entry(
            path,
            mode,
            originals,
            &known,
            &mut folded,
            &mut prefixes,
            &mut count,
        )
    })
}

// The common immutable boundary is private; callers must enter through
// one of the separate sealed leaf/graph proposal wrappers above.
fn check_layout(
    base: &str,
    project: &str,
    lock: &str,
    files: &Files,
    changes: &Files,
) -> Result<(), String> {
    if !(2..=10).contains(&files.len())
        || changes.len() != 2
        || !changes.contains_key(project)
        || !changes.contains_key(lock)
        || !files.contains_key(project)
        || !files.contains_key(lock)
        || !lock_name(lock)
    {
        return Err(BAD.into());
    }
    let known = aliases(files)?;
    let paths = files.keys().cloned().collect::<Vec<_>>();
    let (observed, originals) = super::capture(&paths)?;
    if observed != base || &originals != files {
        return Err("NuGet leaf snapshot mismatch".into());
    }
    let mut folded = String::new();
    super::check_tree(base, |path, _, mode| {
        eligible(path, mode, files, &known, &mut folded)
    })
}

/// A recovery ref's tree is equivalent to base plus the sealed exact patch
/// only if its whole raw diff has those same regular-file modifications
/// (no additions, deletions, renames, mode changes or unrelated paths) and
/// every selected candidate blob equals the independently reviewed bytes.
pub(super) fn check_candidate(
    index: &Path,
    base: &str,
    commit: &str,
    proposal: &LeafProposal,
) -> Result<(), String> {
    let raw = super::staged_diff(index, base, commit)?;
    let text = std::str::from_utf8(&raw).map_err(|_| BAD)?;
    let mut fields = text.strip_suffix('\0').ok_or(BAD)?.split('\0');
    let changes = proposal.changes();
    let mut paths = BTreeSet::new();
    while let Some(header) = fields.next() {
        let mut parts = header.strip_prefix(':').ok_or(BAD)?.split(' ');
        let (Some(old), Some(mode @ ("100644" | "100755")), Some(_), Some(_), Some("M"), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(BAD.into());
        };
        let path = fields.next().ok_or(BAD)?;
        if old != mode || !changes.contains_key(path) || !paths.insert(path.to_owned()) {
            return Err(BAD.into());
        }
    }
    if paths.len() != 2 || paths.len() != changes.len() {
        return Err(BAD.into());
    }
    let selected = paths.into_iter().collect::<Vec<_>>();
    let observed = super::read_blobs(index, commit, &selected, 8 * 1024 * 1024)?;
    if &observed != changes {
        return Err(BAD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_leaf_roster_refuses_hidden_owners_controls_aliases_and_modes() {
        let files = Files::from([
            ("src/App.csproj".into(), String::new()),
            ("Directory.Build.props".into(), String::new()),
            ("src/Directory.Build.props".into(), String::new()),
            ("locks/App.packages.lock.json".into(), String::new()),
        ]);
        let known = aliases(&files).unwrap();
        let mut folded = String::new();
        for path in [
            "src/App.csproj",
            "Directory.Build.props",
            "src/Directory.Build.props",
            "locks/App.packages.lock.json",
            "src/Program.cs",
            "README.md",
            "docs/help.txt",
        ] {
            assert!(
                eligible(path, "100644", &files, &known, &mut folded),
                "{path}"
            );
        }
        for path in [
            "src/Other.csproj",
            "other/Lib.fsproj",
            "src/Directory.Build.targets",
            "src/Directory.Packages.props",
            "other/Directory.Build.props",
            "src/packages.config",
            "NuGet.Config",
            "src/global.json",
            "src/other.lock.json",
            "src/project.assets.json",
            "src/obj/other.txt",
            "src/bin/other.txt",
            "packages/pkg.txt",
            "src/.nuget/file.txt",
            "src/App.slnx",
            "src/build.rsp",
            "src/custom.nuspec",
            "SRC/other.txt",
            "Locks/other.txt",
            "src/app.csproj",
            "src/App.csproj./file.txt",
            "src/App.csproj/file.txt",
            "docs/資料.txt",
        ] {
            assert!(
                !eligible(path, "100644", &files, &known, &mut folded),
                "{path}"
            );
        }
        for mode in ["120000", "160000", "040000"] {
            assert!(!eligible("README.md", mode, &files, &known, &mut folded));
        }
        assert!(lock_name("lock.json.lock.json"));
        assert!(!lock_name("arbitrary.json"));
    }

    #[test]
    fn ordinary_repository_admits_only_explicit_regular_non_target_source() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../fixtures/nuget-cpm-source/repository-sdk-10.0.405.reference.json"
        ))
        .unwrap();
        let all: Files = serde_json::from_value(fixture["before"].clone()).unwrap();
        let extras: Vec<String> =
            serde_json::from_value(fixture["non_target_regular"].clone()).unwrap();
        let original: Files = all
            .iter()
            .filter(|(path, _)| !extras.contains(path))
            .map(|(p, v)| (p.clone(), v.clone()))
            .collect();
        let known = aliases(&original).unwrap();
        let mut folded = String::new();
        let mut prefixes = BTreeMap::new();
        let mut count = 0;
        for path in all.keys() {
            assert!(repository_entry(
                path,
                "100644",
                &original,
                &known,
                &mut folded,
                &mut prefixes,
                &mut count
            ));
        }
        assert!(!repository_entry(
            "readme.md",
            "100644",
            &original,
            &known,
            &mut folded,
            &mut prefixes,
            &mut count
        ));
        assert!(!repository_entry(
            "src/core/Directory.Build.props",
            "100644",
            &original,
            &known,
            &mut folded,
            &mut prefixes,
            &mut count
        ));
        assert!(!repository_entry(
            "src/core/Another.csproj",
            "100644",
            &original,
            &known,
            &mut folded,
            &mut prefixes,
            &mut count
        ));
        assert!(!repository_entry(
            "notes.txt",
            "100644",
            &original,
            &known,
            &mut folded,
            &mut prefixes,
            &mut count
        ));
        assert!(!repository_entry(
            "src/core/Core.cs",
            "100755",
            &original,
            &known,
            &mut folded,
            &mut prefixes,
            &mut count
        ));
    }
}
