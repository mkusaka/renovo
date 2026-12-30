//! Global Dockerfile arguments are editable only as isolated version literals.
use renovo::{Update, planner, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = "build/Dockerfile";
const CONFIG: &str = "{versioning:'docker',separateMajorMinor:false}";
const SOURCE: &str = "# NODE_TAG=20-alpine\r\nARG NODE_TAG=20-alpine\r\nFROM --platform=$BUILDPLATFORM node:${NODE_TAG} AS build\r\nRUN echo 20-alpine\r\nFROM node:$NODE_TAG AS test\r\n";

#[test]
fn global_tag_changes_once_and_remains_bound_to_its_image() -> Result<(), String> {
    let deps = providers::extract(FILE, SOURCE)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].current, "20-alpine");
    let releases = BTreeMap::from([(
        "docker:node".into(),
        ["22-alpine", "23-slim"].map(String::from).to_vec(),
    )]);
    let groups = planner::plan(CONFIG, &deps, &releases)?;
    let group = &groups[0];
    let files = BTreeMap::from([(FILE.into(), SOURCE.into())]);
    let output = publish::reconstruct(group, &files)?;
    let expected = SOURCE.replace("ARG NODE_TAG=20-", "ARG NODE_TAG=22-");
    assert_eq!(output[FILE], expected);
    let rev = "a".repeat(40);
    publish::validate(group, &files, &output, &rev, &rev)?;
    let foreign = BTreeMap::from([(FILE.into(), expected.replace("node:", "other:"))]);
    assert!(publish::validate(group, &files, &foreign, &rev, &rev).is_err());
    assert!(providers::edit(&expected, &group.updates[0]).is_err());
    assert!(planner::plan(CONFIG, &providers::extract(FILE, &expected)?, &releases)?.is_empty());
    Ok(())
}

#[test]
fn declaration_order_precedes_reference_order_and_literal_stages() -> Result<(), String> {
    let input = "ARG Z_VERSION=1.2.3\nARG A_TAG=1.2.3\nFROM org/app:1.2.3 AS build\nFROM org/app:$A_TAG AS test\nFROM org/app:${Z_VERSION}\n";
    let deps = providers::extract(FILE, input)?;
    assert_eq!(deps.len(), 1);
    let update = Update {
        dep: deps[0].clone(),
        next: "2.10.11".into(),
    };
    assert_eq!(
        providers::edit(input, &update)?,
        input.replace("1.2.3", "2.10.11")
    );
    assert!(
        providers::edit(
            &input.replace("Z_VERSION=1.2.3", "Z_VERSION=1.2.4"),
            &update
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn shared_shadowed_or_indirect_references_hold_the_file() -> Result<(), String> {
    let update = Update {
        dep: providers::extract(FILE, SOURCE)?.remove(0),
        next: "22-alpine".into(),
    };
    for extra in [
        "ARG NODE_TAG",
        "ARG NODE_TAG=20-alpine",
        "FROM other:$NODE_TAG",
        "FROM node:${NODE_TAG}-slim",
        "FROM node:$NODE_TAG@sha256:abc",
        "FROM node:19-alpine",
        "ARG ALIAS=$NODE_TAG",
        "RUN echo ${NODE_TAG}",
        "RUN echo \\one\\\n  two",
        "RUN <<EOF\nFROM node:$NODE_TAG\nEOF",
        "FROM --platform=$NODE_TAG node:$NODE_TAG",
    ] {
        let input = format!("{SOURCE}{extra}\n");
        assert!(providers::extract(FILE, &input).is_err(), "{extra}");
        assert!(providers::edit(&input, &update).is_err());
    }
    Ok(())
}

#[test]
fn dynamic_unrelated_and_local_arguments_do_not_grant_updates() -> Result<(), String> {
    for input in [
        "ARG TAG=latest\nFROM node:$TAG",
        "ARG TAG=20\nFROM node:${TAG:-22}",
        "ARG TAG=20\nFROM node:${TAG}-alpine",
        "ARG TAG=20\nFROM node:$TAG@sha256:abc",
        "FROM scratch\nARG TAG=20\nFROM node:${TAG}",
        "ARG IMAGE=node:20\nFROM ${IMAGE}-alpine",
        "ARG IMAGE=node:20@sha256:abc\nFROM $IMAGE",
        "ARG IMAGE=node:$TAG\nFROM $IMAGE",
        "ARG IMAGE=node:20\nFROM scratch",
        "ARG IMAGE=registry:65536/team/app:1.2\nFROM $IMAGE",
        "ARG HTTP_PROXY=20\nFROM node:$HTTP_PROXY",
        "ARG TARGETARCH=20\nFROM node:$TARGETARCH",
        "ARG TAG='20\nFROM node:$TAG",
        "ARG TAG='20'bad\nFROM node:$TAG",
        "ARG TAG='20\"\nFROM node:$TAG",
        "ARG TAG=20\nFROM node:$tag",
        "ARG TAG=20\nFROM node:$TAG_2",
    ] {
        assert!(providers::extract(FILE, input)?.is_empty(), "{input}");
    }
    Ok(())
}

#[test]
fn repeated_declarations_and_excess_candidates_fail_closed() -> Result<(), String> {
    let mut vars = String::new();
    for i in 0..64 {
        vars.push_str(&format!("ARG IMAGE_{i}_TAG=1.0\n"));
    }
    let stage = "FROM org/tool:$IMAGE_0_TAG\n";
    assert_eq!(
        providers::extract(FILE, &format!("{vars}{stage}"))?.len(),
        1
    );
    for extra in ["ARG EXTRA_TAG=1.0", "ARG IMAGE_0_TAG=latest"] {
        assert!(providers::extract(FILE, &format!("{vars}{extra}\n{stage}")).is_err());
    }
    Ok(())
}

#[test]
fn group_is_atomic_across_argument_and_literal_tags_with_pinned_stages() -> Result<(), String> {
    let digest = "a".repeat(64);
    let render = |node: &str, app: &str| {
        format!(
            "ARG NODE_TAG={node}\nFROM node:${{NODE_TAG}} AS build\nFROM org/app:{app} AS test\nFROM node:20-alpine@sha256:{digest} AS frozen\nFROM node:{node} AS runtime\n"
        )
    };
    let config = "{versioning:'docker',separateMajorMinor:false,packageRules:[{matchManagers:['dockerfile'],groupName:'container images'}]}";
    let source = render("20-alpine", "2.3.1");
    let files = BTreeMap::from([(FILE.to_owned(), source.clone())]);
    let releases = BTreeMap::from([
        ("docker:node".into(), vec!["122-alpine".into()]),
        ("docker:org/app".into(), vec!["2.4.0".into()]),
    ]);
    let deps = providers::extract(FILE, &source)?;
    assert_eq!(deps.len(), 2);
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one Docker group".into());
    };
    assert_eq!(group.name, "container images");
    assert_eq!(group.updates.len(), 2);
    let custom = renovo::custom::CustomManagers::default();
    assert_eq!(publish::check_plan(group, &files, &custom)?, [FILE]);
    let output = publish::reconstruct(group, &files)?;
    let expected = render("122-alpine", "2.4.0");
    assert_eq!(output[FILE], expected);
    let rev = "b".repeat(40);
    publish::validate(group, &files, &output, &rev, &rev)?;
    for partial in [
        render("20-alpine", "2.4.0"),
        render("122-alpine", "2.3.1"),
        expected.replace("122-alpine AS runtime", "20-alpine AS runtime"),
        expected.replace("20-alpine@", "122-alpine@"),
        expected.replace(&digest, &"b".repeat(64)),
    ] {
        let proposal = BTreeMap::from([(FILE.to_owned(), partial)]);
        assert!(publish::validate(group, &files, &proposal, &rev, &rev).is_err());
    }
    let shared = source.replace("20-alpine@", "${NODE_TAG}@");
    assert!(providers::extract(FILE, &shared).is_err());
    let ambiguous = BTreeMap::from([(FILE.to_owned(), shared)]);
    assert!(publish::check_plan(group, &ambiguous, &custom).is_err());
    assert!(publish::reconstruct(group, &ambiguous).is_err());
    assert!(planner::plan(config, &providers::extract(FILE, &expected)?, &releases)?.is_empty());
    Ok(())
}

#[test]
fn repeated_argument_uses_share_one_span() -> Result<(), String> {
    let stages = "FROM node:$NODE_TAG\n".repeat(2048);
    let source = format!("ARG NODE_TAG=20\n{stages}");
    let deps = providers::extract(FILE, &source)?;
    assert_eq!(deps.len(), 1);
    let update = Update {
        dep: deps[0].clone(),
        next: "122".into(),
    };
    assert_eq!(
        providers::edit(&source, &update)?,
        format!("ARG NODE_TAG=122\n{stages}")
    );
    Ok(())
}

#[test]
fn quoted_variant_and_leading_marker_keep_the_original_offsets() -> Result<(), String> {
    let releases = BTreeMap::from([
        ("docker:rust".into(), vec!["1.61.0-bullseye".into()]),
        ("docker:node".into(), vec!["6.12.4".into()]),
        ("docker:docker/dockerfile".into(), vec!["1.4".into()]),
    ]);
    for source in [
        "\u{feff}FROM node:6.12.3 as frontend\n\n",
        "ARG\tVARIANT=\"1.60.0-bullseye\" \nFROM\trust:${VARIANT}\n",
        "\u{feff}ARG VARIANT=\"1.60.0-bullseye\"\r\nFROM rust:$VARIANT\r\n",
        "\u{feff}# syntax=docker/dockerfile:1.3\nFROM node:6.12.3\n",
    ] {
        let deps = providers::extract(FILE, source)?;
        assert!(!deps.is_empty());
        let mut edited = source.to_owned();
        for group in planner::plan(CONFIG, &deps, &releases)? {
            for update in group.updates {
                edited = providers::edit(&edited, &update)?;
            }
        }
        let expected = source
            .replace("6.12.3", "6.12.4")
            .replace("1.60.0-bullseye", "1.61.0-bullseye")
            .replace("dockerfile:1.3", "dockerfile:1.4");
        assert_eq!(edited, expected);
        let after = providers::extract(FILE, &edited)?;
        assert_eq!(after.len(), deps.len());
        assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn quoted_arguments_keep_the_same_exclusive_use_guards() -> Result<(), String> {
    for default in ["\"1.2", "1.2\"", "\"1.2\"-slim", "\"$VER\"", "\"1.2 x\""] {
        let body = format!("ARG VARIANT={default}\nFROM rust:$VARIANT\n");
        assert!(providers::extract(FILE, &body)?.is_empty());
    }
    for extra in ["RUN echo $VARIANT", "FROM other:$VARIANT", "ARG VARIANT"] {
        let body = format!("ARG VARIANT=\"1.2\"\nFROM rust:$VARIANT\n{extra}\n");
        assert!(providers::extract(FILE, &body).is_err());
    }
    Ok(())
}

#[test]
fn quoted_defaults_survive_platform_continuations_and_role_matching() -> Result<(), String> {
    let config = "{versioning:'docker',groupName:'docker {{depType}}'}";
    let releases = BTreeMap::from([("docker:node".into(), vec!["22".into()])]);
    for instruction in [
        "FROM node:$TAG",
        "FROM \\\r\n  node:$TAG",
        "FROM --platform=$BUILDPLATFORM \\\r\n  node:${TAG} AS build",
    ] {
        let body = format!("ARG TAG='20'\r\n{instruction}\r\n");
        let deps = providers::extract(FILE, &body)?;
        assert_eq!(deps.len(), 1);
        let files = BTreeMap::from([(FILE.into(), body.clone())]);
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
        assert_eq!(patched[FILE], body.replace("'20'", "'22'"));
        let after = providers::extract(FILE, &patched[FILE])?;
        assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
        for extra in ["RUN echo $TAG", "FROM other:$TAG", "ARG TAG=21"] {
            assert!(providers::extract(FILE, &format!("{body}{extra}\n")).is_err());
        }
    }
    Ok(())
}

#[test]
fn whole_image_arguments_keep_the_repository_and_role() -> Result<(), String> {
    let image = "registry.example:5000/team/base";
    let config = "{versioning:'docker',groupName:'docker {{depType}}'}";
    let releases = BTreeMap::from([(format!("docker:{image}"), vec!["1.3-slim".into()])]);
    for quote in ["", "'", "\""] {
        let text = format!(
            "\u{feff}ARG BASE_IMAGE={quote}{image}:1.2-slim{quote}\r\nFROM --platform=$BUILDPLATFORM ${{BASE_IMAGE}} AS build\r\nFROM scratch\r\nCOPY --from=build /a /b\r\n"
        );
        let deps = providers::extract(FILE, &text)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, image);
        assert_eq!(deps[0].current, "1.2-slim");
        let files = BTreeMap::from([(FILE.into(), text.clone())]);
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
        assert_eq!(groups[0].name, "docker final");
        let patch = publish::reconstruct(&groups[0], &files)?;
        assert_eq!(patch[FILE], text.replace(":1.2-slim", ":1.3-slim"));
        let after = providers::extract(FILE, &patch[FILE])?;
        assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
        let update = &groups[0].updates[0];
        assert!(providers::edit(&text.replace(":5000/", ":5001/"), update).is_err());
        for line in [
            "ARG BASE_IMAGE",
            "RUN echo $BASE_IMAGE",
            "FROM other:$BASE_IMAGE",
            "FROM ${BASE_IMAGE}-other",
        ] {
            let bad = format!("{text}{line}\n");
            assert!(providers::extract(FILE, &bad).is_err());
            assert!(providers::edit(&bad, update).is_err());
        }
    }
    Ok(())
}

#[test]
fn image_and_version_aliases_require_exact_variable_spelling() -> Result<(), String> {
    let releases = BTreeMap::from([("docker:nginx".into(), vec!["1.20".into()])]);
    for (key, value, prefix) in [
        ("base", "nginx:1.19", ""),
        ("BASE", "nginx:1.19", ""),
        ("base_image", "nginx:1.19", ""),
        ("IMAGE_VERSION", "nginx:1.19", ""),
        ("nginx_version", "nginx:1.19", ""),
        ("nginx_version", "1.19", "nginx:"),
    ] {
        let body = format!("ARG {key}=\"{value}\"\nFROM {prefix}${{{key}}} AS stage1\n");
        let deps = providers::extract(FILE, &body)?;
        assert_eq!(deps.len(), 1, "{body}");
        let files = BTreeMap::from([(FILE.into(), body.clone())]);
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
        assert_eq!(groups[0].name, "docker final");
        let update = &groups[0].updates[0];
        let edited = providers::edit(&body, update)?;
        assert_eq!(edited, body.replace("1.19", "1.20"));
        let alternate = if key.starts_with(|c: char| c.is_ascii_uppercase()) {
            key.to_lowercase()
        } else {
            key.to_uppercase()
        };
        let wrong = body.replace(&format!("${{{key}}}"), &format!("${{{alternate}}}"));
        assert!(providers::extract(FILE, &wrong)?.is_empty());
        assert!(providers::edit(&wrong, update).is_err());
        let stale = body.replace("1.19", "1.18");
        assert!(providers::edit(&stale, update).is_err());
    }
    Ok(())
}

#[test]
fn continued_argument_binds_one_assignment_with_original_offsets() -> Result<(), String> {
    let releases = BTreeMap::from([("docker:alpine".into(), vec!["3.15.5".into()])]);
    for comments in [0, 1, 7] {
        let padding = "  # preserve alpine:3.15.4\r\n".repeat(comments);
        let text = format!(
            " ARG \\\r\n{padding}  BASE_IMAGE='alpine:3.15.4'\r\nFROM \\\r\n{padding}${{BASE_IMAGE}} as build\r\n"
        );
        let deps = providers::extract(FILE, &text)?;
        assert_eq!(deps.len(), 1);
        let config = "{versioning:'docker',groupName:'docker {{depType}}'}";
        let files = BTreeMap::from([(FILE.into(), text.clone())]);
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
        assert_eq!(groups[0].name, "docker final");
        let update = &groups[0].updates[0];
        let edited = providers::edit(&text, update)?;
        assert_eq!(edited, text.replace("='alpine:3.15.4'", "='alpine:3.15.5'"));
        assert!(providers::edit(&edited, update).is_err());
        for extra in [
            "ARG BASE_IMAGE",
            "RUN echo $BASE_IMAGE",
            "RUN echo \\\r\n  continued",
        ] {
            assert!(providers::extract(FILE, &format!("{text}{extra}\n")).is_err());
        }
    }
    for padding in ["# comment\n".repeat(8), "RUN echo x\n".into(), "\n".into()] {
        let from = format!("ARG BASE_IMAGE=alpine:3.15.4\nFROM \\\n{padding}$BASE_IMAGE\n");
        assert!(providers::extract(FILE, &from)?.is_empty());
        let input = format!("ARG \\\n{padding}BASE_IMAGE=alpine:3.15.4\nFROM $BASE_IMAGE\n");
        assert!(providers::extract(FILE, &input)?.is_empty());
    }
    Ok(())
}

#[test]
fn self_default_is_limited_to_one_complete_literal_image() -> Result<(), String> {
    for value in ["nginx:1.19", "\"nginx:1.19\""] {
        let text = format!("ARG BASE=${{BASE:-{value}}}\r\nFROM $BASE AS web\r\n");
        let deps = providers::extract(FILE, &text)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, "nginx");
        let update = Update {
            dep: deps[0].clone(),
            next: "1.20".into(),
        };
        let edited = providers::edit(&text, &update)?;
        assert_eq!(edited, text.replace("1.19", "1.20"));
        assert!(providers::edit(&edited, &update).is_err());
        for extra in ["ARG BASE", "RUN echo $BASE", "FROM other:$BASE"] {
            assert!(providers::extract(FILE, &format!("{text}{extra}\n")).is_err());
        }
    }
    for value in [
        "${base:-nginx:1.19}",
        "${OTHER:-nginx:1.19}",
        "${BASE:-nginx:$TAG}",
        "${BASE:-nginx:1.19@sha256:abc}",
        "${BASE:-'nginx:1.19'}",
        "${BASE:-nginx:1.19}-slim",
    ] {
        let text = format!("ARG BASE={value}\nFROM $BASE\n");
        assert!(providers::extract(FILE, &text)?.is_empty(), "{text}");
    }
    assert!(providers::extract(FILE, "ARG TAG=${TAG:-20}\nFROM node:$TAG\n")?.is_empty());
    Ok(())
}

#[test]
fn escape_directives_apply_only_to_complete_arguments_and_stages() -> Result<(), String> {
    for marker in ["\\", "`"] {
        let body = format!(
            "# EsCaPe = {marker}\r\nARG {marker}\r\n # keep\r\n TAG=20\r\nFROM --platform=$BUILDPLATFORM {marker}\r\n node:$TAG as build\r\n"
        );
        let deps = providers::extract(FILE, &body)?;
        assert_eq!(deps.len(), 1);
        let update = Update {
            dep: deps[0].clone(),
            next: "22".into(),
        };
        let patch = providers::edit(&body, &update)?;
        assert_eq!(patch, body.replace("TAG=20", "TAG=22"));
        assert!(providers::edit(&patch, &update).is_err());
        let frontend = format!("# syntax=docker/dockerfile:1\n{body}");
        assert_eq!(providers::extract(FILE, &frontend)?.len(), 2);
        for header in ["# ordinary comment\n", "# escape=\\\n"] {
            assert!(providers::extract(FILE, &format!("{header}{body}"))?.is_empty());
        }
    }
    for source in [
        "# escape=\\\nFROM `\n node:20\n",
        "# escape=`\nFROM \\\n node:20\n",
        "# escape=/\nFROM \\\n node:20\n",
        "# escape=`\nRUN echo `\nFROM `\n node:20\n",
        "# escape=`\nFROM `\n node:20 extra\n",
    ] {
        assert!(providers::extract(FILE, source)?.is_empty(), "{source}");
    }
    Ok(())
}
