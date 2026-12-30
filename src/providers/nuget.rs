//! Keep manifest-only edits from bypassing unsupported NuGet lock updates.
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

type Files = BTreeMap<String, String>;

static LOCK_SETTING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i-u:NuGetLockFilePath|RestorePackagesWithLockFile|RestoreLockedMode)")
        .expect("MSBuild lock properties")
});

pub(crate) fn manifest(name: &str) -> bool {
    super::xml::nuget_file(name) && name != "packages.config"
}

pub(crate) fn has_lock_setting(source: &str) -> bool {
    LOCK_SETTING.is_match(source)
}

pub(crate) fn shared(name: &str) -> bool {
    name.ends_with(".props") || name.ends_with(".targets")
}

// NuGet.Client probes this name before packages.lock.json. Only spaces
// become underscores. Dots in the project stem remain significant.
pub(crate) fn project_lock(name: &str) -> Option<String> {
    let (stem, _) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| format!("packages.{}.lock.json", stem.replace(' ', "_")))
}

pub(crate) fn named_lock(name: &str) -> bool {
    let Some((prefix, rest)) = name.split_once('.') else {
        return false;
    };
    const SUFFIX: &str = ".lock.json";
    prefix.eq_ignore_ascii_case("packages")
        && rest.len() > SUFFIX.len()
        && rest
            .get(rest.len() - SUFFIX.len()..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(SUFFIX))
}

// Central version declarations can affect multiple projects. Without an
// evaluated import graph even a project outside this directory may import it.
fn any_locked_project(files: &Files) -> bool {
    files.iter().any(|(file, source)| {
        let name = file.rsplit('/').next().unwrap_or_default();
        name.eq_ignore_ascii_case("packages.lock.json")
            || named_lock(name)
            || (super::xml::nuget_file(name) && LOCK_SETTING.is_match(source))
    })
}

fn locked(file: &str, source: &str, files: &Files) -> bool {
    if LOCK_SETTING.is_match(source) {
        return true;
    }
    let mut path = String::with_capacity(file.len() + 24);
    let ancestors = file.rmatch_indices('/').map(|(i, _)| i + 1).chain([0]);
    for (depth, start) in ancestors.enumerate() {
        path.clear();
        path.push_str(&file[..start]);
        if depth == 0 {
            path.push_str("packages.lock.json");
            if files.contains_key(&path) {
                return true;
            }
            if let Some(lock) = project_lock(&file[start..]) {
                path.truncate(start);
                path.push_str(&lock);
                if files.contains_key(&path) {
                    return true;
                }
            }
        }
        // A nearer props file may import a parent. Do not interpret project
        // expressions, conditions, or repository-controlled paths here.
        for name in [
            "Directory.Build.props",
            "Directory.Build.targets",
            "Directory.Packages.props",
        ] {
            path.truncate(start);
            path.push_str(name);
            if files.get(&path).is_some_and(|s| LOCK_SETTING.is_match(s)) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn check(file: &str, source: &str, files: &Files) -> Result<(), String> {
    let name = file.rsplit('/').next().unwrap_or_default();
    if !manifest(name) {
        return Ok(());
    }
    let held = if shared(name) {
        any_locked_project(files)
    } else {
        locked(file, source, files)
    };
    if held {
        return Err("NuGet lock verification required".into());
    }
    Ok(())
}
