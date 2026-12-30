//! A Dockerfile dependency role belongs to the consuming instruction.
use renovo::{Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

const CONFIG: &str = "{versioning:'docker',separateMajorMinor:false,packageRules:[{matchDepTypes:['stage','final'],groupName:'docker {{depType}}'}]}";
fn run(path: &str, body: &str, config: &str) -> Result<Vec<Group>, String> {
    let files = BTreeMap::from([(path.into(), body.into())]);
    let deps = providers::extract(path, body)?;
    let releases = BTreeMap::from([
        ("docker:node".into(), vec!["20.2.0".into()]),
        ("docker:alpine".into(), vec!["3.19".into()]),
    ]);
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn stage_order_is_independent_of_the_global_argument_location() -> Result<(), String> {
    for (body, final_tag, stage_tag) in [
        (
            "FROM node:20.1.0 AS build\nFROM alpine:3.18\nCOPY --from=build /src /out\n",
            "3.18",
            "20.1.0",
        ),
        (
            "FROM node:20.1.0 AS build\r\nRUN --mount=type=cache,target=/root/.npm npm ci\r\nFROM alpine:3.18\r\n",
            "3.18",
            "20.1.0",
        ),
        (
            "ARG NODE_VERSION=20.1.0\r\nFROM alpine:3.18\r\nFROM node:${NODE_VERSION}\r\n",
            "20.1.0",
            "3.18",
        ),
        (
            "FROM node:20.1.0 AS a\nFROM node:20.1.0 AS b\nFROM alpine:3.18\nCOPY --from=0 /src /out\n",
            "3.18",
            "20.1.0",
        ),
        (
            "FROM node:20.1.0 AS build\nCOPY --from=alpine:3.18 /a /b",
            "3.18",
            "20.1.0",
        ),
        (
            "FROM node:20.1.0\nRUN --mount=type=bind,from=alpine:3.18,target=/x echo x",
            "3.18",
            "20.1.0",
        ),
        (
            "FROM node:20.1.0 AS a\nCOPY --from=alpine:3.18 /a /b\nRUN --mount=from=a echo x",
            "3.18",
            "20.1.0",
        ),
    ] {
        for file in [
            "Dockerfile",
            "worker/Containerfile",
            "Dockerfile.debug",
            "build.test.Dockerfile",
        ] {
            let files = BTreeMap::from([(file.into(), body.into())]);
            let groups = run(file, body, CONFIG)?;
            assert_eq!(groups.len(), 2);
            for (group, label, tag) in [
                (&groups[0], "docker final", final_tag),
                (&groups[1], "docker stage", stage_tag),
            ] {
                assert_eq!(group.name, label);
                assert_eq!(group.updates.len(), 1);
                let next = if tag == "3.18" { "3.19" } else { "20.2.0" };
                assert_eq!(
                    publish::reconstruct(group, &files)?[file],
                    body.replace(tag, next)
                );
            }
        }
    }
    Ok(())
}

#[test]
fn final_registry_stage_ignores_scratch_and_named_stages() -> Result<(), String> {
    for tail in [
        "FROM scratch\nCOPY --from=build /a /b",
        "FROM build",
        "FROM build AS result\nFROM result",
    ] {
        let body = format!("FROM node:20.1.0 AS build\n{tail}\n");
        let groups = run("Dockerfile", &body, "{groupName:'{{depType}}'}")?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "final");
        assert_eq!(groups[0].updates[0].dep.name, "node");
    }
    Ok(())
}

#[test]
fn unsupported_or_ambiguous_roles_fail_without_weakening_extraction() {
    for body in [
        "FROM node:20.1.0 AS build\nFROM node:20.1.0",
        "FROM node:20.1.0\nCOPY --from=alpine:3.18@sha256:123 /a /b",
        "FROM node:20.1.0\nRUN --mount=from=alpine:$TAG,target=/x echo x",
        "FROM node:20.1.0\nCOPY --from=node:20.1.0 /a /b",
        "FROM node:20.1.0\nRUN --mount=from=alpine:3.18,from=node:20.1.0 echo x",
        "FROM node:20.1.0\nRUN --mount=type=cache,target=/root/.npm",
        "FROM node:20.1.0\nRUN --mount=type=cache,target=/root/.npm --mount=from=other:1 echo x",
        "FROM node:20.1.0\nRUN --mount=type=cache,target=/$HOME/.npm echo x",
        "FROM node:20.1.0\nRUN --mount=type=cache,target=/root/../tmp echo x",
        "FROM node:20.1.0\nRUN --mount=type=cache,target=/root/.npm,target=/tmp echo x",
        "FROM node:20.1.0\nFROM alpine:latest",
        "FROM node:20.1.0\nFROM node:$MISSING_TAG",
        "FROM node:20.1.0\nFROM alpine@sha256:012345",
        "FROM node:20.1.0\nCOPY --from=+0 /a /b",
        "ARG TAG=20.1.0\nFROM node:$TAG AS build\nFROM node:${TAG}",
        "ARG TAG=20.1.0\nFROM node:$TAG AS build\nFROM alpine:$TAG",
        "FROM node:20.1.0\nFROM node:20.2.0",
        "FROM node:20.1.0\nRUN echo word \\\n  more",
    ] {
        assert!(run("Dockerfile", body, CONFIG).is_err(), "{body}");
    }
}

#[test]
fn exclusion_presets_still_hold_ambiguous_docker_roles() -> Result<(), String> {
    let same = "FROM node:20.1.0 AS first\nFROM node:20.1.0";
    let config = "{extends:[':disableDevDependencies'],groupName:'mixed'}";
    assert!(run("Dockerfile", same, config).is_err());
    let groups = run("Dockerfile", "FROM node:20.1.0", config)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "mixed");
    let groups = run("Dockerfile", same, "{groupName:'legacy'}")?;
    assert_eq!(groups.len(), 1);
    Ok(())
}
