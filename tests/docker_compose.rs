//! Compose v1 and modern service images share the same byte-level editor.
use renovo::{planner, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = "docker-compose.yml";

#[test]
fn root_and_nested_services_preserve_quotes_and_other_fields() -> Result<(), String> {
    for (prefix, indent) in [("", ""), ("services:\r\n", "  ")] {
        let lines = [
            "worker:",
            "  image: \"node:10.0.0\" # 10.0.0",
            "  environment:",
            "    image: node:10.0.0",
            "db:",
            "  image: 'postgres:9.4.0'",
            "  command: |",
            "    image: postgres:9.4.0",
            "local:",
            "  image: node:10.0.0",
            "  build:",
            "    context: .",
        ];
        let mut source = String::from(prefix);
        for line in lines {
            source.push_str(indent);
            source.push_str(line);
            source.push_str("\r\n");
        }
        let deps = providers::extract(FILE, &source)?;
        assert_eq!(deps.len(), 2);
        let releases = BTreeMap::from([
            ("docker:node".into(), vec!["10.1.0".into()]),
            ("docker:postgres".into(), vec!["9.4.1".into()]),
        ]);
        let config = "{versioning:'docker',groupName:'services'}";
        let groups = planner::plan(config, &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        let expected = source
            .replace("\"node:10.0.0\"", "\"node:10.1.0\"")
            .replace("'postgres:9.4.0'", "'postgres:9.4.1'");
        let files = BTreeMap::from([(FILE.into(), source)]);
        let output = publish::reconstruct(&groups[0], &files)?;
        assert_eq!(output[FILE], expected);
        let after = providers::extract(FILE, &expected)?;
        assert!(planner::plan(config, &after, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn untrusted_or_local_image_bindings_are_never_edit_targets() -> Result<(), String> {
    let source = "services:\n  web:\n    image: app:1.0\n";
    let deps = providers::extract(FILE, source)?;
    let releases = BTreeMap::from([("docker:app".into(), vec!["1.1".into()])]);
    let groups = planner::plan("{versioning:'docker'}", &deps, &releases)?;
    for input in [
        "services:\n  web:\n    image: app:1.0\n    build: .",
        "services:\n  web:\n    'build': ./web\n    image: app:1.0",
        "services:\n  web:\n    image: app:1.0\n    \"bu\\u0069ld\": ./web",
        "services:\n  web:\n    ? build\n    : ./web\n    image: app:1.0",
        "services:\n  web:\n    image: app:1.0\nservices:\n  db:\n    build: .",
        "services:\n  web:\n    image: app:1.0\n---\nservices:\n  db:\n    build: .",
        "web:\n  image: app:1.0\n  build:\n    context: .",
        "web:\n  <<: *defaults\n  image: app:1.0",
        "web:\n  image: app:1.0\n  image: app:other",
        "web:\n  image: app:1.0\n'web':\n  build: .",
        "web:\n  image:app:1.0",
        "web:\n  image: app:1.0@sha256:bad",
        "web:\n  image: app:1.0#suffix",
        "web:\n  image: app:${TAG:-1.0}",
        "volumes:\n  image: app:1.0",
        "x-builder:\n  image: app:1.0\nservices:\n  api:\n    build: .",
        "services:\n  api:\n    environment:\n      image: app:1.0",
    ] {
        assert!(providers::extract(FILE, input)?.is_empty(), "{input}");
        assert!(providers::edit(input, &groups[0].updates[0]).is_err());
    }
    Ok(())
}

#[test]
fn compose_override_names_respect_workflow_ownership() -> Result<(), String> {
    let source = "services:\n  app:\n    image: org/app:1.0\n";
    let releases = BTreeMap::from([("docker:org/app".into(), vec!["1.1".into()])]);
    for path in [
        "deploy/docker-compose.override.yml",
        "compose.prod.yaml",
        "docker-compose-ci.yml",
        "compose_dev.x86_64.yaml",
    ] {
        let deps = providers::extract(path, source)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].manager, "docker-compose");
        let groups = planner::plan("{versioning:'docker'}", &deps, &releases)?;
        let edited = providers::edit(source, &groups[0].updates[0])?;
        assert_eq!(edited, source.replace("1.0", "1.1"));
    }
    for path in ["composer.yaml", "compose..yml", "compose.test.yaml.txt"] {
        assert!(providers::extract(path, source)?.is_empty());
    }
    let workflow = "jobs:\n  check:\n    steps:\n      - uses: actions/checkout@v4\n";
    let deps = providers::extract(".github/workflows/compose.prod.yml", workflow)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].manager, "github-actions");
    Ok(())
}

#[test]
fn repeated_service_images_share_one_patch_but_skip_other_text() -> Result<(), String> {
    let source = concat!(
        "services:\n",
        "  api:\n    image: org/app:1.2\n",
        "    environment:\n      image: org/app:1.2\n",
        "  dev:\n    image: org/app:1.2\n    build: .\n",
        "  worker:\n    image: \"org/app:1.2\" # org/app:1.2\n",
    );
    let deps = providers::extract(FILE, source)?;
    assert_eq!(deps.len(), 2);
    let releases = BTreeMap::from([("docker:org/app".into(), vec!["v1.10".into()])]);
    let config = "{versioning:'docker'}";
    let groups = planner::plan(config, &deps, &releases)?;
    let group = &groups[0];
    assert_eq!(group.updates.len(), 1);
    let files = BTreeMap::from([(FILE.into(), source.into())]);
    let patched = publish::reconstruct(group, &files)?;
    let expected = source
        .replacen("org/app:1.2", "org/app:v1.10", 1)
        .replace("\"org/app:1.2\"", "\"org/app:v1.10\"");
    assert_eq!(patched[FILE], expected);
    let after = providers::extract(FILE, &expected)?;
    assert!(planner::plan(config, &after, &releases)?.is_empty());
    assert!(providers::edit(&expected, &group.updates[0]).is_err());
    Ok(())
}

const SHARED: &str = concat!(
    "---\n",
    "x-shared_setting: &shared_settings\n",
    "  image: debian:11\n",
    "  # Other shared properties here\n",
    "\n",
    "services:\n",
    "  service-a:\n",
    "    <<: *shared_settings\n",
    "    environment:\n",
    "      - SERVICE=a\n",
    "  service-b:\n",
    "    <<: *shared_settings\n",
    "    environment:\n",
    "      - SERVICE=b\n",
);

#[test]
fn a_single_compose_fragment_is_rewritten_once_for_both_services() -> Result<(), String> {
    let releases = BTreeMap::from([("docker:debian".into(), vec!["12".into()])]);
    let config = "{versioning:'docker'}";
    for source in [SHARED.to_owned(), SHARED.replace('\n', "\r\n")] {
        let deps = providers::extract(FILE, &source)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, "debian");
        let groups = planner::plan(config, &deps, &releases)?;
        let update = &groups[0].updates[0];
        let patched = providers::edit(&source, update)?;
        assert_eq!(patched, source.replace("debian:11", "debian:12"));
        let after = providers::extract(FILE, &patched)?;
        assert!(planner::plan(config, &after, &releases)?.is_empty());
        for invalid in [
            source.replacen("*shared_settings", "*unknown", 1),
            source.replace("service-b:", "service-a:"),
            source.replace("debian:11", "debian:11@sha256:abcd"),
            source.replace("debian:11", "debian:${VERSION}"),
            source.replace("service-a:", "service-a: &other"),
            source.replace("SERVICE=a", "SERVICE=*shared_settings"),
            format!("{source}    image: debian:12\n"),
            format!("{source}    build: .\n"),
            format!("{source}volumes:\n  other: *shared_settings\n"),
        ] {
            assert!(providers::extract(FILE, &invalid)?.is_empty());
            assert!(providers::edit(&invalid, update).is_err());
        }
    }
    Ok(())
}

#[test]
fn mixed_service_fragments_edit_only_physical_declarations() -> Result<(), String> {
    let source = format!("{SHARED}  db:\n    image: 'postgres:9.4.0'\n");
    let deps = providers::extract(FILE, &source)?;
    assert_eq!(deps.len(), 2);
    let releases = BTreeMap::from([
        ("docker:debian".into(), vec!["12".into()]),
        ("docker:postgres".into(), vec!["9.5.0".into()]),
    ]);
    let config = "{versioning:'docker',groupName:'images',separateMajorMinor:false}";
    let groups = planner::plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    let files = BTreeMap::from([(FILE.into(), source.clone())]);
    let patched = publish::reconstruct(&groups[0], &files)?;
    let expected = source
        .replace("debian:11", "debian:12")
        .replace("postgres:9.4.0", "postgres:9.5.0");
    assert_eq!(patched[FILE], expected);

    let repeated = source.replace("postgres:9.4.0", "debian:11");
    let deps = providers::extract(FILE, &repeated)?;
    assert_eq!(deps.len(), 2);
    let groups = planner::plan(config, &deps, &releases)?;
    assert_eq!(groups[0].updates.len(), 1);
    let edited = providers::edit(&repeated, &groups[0].updates[0])?;
    assert_eq!(edited, repeated.replace("debian:11", "debian:12"));
    for invalid in [
        format!("{source}    build: ./db\n"),
        source.replace("<<: *shared_settings", "image: node:10.0.0"),
        source.replace("image: 'postgres:9.4.0'", "<<: *other"),
    ] {
        assert!(providers::extract(FILE, &invalid)?.is_empty());
        assert!(providers::edit(&invalid, &groups[0].updates[0]).is_err());
    }
    Ok(())
}

#[test]
fn whole_image_fallback_preserves_expression_and_only_edits_default_tag() -> Result<(), String> {
    let source = concat!(
        "version: \"3.7\"\r\n",
        "services:\r\n",
        "  redis:\r\n",
        "    image: ${REDIS_IMAGE:-redis:5.0.0} # redis:5.0.0\r\n",
        "  cache:\r\n",
        "    image: \"${_CACHE2:-redis:5.0.0}\"\r\n",
        "  debug:\r\n",
        "    image: ${DEBUG:-redis:5.0.0}\r\n",
        "    build: ./debug\r\n",
    );
    let deps = providers::extract(FILE, source)?;
    assert_eq!(deps.len(), 2);
    let releases = BTreeMap::from([("docker:redis".into(), vec!["5.0.1".into()])]);
    let config = "{versioning:'docker'}";
    let groups = planner::plan(config, &deps, &releases)?;
    assert_eq!(groups[0].updates.len(), 1);
    let update = &groups[0].updates[0];
    let edited = providers::edit(source, update)?;
    assert_eq!(edited, source.replacen("5.0.0}", "5.0.1}", 2));
    let after = providers::extract(FILE, &edited)?;
    assert_eq!(after.len(), 2);
    assert!(planner::plan(config, &after, &releases)?.is_empty());
    for value in [
        "${REDIS_IMAGE:-redis:5.0.0@sha256:abcd}",
        "${REDIS_IMAGE:-redis:5.0.0",
        "${REDIS_IMAGE:-redis:${TAG:-5.0.0}}",
        "${REDIS_IMAGE:-redis}:5.0.0",
        "${REDIS_IMAGE-redis:5.0.0}",
        "${1REDIS:-redis:5.0.0}",
        "${REDIS-IMAGE:-redis:5.0.0}",
        "$${REDIS_IMAGE:-redis:5.0.0}",
        "'${REDIS_IMAGE:-redis:5.0.0}'",
        "redis:${TAG:-5.0.0}",
    ] {
        let body = format!("services:\n  db:\n    image: {value}\n");
        assert!(providers::extract(FILE, &body)?.is_empty());
        assert!(providers::edit(&body, update).is_err());
    }
    Ok(())
}

#[test]
fn default_image_in_a_shared_fragment_has_one_editable_span() -> Result<(), String> {
    let body = SHARED.replace("debian:11", "${BASE:-debian:11}");
    let deps = providers::extract(FILE, &body)?;
    assert_eq!(deps.len(), 1);
    let releases = BTreeMap::from([("docker:debian".into(), vec!["12".into()])]);
    let groups = planner::plan("{versioning:'docker'}", &deps, &releases)?;
    let edited = providers::edit(&body, &groups[0].updates[0])?;
    assert_eq!(edited, body.replace("debian:11", "debian:12"));
    Ok(())
}

#[test]
fn settings_merges_preserve_individual_service_images() -> Result<(), String> {
    let body = concat!(
        "x-common: &defaults\n",
        "  command: echo hello\n",
        "services:\n",
        "  web:\n    <<: *defaults\n    image: node:10.0.0\n",
        "  cache:\n    image: 'redis:5.0.0'\n    <<: *defaults\n",
    );
    let releases = BTreeMap::from([
        ("docker:node".into(), vec!["10.1.0".into()]),
        ("docker:redis".into(), vec!["5.0.1".into()]),
    ]);
    let config = "{versioning:'docker',groupName:'services',separateMajorMinor:false}";
    for setting in ["command: echo hello", "restart: unless-stopped"] {
        let source = body.replace("command: echo hello", setting);
        let deps = providers::extract(FILE, &source)?;
        assert_eq!(deps.len(), 2);
        let groups = planner::plan(config, &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        let files = BTreeMap::from([(FILE.into(), source.clone())]);
        let edited = publish::reconstruct(&groups[0], &files)?;
        let expected = source.replace("10.0.0", "10.1.0").replace("5.0.0", "5.0.1");
        assert_eq!(edited[FILE], expected);
        let after = providers::extract(FILE, &expected)?;
        assert!(planner::plan(config, &after, &releases)?.is_empty());
    }
    for invalid in [
        body.replace("command: echo hello", "build: ."),
        body.replace("command: echo hello", "restart: always\n  build: ."),
        body.replace("command: echo hello", "image: node:10.0.0"),
        body.replace("command: echo hello", "command: *other"),
        body.replacen("<<: *defaults", "<<: *other", 1),
        body.replacen("<<: *defaults", "<<: *defaults\n    <<: *defaults", 1),
        format!("{body}    build: ./cache\n"),
    ] {
        assert!(providers::extract(FILE, &invalid)?.is_empty());
    }
    Ok(())
}
