//! Literal registry references are scoped to the leading build options.
#[path = "support/provider_fixture.rs"]
mod provider_fixture;
use renovo::{planner, providers, publish};
use std::collections::BTreeMap;

#[test]
fn last_external_image_sets_the_final_role_even_after_platform_froms() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/dockerfile-platform.json"),
        "images",
        4,
        2,
    )
}

#[test]
fn external_image_updates_only_option_tokens_and_preserves_command_text() -> Result<(), String> {
    let body = concat!(
        "FROM scratch AS base\r\n",
        "COPY --from=base /x /y\r\n",
        "COPY --from=0 /a /b\r\n",
        "COPY --chown=10:20 --from=repo:5000/team/tool:1.2 /1.2 /out\r\n",
        "RUN --mount=type=bind,from=repo:5000/team/tool:1.2,target=/bin echo 1.2\r\n",
        "RUN echo --mount=from=other:1.2\r\n",
        "# COPY --from=ignored:1.2 /x /y\r\n",
    );
    let deps = providers::extract("Dockerfile", body)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].name, "repo:5000/team/tool");
    let releases = BTreeMap::from([("docker:repo:5000/team/tool".into(), vec!["1.10".into()])]);
    let config = "{versioning:'docker'}";
    let groups = planner::plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    let files = BTreeMap::from([("Dockerfile".into(), body.into())]);
    let patch = publish::reconstruct(&groups[0], &files)?;
    let expected = body.replace(
        "from=repo:5000/team/tool:1.2",
        "from=repo:5000/team/tool:1.10",
    );
    assert_eq!(patch["Dockerfile"], expected);
    let updated = providers::extract("Dockerfile", &expected)?;
    assert!(planner::plan(config, &updated, &releases)?.is_empty());
    Ok(())
}

#[test]
fn unsupported_references_never_create_an_editable_pin() -> Result<(), String> {
    for instruction in [
        "COPY --from=repo/tool:1.2@sha256:abcd /x /y",
        "COPY --from=\"repo/tool:1.2\" /x /y",
        "COPY --from=repo/tool:$VERSION /x /y",
        "COPY --from=repo/tool:1.2 --from=other:1.2 /x /y",
        "COPY /x --from=repo/tool:1.2 /y",
        "COPY -- --from=repo/tool:1.2 /x /y",
        "RUN --mount=from=repo/tool:1.2,from=other:1.2 echo x",
        "RUN --mount=from=repo/tool:1.2@sha256:abcd echo x",
        "RUN echo '--mount=from=repo/tool:1.2'",
        "RUN --mount=from=repo/tool:1.2",
    ] {
        let body = format!("FROM scratch\n{instruction}\n");
        assert!(providers::extract("Dockerfile", &body)?.is_empty());
    }
    let conflict = "FROM node:20\nCOPY --from=node:21 /x /y";
    assert!(providers::extract("Dockerfile", conflict).is_err());
    Ok(())
}

#[test]
fn frontend_directive_is_scoped_to_the_start_of_the_file() -> Result<(), String> {
    let first = "# SyNtAx = docker/dockerfile:1.1.7\r\n";
    let body = format!("{first}FROM scratch\r\n{first}");
    let deps = providers::extract("Dockerfile", &body)?;
    assert_eq!(deps.len(), 1);
    let releases = BTreeMap::from([("docker:docker/dockerfile".into(), vec!["1.1.8".into()])]);
    let files = BTreeMap::from([("Dockerfile".into(), body.clone())]);
    let config = "{versioning:'docker',groupName:'docker {{depType}}'}";
    let (groups, warnings) = planner::plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "docker syntax");
    let patched = publish::reconstruct(&groups[0], &files)?;
    assert_eq!(patched["Dockerfile"], body.replacen("1.1.7", "1.1.8", 1));
    for line in [
        "\n# syntax=docker/dockerfile:1.1.7",
        "# other\n# syntax=docker/dockerfile:1.1.7",
        "# syntax=docker/dockerfile:1.1.7@sha256:bad",
        "# syntax=docker/dockerfile:$TAG",
        "# syntax=docker/dockerfile:1.1.7 trailing",
    ] {
        assert!(providers::extract("Dockerfile", line)?.is_empty());
        assert!(providers::edit(line, &groups[0].updates[0]).is_err());
    }
    let conflict = format!("{first}FROM docker/dockerfile:1.1.7");
    assert!(providers::extract("Dockerfile", &conflict).is_err());
    Ok(())
}

#[test]
fn platform_qualified_local_stages_preserve_the_last_external_role() -> Result<(), String> {
    let config = "{versioning:'docker',groupName:'docker {{depType}}'}";
    let releases = BTreeMap::from([("docker:node".into(), vec!["22".into()])]);
    for instruction in [
        "FROM --platform=$BUILDPLATFORM build AS tools",
        "FROM --platform=${TARGETPLATFORM} scratch AS tools",
        "FROM \\\r\n --platform=linux/arm64 build AS tools",
    ] {
        let text = format!(
            "FROM node:20 AS build\r\n{instruction}\r\nFROM tools AS final\r\nCOPY --from=tools /x /y\r\n"
        );
        let deps = providers::extract("Dockerfile", &text)?;
        assert_eq!(deps.len(), 1);
        let files = BTreeMap::from([("Dockerfile".into(), text.clone())]);
        let (groups, warnings) = planner::plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "docker final (major)");
        let patched = publish::reconstruct(&groups[0], &files)?;
        assert_eq!(patched["Dockerfile"], text.replace("node:20", "node:22"));
    }
    for line in [
        "FROM scratch AS BUILD",
        "FROM --platform=linux/arm64 build AS Build",
    ] {
        let input = format!("FROM node:20 AS build\n{line}\n");
        assert!(providers::extract("Dockerfile", &input).is_err());
    }
    for line in [
        "FROM --platform=linux/arm64 unknown",
        "FROM --platform= build",
        "FROM --platform=linux/arm64 build AS tools extra",
    ] {
        let input = format!("FROM node:20 AS build\n{line}\n");
        let deps = providers::extract("Dockerfile", &input)?;
        let files = BTreeMap::from([("Dockerfile".into(), input)]);
        assert!(
            planner::plan_with_files(
                &[config],
                &BTreeMap::new(),
                &deps,
                &releases,
                None,
                None,
                Some(&files)
            )
            .is_err()
        );
    }
    Ok(())
}
