//! Literal registry references are scoped to the leading build options.
use renovo::{planner, providers, publish};
use std::collections::BTreeMap;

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
