//! Complete immutable tree admission for the explicit Go leaf local branch.
//! No worker, remote publication, generic stage or recovery authorization.
use crate::lockfile::go_sums::leaf::GoLeafProposal;
use std::{collections::BTreeMap, iter};
type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported Go leaf branch layout";
const MAX_TRACKED: usize = 4096;
const MAX_ALIAS_BYTES: usize = 8 * 1024 * 1024;

fn reserved(name: &str) -> bool {
    name.ends_with(".mod")
        || name.ends_with(".sum")
        || name.ends_with(".work")
        || matches!(
            name,
            "vendor"
                | ".goenv"
                | "goenv"
                | "go.env"
                | ".go-version"
                | ".goenv-version"
                | ".gvmrc"
                | ".tool-versions"
                | ".mise.toml"
                | "mise.toml"
                | ".mise"
                | ".gitmodules"
        )
}

fn portable(part: &str) -> bool {
    if part.is_empty()
        || part.len() > 128
        || part.ends_with(['.', ' '])
        || !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+@".contains(&b))
    {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        && !stem
            .strip_prefix("com")
            .or_else(|| stem.strip_prefix("lpt"))
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
}

fn eligible(path: &str, mode: &str, files: &Files, module_directory: &str) -> bool {
    if !matches!(mode, "100644" | "100755")
        || path.len() > 512
        || !super::valid_path(path)
        || path.split('/').count() > 32
        || !path.split('/').all(portable)
    {
        return false;
    }
    if files.contains_key(path) {
        // The particular regular files passed the sealed verifier. Parent
        // directories cannot themselves hide a reserved environment.
        return path.rsplit_once('/').is_none_or(|(dir, _)| {
            !dir.split('/')
                .any(|part| reserved(&part.to_ascii_lowercase()))
        });
    }
    let folded = path.to_ascii_lowercase();
    if folded.split('/').any(reserved) {
        return false;
    }
    // An unrelated Go source outside the selected nested module could
    // indicate an omitted module. Ordinary unrelated documents are fine.
    !folded.ends_with(".go") || path.starts_with(module_directory)
}

struct Roster {
    aliases: BTreeMap<String, (String, bool)>,
    budget: usize,
    tracked: usize,
    reviewed: usize,
}

impl Roster {
    fn new() -> Self {
        Self {
            aliases: BTreeMap::new(),
            budget: MAX_ALIAS_BYTES,
            tracked: 0,
            reviewed: 0,
        }
    }

    // Check the full tree's ASCII aliases (including directories and file
    // vs directory collisions), not just the selected path pair. Explicit
    // count and aggregate name budgets keep memory bounded.
    fn admit(&mut self, path: &str, mode: &str, files: &Files, module_directory: &str) -> bool {
        if self.tracked >= MAX_TRACKED || !eligible(path, mode, files, module_directory) {
            return false;
        }
        let folded = path.to_ascii_lowercase();
        for end in path
            .match_indices('/')
            .map(|(end, _)| end)
            .chain(iter::once(path.len()))
        {
            let exact = &path[..end];
            let key = &folded[..end];
            let file = end == path.len();
            if let Some((previous, was_file)) = self.aliases.get(key) {
                // A directory can be visited repeatedly with the same
                // exact spelling. A leaf cannot be repeated or be an
                // ancestor of another tracked path.
                if previous != exact || *was_file || file {
                    return false;
                }
            } else {
                let Some(remaining) = self.budget.checked_sub(end.saturating_mul(2)) else {
                    return false;
                };
                self.budget = remaining;
                self.aliases
                    .insert(key.to_owned(), (exact.to_owned(), file));
            }
        }
        self.tracked += 1;
        if files.contains_key(path) {
            self.reviewed += 1;
        }
        true
    }
}

pub(super) fn check(base: &str, proposal: &GoLeafProposal) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let directory = proposal.manifest().strip_suffix("go.mod").ok_or(BAD)?;
    if originals.len() != 2
        || changes.len() != 2
        || proposal.lock() != format!("{directory}go.sum")
        || [proposal.manifest(), proposal.lock()]
            .into_iter()
            .any(|path| !originals.contains_key(path) || !changes.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err("Go leaf snapshot mismatch".into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| {
        roster.admit(path, mode, originals, directory)
    })?;
    if roster.reviewed != originals.len() {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_mvs(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let directory = proposal.manifest().strip_suffix("go.mod").ok_or(BAD)?;
    if originals.len() != 2
        || changes.len() != 2
        || proposal.lock() != format!("{directory}go.sum")
        || [proposal.manifest(), proposal.lock()]
            .into_iter()
            .any(|path| !originals.contains_key(path) || !changes.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err("Go MVS snapshot mismatch".into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| {
        roster.admit(path, mode, originals, directory)
    })?;
    if roster.reviewed != originals.len() {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_mvs_multilevel(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::multilevel::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let directory = proposal.manifest().strip_suffix("go.mod").ok_or(BAD)?;
    if originals.len() != 2
        || changes.len() != 2
        || proposal.lock() != format!("{directory}go.sum")
        || [proposal.manifest(), proposal.lock()]
            .into_iter()
            .any(|path| !originals.contains_key(path) || !changes.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err("Go multilevel MVS snapshot mismatch".into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| {
        roster.admit(path, mode, originals, directory)
    })?;
    if roster.reviewed != originals.len() {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_mvs_grouped(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::grouped::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let directory = proposal.manifest().strip_suffix("go.mod").ok_or(BAD)?;
    if originals.len() != 2
        || changes.len() != 2
        || proposal.lock() != format!("{directory}go.sum")
        || [proposal.manifest(), proposal.lock()]
            .into_iter()
            .any(|path| !originals.contains_key(path) || !changes.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err("Go grouped MVS snapshot mismatch".into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| {
        roster.admit(path, mode, originals, directory)
    })?;
    if roster.reviewed != originals.len() {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn check_mvs_fanout(
    base: &str,
    proposal: &crate::lockfile::go_sums::mvs::fanout::Proposal,
) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let directory = proposal.manifest().strip_suffix("go.mod").ok_or(BAD)?;
    if originals.len() != 2
        || changes.len() != 2
        || proposal.lock() != format!("{directory}go.sum")
        || [proposal.manifest(), proposal.lock()]
            .into_iter()
            .any(|path| !originals.contains_key(path) || !changes.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err("Go fanout MVS snapshot mismatch".into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| {
        roster.admit(path, mode, originals, directory)
    })?;
    if roster.reviewed != originals.len() {
        return Err(BAD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_go_leaf_roster_rejects_other_modules_controls_and_portable_aliases() {
        let files = Files::from([
            ("apps/member/go.mod".into(), String::new()),
            ("apps/member/go.sum".into(), String::new()),
        ]);
        let scope = "apps/member/";
        let mut roster = Roster::new();
        for path in [
            "apps/member/go.mod",
            "apps/member/go.sum",
            "apps/member/project.go",
            "README.md",
            "docs/readme.md",
            ".github/workflows/check.yml",
        ] {
            assert!(roster.admit(path, "100644", &files, scope), "{path}");
        }
        for path in [
            "go.work",
            "go.work.sum",
            "other/go.mod",
            "other/go.sum",
            "vendor/modules.txt",
            "apps/member/vendor/leaf.go",
            "apps/member/extra.mod",
            "apps/member/deps.sum",
            "apps/member/.goenv",
            ".go-version",
            "mise.toml",
            ".gitmodules",
            "apps/outside.go",
            "APPS/member/help.txt",
            "apps/member/GO.MOD",
            "apps/member/go.mod/file.txt",
            "apps/member/PROJECT.go",
            "README.MD",
            "README.md",
            "apps/member/aux.txt",
            "apps/member/CON .txt",
            "apps/member/COM0.txt",
            "apps/member/README. ",
            "apps/member/資料.md",
        ] {
            assert!(!roster.admit(path, "100644", &files, scope), "{path}");
        }
        assert!(!roster.admit("link", "120000", &files, scope));
        assert!(!roster.admit("module", "160000", &files, scope));
        assert_eq!(roster.reviewed, 2);
    }
}
