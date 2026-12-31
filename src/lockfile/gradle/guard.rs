//! Ordinary Gradle edits cannot stand in for regenerated dependency
//! locks or independently verified artifact metadata.
use super::{CATALOG, XML};
use std::collections::BTreeMap;

pub(crate) const HOLD: &str = "Gradle dependency artifact verification required";

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn artifact(path: &str) -> bool {
    let name = basename(path).to_ascii_lowercase();
    name.ends_with(".lockfile")
        || matches!(name.as_str(), "versions.lock" | "verification-metadata.xml")
}

pub(crate) fn catalog(path: &str) -> bool {
    basename(path)
        .to_ascii_lowercase()
        .ends_with(".versions.toml")
}

pub(crate) fn manifest(path: &str) -> bool {
    let name = basename(path).to_ascii_lowercase();
    catalog(path)
        || name.ends_with(".gradle")
        || name.ends_with(".gradle.kts")
        || matches!(name.as_str(), "gradle.properties" | "versions.props")
}

/// Keep read-only observations available for dependency declarations, but
/// a custom direct artifact edit cannot be planned as an ordinary update.
pub(crate) fn direct(group: &crate::Group) -> Result<(), String> {
    for update in &group.updates {
        if artifact(&update.dep.file) {
            if update.dep.file == XML {
                return Err("Gradle verification metadata requires paired evidence".into());
            }
            return Err(HOLD.into());
        }
    }
    Ok(())
}

pub(crate) fn ordinary(
    group: &crate::Group,
    files: &BTreeMap<String, String>,
) -> Result<(), String> {
    direct(group)?;
    if group
        .updates
        .iter()
        .any(|update| manifest(&update.dep.file))
        && files.keys().any(|path| artifact(path))
    {
        // Preserve the established exact root diagnostic.
        if files.contains_key(XML)
            && group
                .updates
                .iter()
                .any(|update| update.dep.file == CATALOG)
        {
            return Err("Gradle catalog requires paired verification metadata".into());
        }
        return Err(HOLD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_and_manifest_names_cover_default_and_consistent_versions_forms() {
        for file in [
            "gradle.lockfile",
            "sub/project.lockfile",
            "app/versions.lock",
            "app/gradle/verification-metadata.xml",
            "nested/VERIFICATION-METADATA.XML",
        ] {
            assert!(artifact(file));
        }
        for file in [
            "gradle/libs.versions.toml",
            "other.versions.toml",
            "subprojects/build.gradle.kts",
            "build.gradle",
            "settings.gradle",
            "versions.props",
            "gradle.properties",
        ] {
            assert!(manifest(file));
        }
        assert!(!manifest("gradle/wrapper/gradle-wrapper.properties"));
        assert!(!artifact("package-lock.json"));
        assert!(!artifact("Gemfile.lock"));
    }
}
