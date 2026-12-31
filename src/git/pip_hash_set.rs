//! Closed standalone tracked requirements roster for the explicit new
//! local hash-set branch. Do not infer solver or external source authority.
use crate::lockfile::pip::hash_set::HashSetProposal;
use std::{collections::BTreeMap, iter};

const BAD: &str = "unsupported hashed requirements artifact-set branch layout";
const MAX_TRACKED: usize = 4096;
const MAX_ALIAS_BYTES: usize = 8 * 1024 * 1024;

fn reserved(name: &str) -> bool {
    name.contains("requirements")
        || name.starts_with("constraints")
        || name.ends_with(".whl")
        || (name.starts_with("pylock.") && name.ends_with(".toml"))
        || matches!(
            name,
            "pyproject.toml"
                | "setup.py"
                | "setup.cfg"
                | "pip.conf"
                | "pip.ini"
                | ".pypirc"
                | "pipfile"
                | "pipfile.lock"
                | "poetry.lock"
                | "poetry.toml"
                | "pyproject.lock"
                | "uv.lock"
                | "uv.toml"
                | "pdm.lock"
                | "pdm.toml"
                | "tox.ini"
                | "noxfile.py"
                | "hatch.toml"
                | "pixi.toml"
                | "pixi.lock"
                | "environment.yml"
                | "environment.yaml"
                | "conda-lock.yml"
                | "conda-lock.yaml"
                | ".python-version"
                | "runtime.txt"
                | ".tool-versions"
                | ".mise.toml"
                | "mise.toml"
                | ".mise"
                | ".pip"
                | ".pdm"
                | ".poetry"
                | ".uv"
                | ".venv"
                | "venv"
                | ".tox"
                | ".nox"
                | "__pycache__"
                | ".pytest_cache"
                | ".mypy_cache"
                | ".ruff_cache"
                | "site-packages"
                | "vendor"
                | "wheels"
                | "wheelhouse"
                | "build"
                | "dist"
                | ".gitmodules"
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

fn eligible(path: &str, mode: &str, selected: &str) -> bool {
    if !matches!(mode, "100644" | "100755")
        || path.len() > 512
        || !super::valid_path(path)
        || path.split('/').count() > 32
        || !path.split('/').all(portable)
    {
        return false;
    }
    let folded = path.to_ascii_lowercase();
    if path == selected {
        // The selected literal filename is sealed by the verifier. A
        // conventional requirements directory containing that sole
        // selected file is allowed, but alternate owner/config dirs hold.
        return folded.rsplit_once('/').is_none_or(|(parent, _)| {
            !parent
                .split('/')
                .any(|part| part != "requirements" && reserved(part))
        });
    }
    !folded.split('/').any(reserved)
}

struct Roster {
    aliases: BTreeMap<String, (String, bool)>,
    budget: usize,
    tracked: usize,
    reviewed: bool,
}

impl Roster {
    fn new() -> Self {
        Self {
            aliases: BTreeMap::new(),
            budget: MAX_ALIAS_BYTES,
            tracked: 0,
            reviewed: false,
        }
    }

    fn admit(&mut self, path: &str, mode: &str, selected: &str) -> bool {
        if self.tracked >= MAX_TRACKED || !eligible(path, mode, selected) {
            return false;
        }
        let folded = path.to_ascii_lowercase();
        for end in path
            .match_indices('/')
            .map(|(end, _)| end)
            .chain(iter::once(path.len()))
        {
            let spelling = &path[..end];
            let key = &folded[..end];
            let file = end == path.len();
            if let Some((prior, was_file)) = self.aliases.get(key) {
                if prior != spelling || *was_file || file {
                    return false;
                }
            } else {
                let Some(remaining) = self.budget.checked_sub(end.saturating_mul(2)) else {
                    return false;
                };
                self.budget = remaining;
                self.aliases
                    .insert(key.to_owned(), (spelling.to_owned(), file));
            }
        }
        self.tracked += 1;
        if path == selected {
            self.reviewed = true;
        }
        true
    }
}

pub(super) fn check(base: &str, proposal: &HashSetProposal) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let selected = proposal.file();
    let basename = selected.rsplit('/').next().ok_or(BAD)?;
    if originals.len() != 1
        || changes.len() != 1
        || !basename.starts_with("requirements")
        || !basename.ends_with(".txt")
        || changes.get(selected).is_none_or(|candidate| {
            originals
                .get(selected)
                .is_none_or(|source| source == candidate)
        })
    {
        return Err(BAD.into());
    }
    let (observed, captured) = super::capture(&[selected.to_owned()])?;
    if observed != base || &captured != originals {
        return Err(BAD.into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| roster.admit(path, mode, selected))?;
    if !roster.reviewed {
        return Err(BAD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_set_roster_is_closed_portable_and_casefold_unique() {
        let selected = "service/requirements/requirements-prod.txt";
        let mut roster = Roster::new();
        for path in [
            selected,
            "service/src/app.py",
            "README.md",
            "docs/guide.md",
            ".github/workflows/test.yml",
        ] {
            assert!(roster.admit(path, "100644", selected), "{path}");
        }
        for path in [
            "other/requirements.txt",
            "other/requirements.in",
            "service/requirements/base.txt",
            "service/Constraints.txt",
            "service/pyproject.toml",
            "setup.py",
            "setup.cfg",
            "pip.conf",
            "other/.pip/pip.ini",
            ".pypirc",
            "Pipfile.lock",
            "poetry.lock",
            "pyproject.lock",
            "uv.lock",
            "uv.toml",
            "pdm.lock",
            "pylock.linux.toml",
            "conda-lock.yml",
            ".python-version",
            "service/__pycache__/module.pyc",
            "wheelhouse/package.whl",
            "vendor/module.txt",
            ".gitmodules",
            "SERVICE/notes.txt",
            "README.MD",
            "docs/guide.md/child.txt",
            "docs/aux.txt",
            "docs/COM0.txt",
            "docs/short name.md",
            "docs/資料.md",
        ] {
            assert!(!roster.admit(path, "100644", selected), "{path}");
        }
        assert!(!roster.admit("link", "120000", selected));
        assert!(!roster.admit("module", "160000", selected));
        assert!(roster.reviewed);
    }
}
