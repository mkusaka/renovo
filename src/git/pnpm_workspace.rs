//! Additional immutable-tree checks for the explicitly reviewed pnpm
//! workspace branch. No working-tree settings or files are evaluated.
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported pnpm workspace layout";

fn ancestors(files: &Files) -> BTreeSet<&str> {
    files
        .keys()
        .filter(|path| path.ends_with("/package.json"))
        .flat_map(|path| {
            path.match_indices('/')
                .map(move |(index, _)| &path[..index])
        })
        .collect()
}

fn eligible(
    path: &str,
    mode: &str,
    files: &Files,
    ancestors: &BTreeSet<&str>,
    folded: &mut String,
) -> bool {
    // Start with a closed, ASCII regular-file tree. Reject aliases before
    // deciding whether a path is related to the reviewed roster.
    if !matches!(mode, "100644" | "100755")
        || !path.is_ascii()
        || !super::valid_path(path)
        || path.split('/').any(|part| {
            part.ends_with(['.', ' '])
                || part.eq_ignore_ascii_case("node_modules")
                || part.eq_ignore_ascii_case(".pnpm-store")
        })
    {
        return false;
    }
    if path.bytes().any(|byte| byte.is_ascii_uppercase()) {
        folded.clear();
        folded.push_str(path);
        folded.make_ascii_lowercase();
        for (end, _) in path.match_indices('/') {
            if ancestors.contains(&folded[..end]) && path[..end] != folded[..end] {
                return false;
            }
        }
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    if files.contains_key(path) {
        return matches!(path, "pnpm-workspace.yaml" | "pnpm-lock.yaml") || name == "package.json";
    }
    // The explicit proposal owns every JavaScript manifest (including a
    // possible virtual root), marker and lock in this narrow repository.
    // Do not accept extra manager settings at another directory.
    path.split('/').all(|part| {
        !part.eq_ignore_ascii_case("package.json")
            && !part.eq_ignore_ascii_case("pnpm-lock.yaml")
            && super::allowed_leaf_name(part.as_bytes(), "pnpm-lock.yaml")
    })
}

pub(super) fn check(base: &str, files: &Files) -> Result<(), String> {
    if !(3..=67).contains(&files.len())
        || !files.contains_key("pnpm-workspace.yaml")
        || !files.contains_key("pnpm-lock.yaml")
    {
        return Err(BAD.into());
    }
    let paths = files.keys().cloned().collect::<Vec<_>>();
    let (observed, originals) = super::capture(&paths)?;
    if observed != base || &originals != files {
        return Err("pnpm workspace snapshot mismatch".into());
    }
    let ancestors = ancestors(files);
    let mut folded = String::new();
    super::check_tree(base, |path, _, mode| {
        eligible(path, mode, files, &ancestors, &mut folded)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracked_scope_excludes_hidden_controls_and_path_aliases() {
        let files = Files::from([
            ("pnpm-workspace.yaml".into(), String::new()),
            ("pnpm-lock.yaml".into(), String::new()),
            ("apps/api/package.json".into(), String::new()),
            ("apps/web/package.json".into(), String::new()),
        ]);
        let parents = ancestors(&files);
        let mut folded = String::new();
        for path in [
            "pnpm-workspace.yaml",
            "pnpm-lock.yaml",
            "apps/api/package.json",
            "apps/web/package.json",
            "README.md",
            "apps/api/src/file.ts",
            "docs/package.json.notes",
        ] {
            assert!(
                eligible(path, "100644", &files, &parents, &mut folded),
                "{path}"
            );
        }
        for path in [
            "package.json",
            "apps/idle/package.json",
            "apps/api/PACKAGE.JSON",
            "apps/api/package.json.",
            "Apps/api/file.ts",
            "apps/API/file.ts",
            "apps/api/package.json/file.ts",
            "apps/inner/pnpm-workspace.yaml",
            "apps/web/pnpm-lock.yaml",
            "PNPM-LOCK.YAML",
            "apps/api/.npmrc",
            "configs/.PNPMFILE.CJS",
            ".yarn/releases/yarn.js",
            "apps/api/node_modules/pkg/index.js",
            ".pnpm-store/store/item",
            "package-lock.json",
            "other/bun.lock",
            "other/yarn.lock",
            "apps\\api\\package.json",
            "docs/資料.txt",
        ] {
            assert!(
                !eligible(path, "100644", &files, &parents, &mut folded),
                "{path}"
            );
        }
        for mode in ["120000", "160000", "040000"] {
            assert!(!eligible("README.md", mode, &files, &parents, &mut folded));
        }
    }
}
