//! Shared contracts for the two-pass native and pinned peer fixtures.
use renovo::{planner, providers, publish};
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    config: String,
    files: BTreeMap<String, String>,
    releases: BTreeMap<String, Vec<String>>,
    updated: BTreeMap<String, String>,
}

pub fn verify(raw: &str, name: &str, dependencies: usize, edits: usize) -> Result<(), String> {
    let fixture: Fixture = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    assert_ne!(fixture.files, fixture.updated);
    assert!(fixture.files.keys().eq(fixture.updated.keys()));
    for (files, expected) in [(&fixture.files, 1), (&fixture.updated, 0)] {
        let mut deps = Vec::new();
        for (file, contents) in files {
            deps.extend(providers::extract(file, contents)?);
        }
        assert_eq!(deps.len(), dependencies);
        let (groups, warnings) = planner::plan_with_files(
            &[&fixture.config],
            &BTreeMap::new(),
            &deps,
            &fixture.releases,
            None,
            None,
            Some(files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), expected);
        if let Some(group) = groups.first() {
            assert_eq!(group.name, name);
            assert_eq!(group.updates.len(), edits);
            assert_eq!(publish::reconstruct(group, files)?, fixture.updated);
        }
    }
    Ok(())
}
