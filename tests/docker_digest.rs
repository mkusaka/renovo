//! Offline, source-bound preview. No Docker daemon or live metadata is used.
use renovo::providers::{
    self,
    docker_digest::{self, Approval, Evidence},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn hash(source: &str) -> String {
    format!("{:x}", Sha256::digest(source))
}
fn manifest() -> Value {
    json!({"schemaVersion":2,"mediaType":"application/vnd.oci.image.manifest.v1+json",
    "config":{"mediaType":"application/vnd.oci.image.config.v1+json","size":256,"digest":format!("sha256:{}","c".repeat(64))},"layers":[]})
}
fn input(next: &str, document: Value) -> (Value, String) {
    input_tags("1.2-alpine", next, document)
}
fn input_tags(current: &str, next: &str, document: Value) -> (Value, String) {
    let old = format!("sha256:{}", "a".repeat(64));
    let reference = format!("org/tool:{current}@{old}");
    let body = document.to_string();
    let digest = format!("sha256:{}", hash(&body));
    let target = format!("org/tool:{next}@{digest}");
    let render = |stage: &str| {
        format!(
            "# FROM {reference}\r\nFROM {stage} AS build\r\nRUN echo '{reference}'\r\nFROM build AS tools\r\n  from  {stage}  as final\r\n"
        )
    };
    let source = render(&reference);
    let file = "app/Dockerfile";
    (
        json!({"schema":1,"source":source,"file":file,
        "approval":{"file":file,"image":"org/tool","source_sha256":hash(&source),
         "current_tag":current,"next_tag":next,"current_digest":old,
         "next_digest":digest,"occurrences":2},
        "evidence":{"image":"org/tool","tag":next,"content_digest":digest,"manifest":body}}),
        render(&target),
    )
}
fn review(input: &Value) -> Result<docker_digest::Review, &'static str> {
    docker_digest::read_review(input.to_string().as_bytes())
}

#[test]
fn approved_tag_and_digest_or_digest_only_change_all_stages() {
    let index = json!({"schemaVersion":2,"mediaType":"application/vnd.docker.distribution.manifest.list.v2+json",
        "manifests":[{"mediaType":"application/vnd.docker.distribution.manifest.v2+json","size":200,"digest":format!("sha256:{}","b".repeat(64))}]});
    for (tag, doc) in [("1.12-alpine", manifest()), ("1.2-alpine", index)] {
        let (request, expected) = input(tag, doc);
        let source = request["source"].as_str().unwrap();
        let approved: Approval = Approval::deserialize(&request["approval"]).unwrap();
        let evidence: Evidence = Evidence::deserialize(&request["evidence"]).unwrap();
        let file = approved.file;
        assert!(providers::extract(file, source).unwrap().is_empty());
        assert_eq!(
            docker_digest::apply(file, source, &approved, &evidence).unwrap(),
            expected
        );
        assert!(docker_digest::apply(file, &expected, &approved, &evidence).is_err());
        let result = review(&request).unwrap();
        assert_eq!(result.output_sha256, hash(&expected));
        assert_eq!(result.occurrences, 2);
        assert_eq!(result.tag_changed, tag != "1.2-alpine");
    }
}

#[test]
fn review_and_compose_history_rank_each_revision_numerically() {
    for (before, after, allowed) in [
        ("9", "10", true),
        ("10", "9", false),
        ("9", "010", true),
        ("010", "9", false),
        ("09", "9", false),
        ("9", "09", false),
        ("09", "09", true),
        ("9.30", "10.2", true),
        ("9.8", "9.11", true),
        ("9.11", "9.8", false),
        ("000.1", "0.2", true),
        ("9.0", "9", false),
        ("99", "100000000000000000000", true),
        ("100000000000000000000", "99", false),
        ("18446744073709551616", "18446744073709551617", true),
    ] {
        let current = format!("v1.2.3.{before}-slim");
        let next = format!("v1.2.3.{after}-slim");
        let (request, expected) = input_tags(&current, &next, manifest());
        let result = review(&request);
        assert_eq!(result.is_ok(), allowed, "{before} to {after}");
        if let Ok(report) = result {
            assert_eq!(report.output_sha256, hash(&expected));
            assert_eq!(report.tag_changed, before != after);
        }
        let compose = |tag: &str, key: &str| {
            let digest = request["approval"][key].as_str().unwrap();
            format!("services:\n  app:\n    image: org/tool:{tag}@{digest}\n")
        };
        let old = compose(&current, "current_digest");
        let new = compose(&next, "next_digest");
        assert_eq!(docker_digest::compose_history_matches(&old, &new), allowed);
    }
}

#[test]
fn digest_review_requires_named_records_including_oci_descriptors() {
    let mut doc = manifest();
    doc["config"]["annotations"] = json!({"org.example.flag":"enabled"});
    let digest = format!("sha256:{}", "d".repeat(64));
    let layer = "application/vnd.oci.image.layer.v1.tar+gzip";
    doc["layers"] =
        json!([{"digest":digest,"mediaType":layer,"size":100,"urls":["https://example.invalid/"]}]);
    let (req, _) = input("1.3-alpine", doc.clone());
    assert!(review(&req).is_ok());
    let mut bad = req.clone();
    let a = &req["approval"];
    bad["approval"] = json!([
        a["file"],
        a["source_sha256"],
        a["image"],
        a["current_tag"],
        a["next_tag"],
        a["current_digest"],
        a["next_digest"],
        a["occurrences"]
    ]);
    assert!(review(&bad).is_err());
    let mut bad = req.clone();
    let e = &req["evidence"];
    bad["evidence"] = json!([e["image"], e["tag"], e["content_digest"], e["manifest"]]);
    assert!(review(&bad).is_err());
    assert!(review(&json!([1, req["file"], req["source"], a, e])).is_err());

    // Recompute evidence for each body so only the object shape is wrong.
    let mut bad_config = doc.clone();
    let c = &doc["config"];
    bad_config["config"] = json!([c["digest"], c["mediaType"], c["size"]]);
    let mut bad_layer = doc.clone();
    bad_layer["layers"] = json!([[digest, layer, 100]]);
    let mut index = json!({"schemaVersion":2,"mediaType":"application/vnd.oci.image.index.v1+json",
        "manifests":[{"digest":digest,"mediaType":doc["mediaType"],"size":200,
            "platform":{"architecture":"amd64","os":"linux"}}]});
    assert!(review(&input("1.3-alpine", index.clone()).0).is_ok());
    index["manifests"] = json!([[digest, doc["mediaType"], 200]]);
    for malformed in [bad_config, bad_layer, index] {
        assert!(review(&input("1.3-alpine", malformed).0).is_err());
    }
}

#[test]
fn stale_conflicting_or_ambiguous_references_fail_closed() {
    let (base, _) = input("1.3-alpine", manifest());
    for (key, value) in [
        ("/file", json!("Dockerfile")),
        ("/schema", json!(2)),
        ("/source", json!("private-sentinel")),
        ("/approval/occurrences", json!(1)),
        ("/approval/occurrences", json!(3)),
        ("/approval/source_sha256", json!("0".repeat(64))),
        ("/approval/current_tag", json!("1.1-alpine")),
        (
            "/approval/current_digest",
            json!(format!("sha256:{}", "b".repeat(64))),
        ),
        (
            "/approval/next_digest",
            json!(format!("sha256:{}", "A".repeat(64))),
        ),
        ("/evidence/image", json!("other/tool")),
        ("/evidence/tag", json!("1.4-alpine")),
        (
            "/evidence/content_digest",
            json!(format!("sha256:{}", "f".repeat(64))),
        ),
        (
            "/evidence/manifest",
            json!(format!(
                "{} ",
                base["evidence"]["manifest"].as_str().unwrap()
            )),
        ),
    ] {
        let mut altered = base.clone();
        *altered.pointer_mut(key).unwrap() = value;
        assert!(review(&altered).is_err(), "{key}");
    }
    for line in [
        "FROM org/tool:1.2-alpine",
        "FROM $IMAGE",
        "FROM scratch AS build",
        "RUN <<EOF",
        "RUN echo \\",
        "FROM --platform=linux/amd64 scratch",
        "# syntax=custom/frontend",
    ] {
        let mut altered = base.clone();
        let text = format!("{line}\n{}", base["source"].as_str().unwrap());
        altered["source"] = json!(text);
        altered["approval"]["source_sha256"] = json!(hash(&text));
        assert!(review(&altered).is_err(), "{line}");
    }
    for tag in [
        "1.3",
        "1.3-Alpine",
        "1.1-alpine",
        "1.3.0-alpine",
        "v1.3-alpine",
        "1.3pre-alpine",
        "1.3rc1-alpine",
        "latest",
        "1.3-alpine\nRUN echo marker",
    ] {
        assert!(review(&input(tag, manifest()).0).is_err(), "{tag}");
    }
}

#[test]
fn digest_matching_arbitrary_bytes_is_insufficient() {
    let mut invalid = manifest();
    invalid["schemaVersion"] = json!(1);
    for doc in [
        invalid,
        json!({}),
        json!({"mediaType":"application/vnd.oci.image.index.v1+json","schemaVersion":2,"manifests":[]}),
    ] {
        assert!(review(&input("1.4-alpine", doc).0).is_err());
    }
}

#[test]
fn cli_returns_only_summary_or_opaque_failure() {
    let (mut request, expected) = input("1.3-alpine", manifest());
    for accepted in [true, false] {
        if !accepted {
            request["evidence"]["extra"] = json!("private-sentinel")
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .arg("review-docker-digest")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(request.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.success(), accepted);
        if accepted {
            assert_eq!(
                serde_json::from_slice::<Value>(&out.stdout).unwrap(),
                json!({"schema":1,"tag_changed":true,"occurrences":2,"output_sha256":hash(&expected)})
            );
            assert!(out.stderr.is_empty());
        } else {
            assert!(out.stdout.is_empty());
            assert_eq!(out.stderr, b"renovo: invalid Docker digest review\n");
        }
    }
}

fn compose(source: &str) -> Value {
    let (mut req, _) = input("1.3-alpine", manifest());
    req["source"] = json!(source);
    req["file"] = json!("docker-compose.yml");
    req["approval"]["file"] = json!("docker-compose.yml");
    req["approval"]["source_sha256"] = json!(hash(source));
    req["approval"]["occurrences"] = json!(1);
    req
}

#[test]
fn compose_history_cannot_replace_registry_evidence() {
    let old = format!("org/tool:1.2-alpine@sha256:{}", "a".repeat(64));
    let source = format!(
        "# image: {old}\r\nservices:\r\n  db:\r\n    image: '{old}'\r\n    environment:\r\n      SAMPLE: demo\r\n    ports:\r\n      - '8080:80'\r\n    volumes:\r\n      - demo:/data\r\nvolumes:\r\n  demo:\r\n"
    );
    let mut req = compose(&source);
    let next = format!(
        "org/tool:1.3-alpine@{}",
        req["evidence"]["content_digest"].as_str().unwrap()
    );
    let expected = source.replace(&format!("'{old}'"), &format!("'{next}'"));
    assert!(docker_digest::compose_history_matches(&source, &expected));
    assert!(!docker_digest::compose_history_matches(
        &source,
        &expected.replace("demo", "changed")
    ));
    assert_eq!(review(&req).unwrap().output_sha256, hash(&expected));
    req["evidence"]["tag"] = json!("1.4-alpine");
    assert!(review(&req).is_err());
    req.as_object_mut().unwrap().remove("evidence");
    assert!(review(&req).is_err());
}

#[test]
fn compose_requires_one_literal_service_image() {
    let old = format!("org/tool:1.2-alpine@sha256:{}", "a".repeat(64));
    let file = format!("services:\n  db:\n    image: {old}\n");
    let mut extra = compose(&file);
    assert!(review(&extra).is_ok());
    extra["approval"]["occurrences"] = json!(2);
    assert!(review(&extra).is_err());
    for invalid in [
        file.replace("image:", "environment:\n      image:"),
        file.replace("image:", "command: |\n      image:"),
        file.replace("image:", "image: &anchor"),
        file.replace("db:", "db: &db"),
        file.replace("db:", "db: {"),
        file.replace("image:", "image: ${IMAGE}\n    image:"),
        file.replace("image:", "image: *alias\n    image:"),
        file.replace("image:", "image:\t"),
        format!("{file}  worker:\n    image: {old}\n"),
        format!("{file}    image: {old}\n"),
        format!("{file}---\n{file}"),
        format!("{file}    environment:\n      key: one\n      key: two\n"),
        format!("{file}    build: .\n"),
    ] {
        assert!(review(&compose(&invalid)).is_err());
        assert!(!docker_digest::compose_history_matches(
            &invalid,
            &invalid.replace("1.2", "1.3")
        ));
    }
}
