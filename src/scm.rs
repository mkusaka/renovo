//! Join vendor list responses to the publisher's durable PR ledger.
//! Neither a PR title nor a branch prefix is proof of ownership.
use crate::{
    Group,
    reconcile::{Decision, PullRequest, reconcile},
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Platform {
    Github,
    Gitlab,
    Gitea,
    Forgejo,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    number: u64,
    group: Group,
    branch: String,
    head: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    platform: Platform,
    repository_id: u64,
    bot_id: u64,
    base: String,
    desired: Vec<Group>,
    records: Vec<Record>,
    pages: Vec<Vec<Value>>,
    complete: bool,
}
type Result<T> = std::result::Result<T, &'static str>;
const BAD: &str = "invalid SCM snapshot";
fn id(obj: &Value, path: &str) -> Result<u64> {
    obj.pointer(path)
        .and_then(Value::as_u64)
        .filter(|i| *i > 0)
        .ok_or(BAD)
}
fn label<'a>(obj: &'a Value, path: &str) -> Result<&'a str> {
    obj.pointer(path)
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
        .ok_or(BAD)
}
fn commit(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value.bytes().all(|b| b.is_ascii_hexdigit())
        && value.bytes().any(|b| b != b'0')
}

/// Pages must be fetched by the trusted supervisor for a single target branch.
/// Missing records and incomplete pagination hold every decision in the batch.
pub fn decisions(bytes: &[u8]) -> Result<Vec<Decision>> {
    let Input {
        platform,
        repository_id,
        bot_id,
        base,
        desired,
        records,
        pages,
        mut complete,
    } = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    if repository_id == 0 || bot_id == 0 || base.trim().is_empty() || pages.is_empty() {
        return Err(BAD);
    }
    let mut ledger = BTreeMap::new();
    let mut branches = BTreeSet::new();
    for record in records {
        if record.number == 0
            || !commit(&record.head)
            || !record.branch.starts_with("renovo/")
            || !branches.insert(record.branch.clone())
            || ledger.insert(record.number, record).is_some()
        {
            return Err(BAD);
        }
    }
    let mut seen = BTreeSet::new();
    let mut open = Vec::new();
    for row in pages.into_iter().flatten() {
        let gitlab = matches!(platform, Platform::Gitlab);
        let (number, repo, target, state) = if gitlab {
            ("/iid", "/target_project_id", "/target_branch", "opened")
        } else {
            ("/number", "/base/repo/id", "/base/ref", "open")
        };
        let number = id(&row, number)?;
        if !seen.insert(number)
            || id(&row, repo)? != repository_id
            || label(&row, target)? != base
            || label(&row, "/state")? != state
        {
            return Err(BAD);
        }
        let (branch, head, author, source) = if gitlab {
            ("/source_branch", "/sha", "/author/id", "/source_project_id")
        } else {
            ("/head/ref", "/head/sha", "/user/id", "/head/repo/id")
        };
        let branch = label(&row, branch)?;
        let Some(record) = ledger.remove(&number) else {
            // An untracked reserved branch can be an interrupted publication.
            if branch.starts_with("renovo/") {
                complete = false
            }
            continue;
        };
        let head = label(&row, head)?;
        if !commit(head) {
            return Err(BAD);
        }
        let bot_owned = id(&row, author)? == bot_id
            && id(&row, source)? == repository_id
            && record.branch == branch;
        open.push(PullRequest {
            number,
            group: record.group,
            head: head.into(),
            bot_owned,
            manually_edited: head != record.head,
        })
    }
    reconcile(&desired, &open, complete && ledger.is_empty()).map_err(|_| BAD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconcile::Action;
    use serde_json::json;

    #[test]
    fn ownership_requires_project_author_branch_and_exact_head() {
        for platform in ["github", "gitlab", "gitea", "forgejo"] {
            let head = "a".repeat(40);
            let group = json!({"name":"weekly","updates":[{"dep":{"manager":"npm","datasource":"npm","file":"package.json","name":"widget","current":"1.0.0"},"next":"1.1.0"}]});
            let row = if platform == "gitlab" {
                json!({"iid":2,"state":"opened","target_project_id":7,"target_branch":"main","source_project_id":7,"source_branch":"renovo/test","sha":head,"author":{"id":4}})
            } else {
                json!({"number":2,"state":"open","base":{"repo":{"id":7},"ref":"main"},"head":{"repo":{"id":7},"ref":"renovo/test","sha":head},"user":{"id":4}})
            };
            let mut input = json!({"platform":platform,"repository_id":7,"base":"main","bot_id":4,"desired":[group],
                "records":[{"number":2,"branch":"renovo/test","head":head,"group":group}],"pages":[[row]],"complete":true});
            let run = |v: &Value| {
                decisions(v.to_string().as_bytes())
                    .unwrap()
                    .remove(0)
                    .action
            };
            assert_eq!(run(&input), Action::Unchanged);
            input["bot_id"] = json!(8);
            assert_eq!(run(&input), Action::HoldForeign);
            input["bot_id"] = json!(4);
            input["records"][0]["head"] = json!("b".repeat(40));
            assert_eq!(run(&input), Action::HoldManual);
            input["complete"] = json!(false);
            assert_eq!(run(&input), Action::HoldIncomplete);
            input["complete"] = json!(true);
            input["pages"] = json!([[], [row.clone(), row]]);
            assert!(decisions(input.to_string().as_bytes()).is_err());
            input["pages"] = json!([[]]);
            assert_eq!(run(&input), Action::HoldIncomplete);
        }
    }
}
