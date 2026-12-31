//! Snapshot-bound memoization of the conservative unlocked Cargo and NuGet guards.
//!
//! Keep precisely the existing admission decisions. A successful check can be
//! reused only for the identical manifest in the same immutable snapshot and
//! within one planning call; failures still stop planning immediately.
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;
const CARGO_HOLD: &str = "Cargo literal profile requires the original unlocked root manifest";
const NUGET_HOLD: &str = "NuGet default requires the original unlocked project";

#[derive(Default)]
pub(super) struct Memo<'a> {
    files: Option<&'a Files>,
    cargo_root: bool,
    nuget_projects: BTreeSet<&'a str>,
}

impl<'a> Memo<'a> {
    pub(super) fn new(files: Option<&'a Files>) -> Self {
        Self {
            files,
            ..Self::default()
        }
    }

    pub(super) fn cargo(&mut self, path: &str) -> Result<(), String> {
        // Compatible releases in an existing Cargo lock are not represented
        // by a manifest update. Keep the exact prior hold for all non-root,
        // workspace, nested-manifest, lock and missing-snapshot cases.
        let files = self.files.ok_or(CARGO_HOLD)?;
        if path != "Cargo.toml" {
            return Err(CARGO_HOLD.into());
        }
        if self.cargo_root {
            return Ok(());
        }
        if files.keys().any(|path| {
            path.rsplit('/').next() == Some("Cargo.lock")
                || (path != "Cargo.toml" && path.ends_with("/Cargo.toml"))
        }) || files.get("Cargo.toml").is_none_or(|body| {
            body.parse::<toml_edit::DocumentMut>()
                .map_or(true, |doc| doc.contains_key("workspace"))
        }) {
            return Err(CARGO_HOLD.into());
        }
        self.cargo_root = true;
        Ok(())
    }

    pub(super) fn nuget(&mut self, path: &str) -> Result<(), String> {
        // A bare NuGet version is a minimum bound. A missing manifest
        // update must never certify the lock current. Preserve the existing
        // provider's per-project lock and shared-property scope check.
        let files = self.files.ok_or(NUGET_HOLD)?;
        if self.nuget_projects.contains(path) {
            return Ok(());
        }
        let (key, _) = files
            .get_key_value(path)
            .filter(|_| path.ends_with(".csproj"))
            .ok_or(NUGET_HOLD)?;
        let scope = crate::providers::nuget::Scope::collect(std::iter::once(path))?;
        for (candidate, content) in files {
            if scope.needs_source(candidate)? && crate::providers::nuget::has_lock_setting(content)
            {
                return Err(crate::providers::nuget::HOLD.into());
            }
        }
        // Store only the borrowed key owned by the immutable snapshot, not a
        // copied caller key or a global authorization decision.
        self.nuget_projects.insert(key.as_str());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_reuses_only_exact_unlocked_root_and_never_across_snapshots() {
        let original = Files::from([(
            "Cargo.toml".into(),
            "[dependencies]\na = \"1.0.0\"\nb = \"1.0.0\"".into(),
        )]);
        let mut memo = Memo::new(Some(&original));
        for _ in 0..1000 {
            assert_eq!(memo.cargo("Cargo.toml"), Ok(()));
        }
        assert!(memo.cargo_root);
        assert_eq!(memo.cargo("other/Cargo.toml"), Err(CARGO_HOLD.into()));
        for path in ["Cargo.lock", "other/Cargo.lock", "other/Cargo.toml"] {
            let mut changed = original.clone();
            changed.insert(path.into(), String::new());
            let mut fresh = Memo::new(Some(&changed));
            assert_eq!(fresh.cargo("Cargo.toml"), Err(CARGO_HOLD.into()));
            assert!(!fresh.cargo_root);
        }
        for source in ["[workspace]", "[broken"] {
            let mut changed = original.clone();
            changed.insert("Cargo.toml".into(), source.into());
            assert_eq!(
                Memo::new(Some(&changed)).cargo("Cargo.toml"),
                Err(CARGO_HOLD.into())
            );
        }
        assert_eq!(Memo::new(None).cargo("Cargo.toml"), Err(CARGO_HOLD.into()));
        assert_eq!(
            Memo::new(Some(&Files::new())).cargo("Cargo.toml"),
            Err(CARGO_HOLD.into())
        );
    }

    #[test]
    fn nuget_memo_is_per_exact_project_and_retains_transitive_property_holds() {
        let original = Files::from([
            ("app/A.csproj".into(), "<Project/>".into()),
            ("app/B.csproj".into(), "<Project/>".into()),
            ("other/C.csproj".into(), "<Project/>".into()),
            ("app/packages.B.lock.json".into(), "{}".into()),
            (
                "other/Directory.Build.props".into(),
                "<RestorePackagesWithLockFile/>".into(),
            ),
            ("app/notes.json".into(), "RestoreLockedMode".into()),
        ]);
        let mut memo = Memo::new(Some(&original));
        for _ in 0..1000 {
            assert_eq!(memo.nuget("app/A.csproj"), Ok(()));
        }
        assert_eq!(memo.nuget_projects.len(), 1);
        assert_eq!(
            memo.nuget("app/B.csproj"),
            Err(crate::providers::nuget::HOLD.into())
        );
        assert_eq!(
            memo.nuget("other/C.csproj"),
            Err(crate::providers::nuget::HOLD.into())
        );
        assert_eq!(memo.nuget("app/Missing.csproj"), Err(NUGET_HOLD.into()));
        assert_eq!(memo.nuget("app/notes.json"), Err(NUGET_HOLD.into()));
        assert_eq!(memo.nuget_projects.len(), 1);
        let mut changed = original.clone();
        changed.insert(
            "Directory.Build.props".into(),
            "<NuGetLockFilePath/>".into(),
        );
        assert_eq!(
            Memo::new(Some(&changed)).nuget("app/A.csproj"),
            Err(crate::providers::nuget::HOLD.into())
        );
        assert_eq!(
            Memo::new(None).nuget("app/A.csproj"),
            Err(NUGET_HOLD.into())
        );
    }
}
