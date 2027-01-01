//! Standalone Yarn dedupe local branch boundary. No worker, generic
//! lock-only authority or remote stage grant.
use crate::lockfile::yarn::dedupe::{DedupeProposal, LOCK, MANIFEST};
use std::{
    collections::{BTreeMap, BTreeSet},
    iter,
};

const BAD: &str = "unsupported reviewed Yarn dedupe branch layout";
const MAX_TRACKED: usize = 4096;
const MAX_ALIAS_BYTES: usize = 8 * 1024 * 1024;

fn reserved(name: &str) -> bool {
    name.starts_with(".yarn")
        || name.starts_with(".pnp")
        || name.starts_with(".pnpm")
        || name.ends_with(".tgz")
        || name.ends_with(".tar.gz")
        || matches!(
            name,
            "package.json"
                | "yarn.lock"
                | "package-lock.json"
                | "npm-shrinkwrap.json"
                | "pnpm-lock.yaml"
                | "pnpm-workspace.yaml"
                | "pnpm-workspace.yml"
                | "pnpmfile.cjs"
                | "pnpmfile.mjs"
                | "bun.lock"
                | "bun.lockb"
                | "bunfig.toml"
                | ".bunfig.toml"
                | ".npmrc"
                | ".npm"
                | ".npmignore"
                | ".node-version"
                | ".nvmrc"
                | ".tool-versions"
                | ".mise.toml"
                | "mise.toml"
                | ".mise"
                | ".gitmodules"
                | "node_modules"
                | "bower.json"
                | ".bowerrc"
                | "vendor"
                | "cache"
                | "yarn-error.log"
                | "yarn-install.log"
        )
}

fn portable(part: &str) -> bool {
    if part.is_empty()
        || part.len() > 128
        || part.ends_with(['.', ' '])
        || !part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-+@".contains(&byte))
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
            .is_some_and(|value| value.len() == 1 && value.as_bytes()[0].is_ascii_digit())
}

fn eligible(
    path: &str,
    mode: &str,
    manifest_name: &str,
    lock_name: &str,
    extra_root: Option<&str>,
    reserved: fn(&str) -> bool,
) -> bool {
    if !matches!(mode, "100644" | "100755")
        || path.len() > 512
        || !super::valid_path(path)
        || path.split('/').count() > 32
        || !path.split('/').all(portable)
    {
        return false;
    }
    (path == manifest_name || path == lock_name || extra_root == Some(path))
        || !path.to_ascii_lowercase().split('/').any(reserved)
}

#[derive(Default)]
struct Roster {
    aliases: BTreeMap<String, (String, bool)>,
    alias_bytes: usize,
    tracked: usize,
    reviewed: usize,
}

impl Roster {
    #[cfg(test)]
    fn admit(&mut self, path: &str, mode: &str) -> bool {
        self.admit_for(path, mode, MANIFEST, LOCK, None, reserved)
    }

    fn admit_for(
        &mut self,
        path: &str,
        mode: &str,
        manifest_name: &str,
        lock_name: &str,
        extra_root: Option<&str>,
        reserved: fn(&str) -> bool,
    ) -> bool {
        if self.tracked >= MAX_TRACKED
            || !eligible(path, mode, manifest_name, lock_name, extra_root, reserved)
        {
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
                if previous != exact || *was_file || file {
                    return false;
                }
            } else {
                let Some(total) = self.alias_bytes.checked_add(end.saturating_mul(2)) else {
                    return false;
                };
                if total > MAX_ALIAS_BYTES {
                    return false;
                }
                self.alias_bytes = total;
                self.aliases
                    .insert(key.to_owned(), (exact.to_owned(), file));
            }
        }
        self.tracked += 1;
        if path == manifest_name || path == lock_name || extra_root == Some(path) {
            self.reviewed += 1;
        }
        true
    }
}

pub(super) fn check(base: &str, proposal: &DedupeProposal) -> Result<(), String> {
    check_pair(base, proposal.originals(), proposal.changes(), LOCK, BAD)
}

/// Common closed standalone Node roster for sealed read-only-derived
/// lock-only transactions, with exactly one selected root lock.
pub(super) fn check_pair(
    base: &str,
    originals: &BTreeMap<String, String>,
    changes: &BTreeMap<String, String>,
    lock_name: &str,
    bad: &'static str,
) -> Result<(), String> {
    check_pair_for(base, originals, changes, MANIFEST, lock_name, reserved, bad)
}

pub(super) fn check_pair_for(
    base: &str,
    originals: &BTreeMap<String, String>,
    changes: &BTreeMap<String, String>,
    manifest_name: &str,
    lock_name: &str,
    reserved: fn(&str) -> bool,
    bad: &'static str,
) -> Result<(), String> {
    if originals.len() != 2
        || changes.len() != 2
        || !originals.contains_key(manifest_name)
        || originals.get(manifest_name) != changes.get(manifest_name)
        || !originals.contains_key(lock_name)
        || changes
            .get(lock_name)
            .is_none_or(|lock| originals.get(lock_name) == Some(lock))
    {
        return Err(bad.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err(bad.into());
    }
    let mut roster = Roster::default();
    super::check_tree(base, |path, _, mode| {
        roster.admit_for(path, mode, manifest_name, lock_name, None, reserved)
    })?;
    if roster.reviewed != 2 {
        return Err(bad.into());
    }
    Ok(())
}

/// Same strict closed standalone roster as the existing lock-only mode,
/// but the separate sealed paired transaction must change both files.
pub(super) fn check_changed_pair_for(
    base: &str,
    originals: &BTreeMap<String, String>,
    changes: &BTreeMap<String, String>,
    manifest_name: &str,
    lock_name: &str,
    reserved: fn(&str) -> bool,
    bad: &'static str,
) -> Result<(), String> {
    if originals.len() != 2
        || changes.len() != 2
        || [manifest_name, lock_name].iter().any(|path| {
            !originals.contains_key(*path)
                || changes
                    .get(*path)
                    .is_none_or(|value| originals.get(*path) == Some(value))
        })
    {
        return Err(bad.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err(bad.into());
    }
    let mut roster = Roster::default();
    super::check_tree(base, |path, _, mode| {
        roster.admit_for(path, mode, manifest_name, lock_name, None, reserved)
    })?;
    if roster.reviewed != 2 {
        return Err(bad.into());
    }
    Ok(())
}

/// Bun's explicit committed private registry control is an additional
/// unchanged original blob, not an allowed ordinary path or a permission
/// to inspect any other registry. Its exact bytes were already validated.
pub(super) fn check_bun_mirror(
    base: &str,
    originals: &BTreeMap<String, String>,
    changes: &BTreeMap<String, String>,
) -> Result<(), String> {
    const MANIFEST: &str = "package.json";
    const LOCK: &str = "bun.lock";
    const CONTROL: &str = "bunfig.toml";
    const BAD: &str = "unsupported reviewed Bun mirror branch layout";
    if originals.len() != 3
        || changes.len() != 2
        || !originals.contains_key(MANIFEST)
        || !changes.contains_key(MANIFEST)
        || !originals.contains_key(LOCK)
        || !originals.contains_key(CONTROL)
        || changes
            .get(LOCK)
            .is_none_or(|lock| originals.get(LOCK) == Some(lock))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err(BAD.into());
    }
    let mut roster = Roster::default();
    super::check_tree(base, |path, _, mode| {
        roster.admit_for(path, mode, MANIFEST, LOCK, Some(CONTROL), reserved)
    })?;
    if roster.reviewed != 3 {
        return Err(BAD.into());
    }
    Ok(())
}

/// Strict paired standalone UV source. Both original files must be
/// committed at the captured base; no hidden config, alternative solver
/// artifact, nested project, local wheel/archive, alias or nonregular
/// tree entry can borrow the observed private TLS receipt.
pub(super) fn check_uv_https(
    base: &str,
    originals: &BTreeMap<String, String>,
    changes: &BTreeMap<String, String>,
) -> Result<(), String> {
    const MANIFEST: &str = "pyproject.toml";
    const LOCK: &str = "uv.lock";
    const BAD: &str = "unsupported reviewed uv HTTPS branch layout";
    fn reserved_uv(name: &str) -> bool {
        matches!(
            name,
            "pyproject.toml"
                | "uv.lock"
                | "uv.toml"
                | ".uv"
                | ".uvrc"
                | ".python-version"
                | ".python-versions"
                | ".venv"
                | "venv"
                | ".env"
                | ".envrc"
                | "sitecustomize.py"
                | "usercustomize.py"
                | "setup.py"
                | "setup.cfg"
                | "poetry.lock"
                | "pipfile"
                | "pipfile.lock"
                | "pdm.lock"
                | "pdm.toml"
                | ".pdm-python"
                | "pip.conf"
                | ".pip"
                | ".gitmodules"
                | ".tool-versions"
                | ".mise.toml"
                | "mise.toml"
                | ".mise"
                | "vendor"
                | "wheelhouse"
                | "dist"
                | "build"
        ) || name.starts_with("requirements")
            || name.starts_with("constraints")
            || name.ends_with(".whl")
            || name.ends_with(".tar.gz")
            || name.ends_with(".zip")
    }
    if originals.len() != 2
        || changes.len() != 2
        || [MANIFEST, LOCK].iter().any(|path| {
            !originals.contains_key(*path)
                || changes
                    .get(*path)
                    .is_none_or(|new| originals.get(*path) == Some(new))
        })
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err(BAD.into());
    }
    let mut roster = Roster::default();
    super::check_tree(base, |path, _, mode| {
        roster.admit_for(path, mode, MANIFEST, LOCK, None, reserved_uv)
    })?;
    if roster.reviewed != 2 {
        return Err(BAD.into());
    }
    Ok(())
}

/// Generic stage/recovery cannot distinguish the receipt of a lock-only
/// Yarn transaction. Preserve existing paired (same-directory manifest and
/// lock) changes, including multi-manager verified-group candidates.
pub(super) fn check_paired<'a>(paths: impl Iterator<Item = &'a str> + Clone) -> Result<(), String> {
    let manifests: BTreeSet<_> = paths
        .clone()
        .filter_map(|path| match path.rsplit_once('/') {
            Some((dir, MANIFEST)) => Some(dir),
            None if path == MANIFEST => Some(""),
            _ => None,
        })
        .collect();
    for path in paths {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        if name.eq_ignore_ascii_case(LOCK) && !manifests.contains(dir) {
            return Err("Yarn lock-only candidate requires reviewed local verification".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_roster_checks_only_regular_portable_single_project() {
        let mut roster = Roster::default();
        for path in [
            MANIFEST,
            LOCK,
            "README.md",
            "src/app.ts",
            ".github/workflows/ci.yml",
        ] {
            assert!(roster.admit(path, "100644"), "{path}");
        }
        for path in [
            "PACKAGE.JSON",
            "YARN.LOCK",
            "nested/package.json",
            "other/yarn.lock",
            "pnpm-workspace.yaml",
            ".npmrc",
            ".yarnrc",
            ".yarnrc.yml",
            ".yarn/releases/runtime.js",
            ".pnp.cjs",
            ".node-version",
            "npm-shrinkwrap.json",
            "other/PNPM-LOCK.YAML",
            "bun.lockb",
            "node_modules/fixture/index.js",
            ".tool-versions",
            "vendor/leaf.tgz",
            "src/TEST.tar.gz",
            ".gitmodules",
            "SRC/other.ts",
            "src/app.ts/other",
            "README.MD",
            "docs/aux.txt",
            "docs/report .",
        ] {
            assert!(!roster.admit(path, "100644"), "{path}");
        }
        assert!(!roster.admit("link", "120000"));
        assert!(!roster.admit("module", "160000"));
        assert_eq!(roster.reviewed, 2);
    }

    #[test]
    fn generic_boundary_holds_only_unpaired_yarn_lock_changes() {
        for paths in [
            vec!["yarn.lock"],
            vec!["lib/yarn.lock", "package.json"],
            vec!["lib/yarn.lock", "lib/PACKAGE.JSON"],
            vec!["lib/YARN.LOCK", "other/package.json"],
            vec!["a/package.json", "a/yarn.lock", "b/yarn.lock"],
        ] {
            assert!(check_paired(paths.iter().copied()).is_err(), "{paths:?}");
        }
        for paths in [
            vec!["package.json"],
            vec!["yarn.lock", "package.json"],
            vec![
                "lib/package.json",
                "lib/yarn.lock",
                "Cargo.toml",
                "Cargo.lock",
            ],
            vec![
                "a/package.json",
                "a/yarn.lock",
                "b/package.json",
                "b/yarn.lock",
            ],
            vec!["package-lock.json"],
        ] {
            assert!(check_paired(paths.iter().copied()).is_ok(), "{paths:?}");
        }
    }
}
