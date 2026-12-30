//! Multi-stage FROM instructions share a dependency only when the exact tag agrees.
use renovo::{Update, planner, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = "containers/release.Dockerfile";
const IMAGE: &str = "registry.example:5000/team/build";
const TAG: &str = "v9.1-alpine3.20";
const NEXT: &str = "v10.11-alpine3.20";

fn dockerfile(tag: &str) -> String {
    format!(
        "# FROM {IMAGE}:{TAG}\r\nFROM --platform=$BUILDPLATFORM {IMAGE}:{tag} AS build\r\nRUN echo '{IMAGE}:{TAG}'\r\nFROM build AS tools\r\nFROM {IMAGE}:{tag} AS test\r\nCOPY --from=tools /out /out\r\nFROM {IMAGE}:{TAG}@sha256:{} AS pinned\r\nfrom --platform=linux/arm64 {IMAGE}:{tag} as runtime\r\n",
        "a".repeat(64)
    )
}

#[test]
fn one_update_changes_all_and_only_matching_stage_tags() -> Result<(), String> {
    let original = dockerfile(TAG);
    let deps = providers::extract(FILE, &original)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].name, IMAGE);
    let releases = BTreeMap::from([(
        format!("docker:{IMAGE}"),
        vec![
            NEXT.into(),
            "v22.0-slim".into(),
            "v23.0.1-alpine3.20".into(),
        ],
    )]);
    let config = "{versioning:'docker'}";
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one image group".into());
    };
    assert_eq!(group.updates.len(), 1);
    let files = BTreeMap::from([(FILE.to_string(), original.clone())]);
    let expected = BTreeMap::from([(FILE.to_string(), dockerfile(NEXT))]);
    assert_eq!(publish::reconstruct(group, &files)?, expected);
    let revision = "a".repeat(40);
    publish::validate(group, &files, &expected, &revision, &revision)?;
    let partial = BTreeMap::from([(FILE.to_string(), expected[FILE].replacen(NEXT, TAG, 1))]);
    assert!(publish::validate(group, &files, &partial, &revision, &revision).is_err());
    assert!(providers::edit(&expected[FILE], &group.updates[0]).is_err());
    assert!(
        planner::plan(
            config,
            &providers::extract(FILE, &expected[FILE])?,
            &releases
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn conflicting_pins_heredocs_and_continuations_cannot_be_rewritten() -> Result<(), String> {
    let source = "FROM node:20 AS build\nFROM node:20 AS runtime\n";
    let mut update = Update {
        dep: providers::extract("Containerfile", source)?.remove(0),
        next: "22".into(),
    };
    for invalid in [
        source.replacen("runtime", "BUILD", 1),
        source.replacen("node:20", "node:19", 1),
        source.replacen("node:20", "node:20-slim", 1),
        "FROM node:20\nRUN <<'BLOCK'\nFROM node:20\nBLOCK\n".into(),
    ] {
        assert!(providers::extract("Containerfile", &invalid).is_err());
        assert!(providers::edit(&invalid, &update).is_err());
    }
    for escape in ["\\", "`"] {
        let input =
            format!("# escape={escape}\nRUN echo {escape}\n# note\n  FROM node:20\n{source}");
        assert_eq!(
            providers::edit(&input, &update)?,
            input.replace("node:20 AS", "node:22 AS")
        );
    }
    for bad in ["22.1", "22-slim", "vv22", "22\nRUN echo"] {
        update.next = bad.into();
        assert!(providers::edit(source, &update).is_err());
    }
    Ok(())
}

#[test]
fn bicep_registry_module_pins_still_use_docker_precision_and_flavor() -> Result<(), String> {
    let source =
        "module app 'br:example.org/team/app:1.2-slim' = { // preserve\n  name: 'app'\n}\n";
    let deps = providers::extract("modules/main.bicep", source)?;
    let [dep] = deps.as_slice() else {
        return Err("expected one Bicep image".into());
    };
    assert_eq!(
        (
            dep.manager.as_str(),
            dep.datasource.as_str(),
            dep.name.as_str()
        ),
        ("bicep", "docker", "example.org/team/app")
    );
    let mut update = Update {
        dep: dep.clone(),
        next: "1.10-slim".into(),
    };
    let edited = providers::edit(source, &update)?;
    assert_eq!(edited, source.replace("1.2-slim", "1.10-slim"));
    assert_eq!(
        providers::extract("modules/main.bicep", &edited)?[0].current,
        update.next
    );
    assert!(providers::edit(&edited, &update).is_err());
    for bad in ["1.10", "1.10.0-slim", "1.10-full"] {
        update.next = bad.into();
        assert!(providers::edit(source, &update).is_err());
    }
    for unsupported in ["1.2.3+build", "latest", "1.2-slim@sha256:abc"] {
        assert!(
            providers::extract("main.bicep", &source.replace("1.2-slim", unsupported))?.is_empty()
        );
    }
    Ok(())
}

#[test]
fn continued_stage_preserves_physical_lines_and_offsets() -> Result<(), String> {
    for source in [
        "FROM \\ \nnginx:1.20\n",
        "FROM \\\r\n   nginx:1.20 AS web\r\nFROM web\r\n",
        "\u{feff}FROM \\ \n --platform=linux/amd64 nginx:1.20\n",
        "FROM nginx:1.20 AS first\nFROM \\\n\tnginx:1.20 AS second\n",
    ] {
        let deps = providers::extract(FILE, source)?;
        assert_eq!(deps.len(), 1);
        let releases = BTreeMap::from([("docker:nginx".into(), vec!["1.21".into()])]);
        let config = "{versioning:'docker'}";
        let groups = planner::plan(config, &deps, &releases)?;
        let update = &groups[0].updates[0];
        let edited = providers::edit(source, update)?;
        assert_eq!(edited, source.replace("nginx:1.20", "nginx:1.21"));
        let after = providers::extract(FILE, &edited)?;
        assert_eq!(after.len(), 1);
        assert!(planner::plan(config, &after, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn continued_stage_does_not_unfold_command_text_or_escape_directives() -> Result<(), String> {
    for source in [
        "FROM scratch\nRUN echo \\\nFROM \\\n nginx:1.20\n",
        "# escape=`\nFROM \\\n nginx:1.20\n",
        "FROM \\\n nginx:1.20@sha256:abcd\n",
        "FROM \\\n nginx:1.20 extra\n",
        "FROM \\\n nginx:1.20 \\\n as build\n",
    ] {
        assert!(providers::extract(FILE, source)?.is_empty());
    }
    let conflicting = "FROM \\\n nginx:1.20\nFROM \\\n nginx:1.21\n";
    assert!(providers::extract(FILE, conflicting).is_err());
    Ok(())
}
