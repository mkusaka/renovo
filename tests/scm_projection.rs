//! These are supervisor projections, not vendor transport fixtures.
use renovo::{reconcile::Action, scm::decisions};
use serde_json::{Value, json};

const PLATFORMS: [&str; 10] = [
    "github",
    "gitlab",
    "gitea",
    "forgejo",
    "bitbucket",
    "azure",
    "bitbucket-server",
    "codecommit",
    "gerrit",
    "scm-manager",
];

fn tip(input: &mut Value) -> &mut Value {
    let field = match input["platform"].as_str().unwrap() {
        "github" => "/github_base/branch/commit/sha",
        "gitlab" => "/gitlab_base/branch/commit/id",
        "scm-manager" => "/source_refs/1/objectId",
        _ => "/observed_base/sha",
    };
    input.pointer_mut(field).unwrap()
}

fn projected(platform: &str) -> Value {
    let bytes = match platform {
        "github" => include_str!("../fixtures/github-replay.json"),
        "gitlab" => include_str!("../fixtures/gitlab-replay.json"),
        "bitbucket-server" => include_str!("../fixtures/bitbucket-server-replay.json"),
        "codecommit" => include_str!("../fixtures/codecommit-replay.json"),
        "gerrit" => include_str!("../fixtures/gerrit-replay.json"),
        "scm-manager" => include_str!("../fixtures/scm-manager-replay.json"),
        "gitea" => include_str!("../fixtures/gitea-replay.json"),
        "forgejo" => include_str!("../fixtures/forgejo-replay.json"),
        "bitbucket" => include_str!("../fixtures/bitbucket-replay.json"),
        "azure" => include_str!("../fixtures/azure-replay.json"),
        _ => panic!("unknown fixture"),
    };
    let input: Value = serde_json::from_str(bytes).unwrap();
    assert_eq!(input["platform"], platform);
    input
}
fn action(input: &Value) -> Result<Action, &'static str> {
    Ok(decisions(input.to_string().as_bytes())?.remove(0).action)
}

#[test]
fn target_and_projected_row_each_bind_the_approved_revision() {
    for platform in ["gitea", "forgejo"] {
        let valid = projected(platform);
        assert_eq!(action(&valid), Ok(Action::Unchanged));
        for path in ["/base_sha", "/observed_base/sha", "/pages/0/0/base/sha"] {
            let mut input = valid.clone();
            *input.pointer_mut(path).unwrap() = json!("f".repeat(40));
            assert_eq!(
                action(&input),
                Ok(Action::HoldIncomplete),
                "{platform} {path}"
            );
        }
        let mut empty = valid.clone();
        empty["records"] = json!([]);
        empty["pages"] = json!([[]]);
        assert_eq!(action(&empty), Ok(Action::Create));
        empty["observed_base"]["sha"] = json!("c".repeat(40));
        assert_eq!(action(&empty), Ok(Action::HoldIncomplete));
        let mut fork = valid;
        fork["pages"][0][0]["head"]["repo"]["id"] = json!(8);
        assert_eq!(action(&fork), Ok(Action::HoldForeign));
    }
}

#[test]
fn projection_must_be_complete_and_for_the_right_repository() {
    for platform in ["gitea", "forgejo"] {
        for (path, value) in [
            ("/observed_base", Value::Null),
            ("/base_sha", Value::Null),
            ("/observed_base/branch", json!("release")),
            ("/observed_base/repository_id", json!(8)),
            ("/observed_base/sha", json!("A".repeat(40))),
            ("/pages/0/0/head/sha", json!("f".repeat(64))),
            ("/pages/0/0/base/sha", json!("0".repeat(40))),
            ("/pages/0/0/base/sha", Value::Null),
            ("/platform", json!("github")),
        ] {
            let mut input = projected(platform);
            *input.pointer_mut(path).unwrap() = value;
            assert!(action(&input).is_err(), "{platform} {path}");
        }
        for key in ["base_sha", "observed_base"] {
            let mut partial = projected(platform);
            partial.as_object_mut().unwrap().remove(key);
            assert!(action(&partial).is_err());
        }
        let mut unpinned = projected(platform);
        for key in ["base_sha", "observed_base"] {
            unpinned.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(action(&unpinned), Ok(Action::Unchanged));
    }
}

#[test]
fn independent_cloud_tip_is_required_when_provided_even_on_empty_pages() {
    for (platform, target) in [
        ("azure", "/pages/0/0/lastMergeTargetCommit/commitId"),
        ("bitbucket", "/pages/0/0/destination/commit/hash"),
    ] {
        let original = projected(platform);
        for path in [target, "/observed_base/sha", "/base_sha"] {
            let mut changed = original.clone();
            *changed.pointer_mut(path).unwrap() = json!("f".repeat(40));
            assert_eq!(action(&changed), Ok(Action::HoldIncomplete));
        }
        let mut legacy = original.clone();
        legacy.as_object_mut().unwrap().remove("observed_base");
        assert_eq!(action(&legacy), Ok(Action::Unchanged));
        let mut input = original;
        input["pages"] = json!([[]]);
        input["records"] = json!([]);
        if platform == "azure" {
            input["source_refs"] = json!([]);
        }
        assert_eq!(action(&input), Ok(Action::Create));
        input["observed_base"]["sha"] = json!("d".repeat(40));
        assert_eq!(action(&input), Ok(Action::HoldIncomplete));
        input["observed_base"]["repository_id"] = input["bot_id"].clone();
        assert!(action(&input).is_err());
    }
}

#[test]
fn replay_cli_agrees_with_library_and_does_not_echo_input() -> Result<(), Box<dyn std::error::Error>>
{
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    for platform in PLATFORMS {
        let mut input = projected(platform);
        let row = match platform {
            "scm-manager" => &mut input["pages"][0]["_embedded"]["pullRequests"][0],
            "codecommit" => &mut input["pages"][0][0]["pullRequest"],
            _ => &mut input["pages"][0][0],
        };
        row["title"] = json!("private-synthetic-title");
        for expected in [Some("unchanged"), Some("hold_incomplete"), None] {
            let bytes = serde_json::to_vec(&input)?;
            let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
                .arg("scm")
                .env_clear()
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            child
                .stdin
                .take()
                .ok_or("missing stdin")?
                .write_all(&bytes)?;
            let output = child.wait_with_output()?;
            if let Some(action) = expected {
                assert!(output.status.success(), "{platform}");
                assert!(output.stderr.is_empty());
                let rows: Value = serde_json::from_slice(&output.stdout)?;
                assert_eq!(rows[0]["action"], action);
                assert_eq!(rows, serde_json::to_value(decisions(&bytes)?)?);
                *tip(&mut input) = if action == "unchanged" {
                    json!("e".repeat(40))
                } else {
                    Value::Null
                };
            } else {
                assert!(!output.status.success());
                assert!(output.stdout.is_empty());
                assert!(
                    !String::from_utf8_lossy(&output.stderr).contains("private-synthetic-title")
                );
                assert!(decisions(&bytes).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn empty_snapshots_require_a_real_page_complete_history_and_current_target() {
    for platform in PLATFORMS {
        let mut empty = projected(platform);
        empty["pages"] = json!([]);
        assert!(action(&empty).is_err(), "{platform}");
        empty["pages"] = if platform == "scm-manager" {
            json!([{"page":0,"pageTotal":1,"_embedded":{"pullRequests":[]}}])
        } else {
            json!([[]])
        };
        if platform == "codecommit" {
            empty["listed_ids"] = json!([]);
        }
        assert_eq!(
            action(&empty),
            Ok(Action::HoldIncomplete),
            "{platform}: missing tracked row"
        );
        empty["records"] = json!([]);
        if platform == "azure" {
            empty["source_refs"] = json!([]);
        }
        assert_eq!(
            action(&empty),
            Ok(Action::Create),
            "{platform}: verified empty"
        );
        empty["complete"] = json!(false);
        assert_eq!(
            action(&empty),
            Ok(Action::HoldIncomplete),
            "{platform}: partial"
        );
        empty["complete"] = json!(true);
        *tip(&mut empty) = json!("e".repeat(40));
        assert_eq!(
            action(&empty),
            Ok(Action::HoldIncomplete),
            "{platform}: stale target"
        );
        *tip(&mut empty) = json!("0".repeat(40));
        assert!(action(&empty).is_err(), "{platform}: malformed target");
    }
}
