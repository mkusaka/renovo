//! These are supervisor projections, not vendor transport fixtures.
use renovo::{reconcile::Action, scm::decisions};
use serde_json::{Value, json};

fn projected(platform: &str) -> Value {
    let mut input: Value =
        serde_json::from_str(include_str!("../fixtures/github-replay.json")).unwrap();
    input.as_object_mut().unwrap().remove("github_base");
    input["platform"] = json!(platform);
    input["observed_base"] = json!({"repository_id":7,"branch":"main","sha":"b".repeat(40)});
    let row = &mut input["pages"][0][0];
    for key in ["base", "head"] {
        row[key]["repo"] = json!({"id":7});
    }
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
