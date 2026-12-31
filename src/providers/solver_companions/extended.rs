//! Additional unmodeled lock artifacts from the pinned Bazel/Conan/Swift/
//! Devbox/Mix/Rebar/Julia/Cabal managers. Only known path forms are held; no solver is executed.
use std::collections::BTreeSet;

fn basename(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['.', ' '])
}
fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(root, _)| root)
}
fn suffix(name: &str, expected: &str) -> bool {
    name.len()
        .checked_sub(expected.len())
        .and_then(|start| name.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(expected))
}

#[derive(Clone, Copy)]
enum Marker {
    Bazel,
    Conan,
    Swift,
    Devbox,
    Mix,
    Rebar,
    Julia,
    Cabal,
}

fn julia_project(name: &str) -> bool {
    ["Project.toml", "JuliaProject.toml"]
        .iter()
        .any(|p| name.eq_ignore_ascii_case(p))
}

fn julia_manifest(name: &str) -> bool {
    if ["Manifest.toml", "JuliaManifest.toml"]
        .iter()
        .any(|p| name.eq_ignore_ascii_case(p))
    {
        return true;
    }
    let prefix = ["Manifest-v", "JuliaManifest-v"].into_iter().find(|p| {
        name.get(..p.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(p))
    });
    let Some(version) = prefix
        .and_then(|p| name.get(p.len()..))
        .filter(|v| suffix(v, ".toml"))
        .and_then(|v| v.get(..v.len() - 5))
    else {
        return false;
    };
    let Some((major, minor)) = version.split_once('.') else {
        return false;
    };
    [major, minor]
        .iter()
        .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}

fn marker(path: &str) -> Option<Marker> {
    let name = basename(path);
    if name.eq_ignore_ascii_case("MODULE.bazel.lock") {
        Some(Marker::Bazel)
    } else if name.eq_ignore_ascii_case("conan.lock") {
        Some(Marker::Conan)
    } else if suffix(name, "Package.resolved") {
        // The fixed Swift manager searches SCM tracked paths by suffix,
        // including a separate Xcode workspace. No backup suffix matches.
        Some(Marker::Swift)
    } else if name.eq_ignore_ascii_case("devbox.lock") {
        Some(Marker::Devbox)
    } else if name.eq_ignore_ascii_case("mix.lock") {
        Some(Marker::Mix)
    } else if name.eq_ignore_ascii_case("rebar.lock") {
        Some(Marker::Rebar)
    } else if julia_manifest(name) {
        Some(Marker::Julia)
    } else if ["cabal.project.freeze", "stack.yaml.lock"]
        .iter()
        .any(|p| name.eq_ignore_ascii_case(p))
        || suffix(name, ".cabal.freeze")
    {
        Some(Marker::Cabal)
    } else {
        None
    }
}

pub(super) fn artifact(path: &str) -> bool {
    marker(path).is_some()
}

#[derive(Default)]
pub(crate) struct Targets<'a> {
    bazel: BTreeSet<&'a str>,
    conan: BTreeSet<&'a str>,
    devbox: BTreeSet<&'a str>,
    swift: bool,
    mix: BTreeSet<&'a str>,
    rebar: BTreeSet<&'a str>,
    julia: BTreeSet<&'a str>,
    julia_projects: BTreeSet<&'a str>,
    cabal: BTreeSet<&'a str>,
}

impl<'a> Targets<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        let mut targets = Self::default();
        for path in paths {
            let name = basename(path);
            let dir = directory(path);
            if name.eq_ignore_ascii_case("MODULE.bazel") || suffix(name, ".MODULE.bazel") {
                targets.bazel.insert(dir);
            } else if ["conanfile.txt", "conanfile.py"]
                .iter()
                .any(|file| name.eq_ignore_ascii_case(file))
            {
                targets.conan.insert(dir);
            } else if name.eq_ignore_ascii_case("devbox.json") {
                targets.devbox.insert(dir);
            } else if name.eq_ignore_ascii_case("mix.exs") {
                targets.mix.insert(dir);
            } else if name.eq_ignore_ascii_case("rebar.config") {
                targets.rebar.insert(dir);
            } else if suffix(name, ".cabal") {
                targets.cabal.insert(dir);
            } else if julia_project(name) {
                targets.julia.insert(dir);
                targets.julia_projects.insert(path);
            } else if name.eq_ignore_ascii_case("Package.swift") {
                // Only the actual supported manifest basename is claimed.
                // A name such as Package.swift.backup is not this input.
                targets.swift = true;
            }
        }
        targets
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.bazel.is_empty()
            && self.conan.is_empty()
            && self.devbox.is_empty()
            && !self.swift
            && self.mix.is_empty()
            && self.rebar.is_empty()
            && self.julia.is_empty()
            && self.cabal.is_empty()
    }

    pub(crate) fn conflicts(&self, path: &str) -> bool {
        let dir = directory(path);
        // An ancestor or alternate same-directory Julia project can select
        // a workspace/custom manifest not identifiable from default lock
        // basenames alone. Generic edits must not assume that owner absent.
        let julia_owner = || {
            self.julia.contains(dir)
                || if dir.is_empty() {
                    !self.julia.is_empty()
                } else {
                    let prefix = &path[..=dir.len()];
                    self.julia
                        .range(prefix..)
                        .next()
                        .is_some_and(|root| root.starts_with(prefix))
                }
        };
        if julia_project(basename(path)) && !self.julia_projects.contains(path) && julia_owner() {
            return true;
        }
        let cabal_owner = || {
            self.cabal.contains(dir)
                || if dir.is_empty() {
                    !self.cabal.is_empty()
                } else {
                    let prefix = &path[..=dir.len()];
                    self.cabal
                        .range(prefix..)
                        .next()
                        .is_some_and(|root| root.starts_with(prefix))
                }
        };
        if ["cabal.project", "cabal.project.local", "stack.yaml"]
            .iter()
            .any(|name| basename(path).eq_ignore_ascii_case(name))
            && cabal_owner()
        {
            return true;
        }
        match marker(path) {
            Some(Marker::Bazel) => self.bazel.contains(dir),
            Some(Marker::Devbox) => self.devbox.contains(dir),
            Some(Marker::Conan) => {
                // Pinned Conan selects a sibling/parent lock. This hold
                // protects possible ownership before its graph is modeled.
                self.conan.contains(dir)
                    || if dir.is_empty() {
                        !self.conan.is_empty()
                    } else {
                        let prefix = &path[..=dir.len()];
                        self.conan
                            .range(prefix..)
                            .next()
                            .is_some_and(|root| root.starts_with(prefix))
                    }
            }
            Some(marker @ (Marker::Mix | Marker::Rebar)) => {
                let targets = match marker {
                    Marker::Mix => &self.mix,
                    _ => &self.rebar,
                };
                // Both pinned extractors read sibling or ancestor lockfiles.
                targets.contains(dir)
                    || if dir.is_empty() {
                        !targets.is_empty()
                    } else {
                        let prefix = &path[..=dir.len()];
                        targets
                            .range(prefix..)
                            .next()
                            .is_some_and(|root| root.starts_with(prefix))
                    }
            }
            Some(Marker::Julia) => julia_owner(),
            Some(Marker::Cabal) => cabal_owner(),
            Some(Marker::Swift) => self.swift,
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_scope_matches_sibling_ancestor_or_repository_wide_marker_rules() {
        let targets = Targets::new(
            [
                "bazel/a/part.MODULE.bazel",
                "conan/app/member/conanfile.py",
                "env/local/devbox.json",
                "swift/app/Package.swift",
            ]
            .into_iter(),
        );
        for path in [
            "bazel/a/MODULE.bazel.lock",
            "conan.lock",
            "conan/conan.lock",
            "conan/app/conan.lock",
            "conan/app/member/conan.lock",
            "env/local/devbox.lock",
            "Other.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved",
            "swift/app/Package.resolved",
            "swift/SomePackage.resolved",
        ] {
            assert!(targets.conflicts(path), "{path}");
        }
        for path in [
            "bazel/MODULE.bazel.lock",
            "bazel/a-other/MODULE.bazel.lock",
            "conan/app/member-old/conan.lock",
            "conan/app/member/child/conan.lock",
            "env/devbox.lock",
            "env/local-old/devbox.lock",
            "swift/app/Package.resolved.bak",
            "swift/app/Package.swift",
            "Cargo.lock",
        ] {
            assert!(!targets.conflicts(path), "{path}");
        }
        let non_swift =
            Targets::new(["swift/app/Package.swift.backup", "src/README.md"].into_iter());
        assert!(!non_swift.conflicts("swift/app/Package.resolved"));
        assert!(artifact("app/MODULE.BAZEL.LOCK."));
        assert!(artifact("nested/Package.resolved"));
        assert!(!artifact("nested/Package.resolved.bak"));
    }
}
