//! Unsupported solver artifacts must not be silently retained by ordinary edits.
//! The lock names and owner boundaries come from the pinned managers. Read-only
//! dependency observations are not lock regeneration or publication authority.
mod extended;
pub(crate) use extended::Targets as ExtendedTargets;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const DIRECT: &str = "lock artifact requires paired verification";
pub(crate) const HOLD: &str = "solver companion artifact requires paired verification";

fn basename(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ' '])
}
fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(root, _)| root)
}

#[derive(Clone, Copy)]
enum Artifact {
    Composer,
    Pipenv,
    PythonSibling,
    Uv,
    Pixi,
    Helm,
    HelmLegacy,
}

fn kind(path: &str) -> Option<Artifact> {
    let name = basename(path);
    // Unknown lock grammars are intentionally not claimed here.
    if name.eq_ignore_ascii_case("composer.lock") {
        Some(Artifact::Composer)
    } else if name.eq_ignore_ascii_case("Pipfile.lock") {
        Some(Artifact::Pipenv)
    } else if ["poetry.lock", "pyproject.lock", "pdm.lock"]
        .iter()
        .any(|lock| name.eq_ignore_ascii_case(lock))
    {
        Some(Artifact::PythonSibling)
    } else if name.eq_ignore_ascii_case("uv.lock") {
        Some(Artifact::Uv)
    } else if name.eq_ignore_ascii_case("pixi.lock") {
        Some(Artifact::Pixi)
    } else if name.eq_ignore_ascii_case("Chart.lock") {
        Some(Artifact::Helm)
    } else if name.eq_ignore_ascii_case("requirements.lock") {
        Some(Artifact::HelmLegacy)
    } else {
        None
    }
}

pub(crate) fn artifact(path: &str) -> bool {
    kind(path).is_some() || extended::artifact(path)
}

#[derive(Default)]
pub(crate) struct Targets<'a> {
    composer: BTreeSet<&'a str>,
    pipenv: BTreeSet<&'a str>,
    pyproject: BTreeSet<&'a str>,
    pixi: BTreeSet<&'a str>,
    helm: BTreeSet<&'a str>,
    helm_legacy: BTreeSet<&'a str>,
}

impl<'a> Targets<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        let mut targets = Self::default();
        for path in paths {
            let name = basename(path);
            let dir = directory(path);
            if name.eq_ignore_ascii_case("composer.json") {
                targets.composer.insert(dir);
            } else if name.eq_ignore_ascii_case("Pipfile") {
                targets.pipenv.insert(dir);
            } else if name.eq_ignore_ascii_case("pyproject.toml") {
                targets.pyproject.insert(dir);
            } else if name.eq_ignore_ascii_case("pixi.toml") {
                targets.pixi.insert(dir);
            } else if ["Chart.yaml", "Chart.yml"]
                .iter()
                .any(|file| name.eq_ignore_ascii_case(file))
            {
                targets.helm.insert(dir);
            } else if ["requirements.yaml", "requirements.yml"]
                .iter()
                .any(|file| name.eq_ignore_ascii_case(file))
            {
                targets.helm_legacy.insert(dir);
            }
        }
        targets
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.composer.is_empty()
            && self.pipenv.is_empty()
            && self.pyproject.is_empty()
            && self.pixi.is_empty()
            && self.helm.is_empty()
            && self.helm_legacy.is_empty()
    }

    pub(crate) fn conflicts(&self, path: &str) -> bool {
        let dir = directory(path);
        match kind(path) {
            Some(Artifact::Composer) => self.composer.contains(dir),
            Some(Artifact::Pipenv) => self.pipenv.contains(dir),
            Some(Artifact::PythonSibling) => self.pyproject.contains(dir),
            Some(Artifact::Uv) => {
                // The pinned uv processor finds a sibling OR parent lock.
                // A root or ancestor may own an edited pyproject. Without
                // actual workspace membership/lock evidence, conservatively hold.
                self.pyproject.contains(dir)
                    || if dir.is_empty() {
                        !self.pyproject.is_empty()
                    } else {
                        let prefix = &path[..=dir.len()];
                        self.pyproject
                            .range(prefix..)
                            .next()
                            .is_some_and(|root| root.starts_with(prefix))
                    }
            }
            Some(Artifact::Pixi) => self.pyproject.contains(dir) || self.pixi.contains(dir),
            Some(Artifact::Helm) => self.helm.contains(dir),
            Some(Artifact::HelmLegacy) => self.helm_legacy.contains(dir),
            None => false,
        }
    }
}

pub(crate) fn check(group: &crate::Group, files: &BTreeMap<String, String>) -> Result<(), String> {
    let paths = group.updates.iter().map(|update| update.dep.file.as_str());
    let targets = Targets::new(paths.clone());
    let extended = ExtendedTargets::new(paths);
    if (!targets.is_empty() || !extended.is_empty())
        && files
            .keys()
            .any(|path| targets.conflicts(path) || extended.conflicts(path))
    {
        return Err(HOLD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_owner_uses_the_pinned_sibling_or_uv_ancestor_boundary() {
        let targets = Targets::new(
            [
                "composer/app/composer.json",
                "py/pkg/pyproject.toml",
                "venv/Pipfile",
                "env/pixi.toml",
                "charts/sample/Chart.yaml",
                "legacy/requirements.yml",
            ]
            .into_iter(),
        );
        for lock in [
            "composer/app/COMPOSER.LOCK",
            "uv.lock",
            "py/uv.lock",
            "py/pkg/uv.lock",
            "py/pkg/poetry.lock",
            "py/pkg/pyproject.lock",
            "py/pkg/pdm.lock",
            "py/pkg/pixi.lock",
            "venv/Pipfile.lock",
            "env/pixi.lock",
            "charts/sample/Chart.lock",
            "legacy/requirements.lock",
        ] {
            assert!(targets.conflicts(lock), "{lock}");
        }
        for lock in [
            "composer/composer.lock",
            "composer/app-legacy/composer.lock",
            "p/uv.lock",
            "py/pkg-old/uv.lock",
            "py/pkg/child/uv.lock",
            "py/poetry.lock",
            "env-old/pixi.lock",
            "venv/child/Pipfile.lock",
            "charts/Chart.lock",
            "charts/sample-old/Chart.lock",
            "legacy/Chart.lock",
            "legacy/other/requirements.lock",
            "Cargo.lock",
        ] {
            assert!(!targets.conflicts(lock), "{lock}");
        }
        assert!(artifact("some/pdm.LOCK."));
        assert!(!artifact("pdm.lock.backup"));
    }
}
