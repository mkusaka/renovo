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
    Bitbucket,
    Azure,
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
    repository_id: Value,
    bot_id: Value,
    base_sha: Option<String>,
    source_refs: Option<Vec<AzureRef>>,
    base: String,
    desired: Vec<Group>,
    records: Vec<Record>,
    pages: Vec<Vec<Value>>,
    complete: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AzureRef {
    name: String,
    object_id: String,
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

fn uuid(value: &Value, braced: bool) -> Result<&str> {
    let raw = label(value, "")?;
    let text = if braced {
        raw.strip_prefix('{')
            .and_then(|v| v.strip_suffix('}'))
            .ok_or(BAD)?
    } else {
        raw
    };
    if text.len() != 36
        || !text.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit() && !c.is_ascii_uppercase()
            }
        })
        || !text.bytes().any(|c| c != b'-' && c != b'0')
    {
        return Err(BAD);
    }
    Ok(raw)
}

fn cloud_sha(value: &str) -> bool {
    value.len() == 40 && commit(value) && !value.bytes().any(|c| c.is_ascii_uppercase())
}

fn matches_id(row: &Value, path: &str, expected: &Value) -> Result<bool> {
    let actual = row.pointer(path).ok_or(BAD)?;
    if let Some(expected) = expected.as_str() {
        Ok(uuid(actual, expected.starts_with('{'))? == expected)
    } else {
        Ok(id(actual, "")? == id(expected, "")?)
    }
}

fn branch(name: &str, azure: bool) -> Result<&str> {
    if azure {
        name.strip_prefix("refs/heads/")
            .filter(|b| !b.is_empty())
            .ok_or(BAD)
    } else {
        Ok(name)
    }
}

fn azure_refs(refs: Option<Vec<AzureRef>>) -> Result<BTreeMap<String, String>> {
    let mut tips = BTreeMap::new();
    for entry in refs.ok_or(BAD)? {
        let name = branch(&entry.name, true)?;
        if !name.starts_with("renovo/")
            || !cloud_sha(&entry.object_id)
            || tips.insert(name.to_owned(), entry.object_id).is_some()
        {
            return Err(BAD);
        }
    }
    Ok(tips)
}

/// Pages must be fetched by the trusted supervisor for a single target branch.
/// Missing records and incomplete pagination hold every decision in the batch.
pub fn decisions(bytes: &[u8]) -> Result<Vec<Decision>> {
    let Input {
        platform,
        repository_id,
        bot_id,
        base_sha,
        source_refs,
        base,
        desired,
        records,
        pages,
        mut complete,
    } = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    let azure = matches!(platform, Platform::Azure);
    let bitbucket = matches!(platform, Platform::Bitbucket);
    let cloud = azure || bitbucket;
    let tips = if azure {
        azure_refs(source_refs)?
    } else if source_refs.is_some() {
        return Err(BAD);
    } else {
        BTreeMap::new()
    };
    if cloud {
        uuid(&repository_id, bitbucket)?;
        uuid(&bot_id, bitbucket)?;
        if !base_sha.as_deref().is_some_and(cloud_sha) {
            return Err(BAD);
        }
    } else {
        id(&repository_id, "")?;
        id(&bot_id, "")?;
        if base_sha.is_some() {
            return Err(BAD);
        }
    }
    if base.trim().is_empty() || pages.is_empty() {
        return Err(BAD);
    }
    let mut ledger = BTreeMap::new();
    let mut branches = BTreeSet::new();
    for record in records {
        if record.number == 0
            || !commit(&record.head)
            || (cloud && !cloud_sha(&record.head))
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
        if cloud {
            let observed = label(
                &row,
                if azure {
                    "/lastMergeTargetCommit/commitId"
                } else {
                    "/destination/commit/hash"
                },
            )?;
            if !cloud_sha(observed) {
                return Err(BAD);
            }
            complete &= base_sha.as_deref() == Some(observed);
        }
        let (number, repo, target, state) = if azure {
            (
                "/pullRequestId",
                "/repository/id",
                "/targetRefName",
                "active",
            )
        } else if bitbucket {
            (
                "/id",
                "/destination/repository/uuid",
                "/destination/branch/name",
                "OPEN",
            )
        } else if gitlab {
            ("/iid", "/target_project_id", "/target_branch", "opened")
        } else {
            ("/number", "/base/repo/id", "/base/ref", "open")
        };
        let number = id(&row, number)?;
        if !seen.insert(number)
            || !matches_id(&row, repo, &repository_id)?
            || branch(label(&row, target)?, azure)? != base
            || label(&row, if azure { "/status" } else { "/state" })? != state
        {
            return Err(BAD);
        }
        let (branch_path, head, author, source) = if azure {
            (
                "/sourceRefName",
                "/lastMergeSourceCommit/commitId",
                "/createdBy/id",
                "/repository/id",
            )
        } else if bitbucket {
            (
                "/source/branch/name",
                "/source/commit/hash",
                "/author/uuid",
                "/source/repository/uuid",
            )
        } else if gitlab {
            ("/source_branch", "/sha", "/author/id", "/source_project_id")
        } else {
            ("/head/ref", "/head/sha", "/user/id", "/head/repo/id")
        };
        let branch = branch(label(&row, branch_path)?, azure)?;
        let Some(record) = ledger.remove(&number) else {
            // An untracked reserved branch can be an interrupted publication.
            if branch.starts_with("renovo/") {
                complete = false
            }
            continue;
        };
        let head = label(&row, head)?;
        if !commit(head) || (cloud && !cloud_sha(head)) {
            return Err(BAD);
        }
        let bot_owned = matches_id(&row, author, &bot_id)?
            && matches_id(&row, source, &repository_id)?
            && record.branch == branch
            && !(azure && row.get("forkSource").is_some_and(|v| !v.is_null()));
        if azure && bot_owned {
            // Last merge evaluation can lag the current ref.
            complete &= tips.get(branch).map(String::as_str) == Some(head);
        }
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

    fn bitbucket() -> Value {
        let head = "a".repeat(40);
        let base = "b".repeat(40);
        let repository = "{f1e2d3c4-b5a6-4789-84ab-cdef98765432}";
        let bot = "{abcdef12-3456-4789-9123-456789abcdef}";
        let group = json!({"name":"weekly","updates":[{"dep":{"manager":"npm","datasource":"npm","file":"package.json","name":"widget","current":"1.0.0"},"next":"1.1.0"}]});
        let row = json!({"id":2,"state":"OPEN","author":{"uuid":bot},
            "destination":{"repository":{"uuid":repository},"branch":{"name":"main"},"commit":{"hash":base}},
            "source":{"repository":{"uuid":repository},"branch":{"name":"renovo/test"},"commit":{"hash":head}}});
        json!({"platform":"bitbucket","repository_id":repository,"bot_id":bot,
            "base":"main","base_sha":base,"desired":[group],"complete":true,"pages":[[row]],
            "records":[{"number":2,"branch":"renovo/test","head":head,"group":group}]})
    }

    #[test]
    fn bitbucket_requires_exact_project_author_branch_and_full_revisions() {
        let run = |v: &Value| {
            decisions(v.to_string().as_bytes())
                .unwrap()
                .remove(0)
                .action
        };
        assert_eq!(run(&bitbucket()), Action::Unchanged);
        let other = json!("{01234567-89ab-4cde-bfed-cba987654321}");
        for (pointer, change, expected) in [
            ("/author/uuid", other.clone(), Action::HoldForeign),
            ("/source/repository/uuid", other, Action::HoldForeign),
            (
                "/source/branch/name",
                json!("renovo/other"),
                Action::HoldForeign,
            ),
            (
                "/source/commit/hash",
                json!("c".repeat(40)),
                Action::HoldManual,
            ),
            (
                "/destination/commit/hash",
                json!("c".repeat(40)),
                Action::HoldIncomplete,
            ),
        ] {
            let mut input = bitbucket();
            *input["pages"][0][0].pointer_mut(pointer).unwrap() = change;
            assert_eq!(run(&input), expected, "{pointer}");
            input["desired"] = json!([]);
            assert_eq!(run(&input), expected, "{pointer}");
        }
        let mut partial = bitbucket();
        partial["records"] = json!([]);
        assert_eq!(run(&partial), Action::HoldIncomplete);
    }

    #[test]
    fn bitbucket_rejects_missing_or_ambiguous_identifiers() {
        for (pointer, change) in [
            ("/repository_id", json!(1)),
            ("/bot_id", json!("bot")),
            ("/bot_id", json!("{00000000-0000-0000-0000-000000000000}")),
            ("/base_sha", Value::Null),
            ("/records/0/head", json!("a".repeat(12))),
            (
                "/pages/0/0/destination/repository/uuid",
                bitbucket()["bot_id"].clone(),
            ),
            ("/pages/0/0/destination/branch/name", json!("other")),
            ("/pages/0/0/source/commit/hash", json!("a".repeat(12))),
            ("/pages/0/0/source/repository/uuid", Value::Null),
            ("/pages/0/0/author/uuid", json!("bot")),
            ("/pages/0/0/state", json!("MERGED")),
        ] {
            let mut input = bitbucket();
            *input.pointer_mut(pointer).unwrap() = change;
            assert_eq!(
                decisions(input.to_string().as_bytes()),
                Err(BAD),
                "{pointer}"
            );
        }
        let mut input = bitbucket();
        input["pages"] = json!([input["pages"][0], input["pages"][0]]);
        assert_eq!(decisions(input.to_string().as_bytes()), Err(BAD));
    }

    fn azure_input() -> Value {
        let mut snapshot = bitbucket();
        let id = "a1234567-1234-1234-1234-123456789abc";
        let author = "b1234567-1234-1234-1234-123456789abc";
        snapshot["platform"] = json!("azure");
        snapshot["repository_id"] = json!(id);
        snapshot["bot_id"] = json!(author);
        let head = "a".repeat(40);
        snapshot["source_refs"] = json!([{"name":"refs/heads/renovo/test","objectId":head}]);
        snapshot["pages"] = json!([[{"pullRequestId":2,"status":"active","repository":{"id":id},"createdBy":{"id":author},
          "sourceRefName":"refs/heads/renovo/test","targetRefName":"refs/heads/main","lastMergeSourceCommit":{"commitId":head},
          "lastMergeTargetCommit":{"commitId":"b".repeat(40)}}]]);
        snapshot
    }

    #[test]
    fn azure_requires_current_merge_metadata_and_complete_pagination() {
        let run = |v: &Value| {
            decisions(v.to_string().as_bytes())
                .unwrap()
                .remove(0)
                .action
        };
        assert_eq!(run(&azure_input()), Action::Unchanged);
        for (pointer, change, action) in [
            ("/source_refs", json!([]), Action::HoldIncomplete),
            (
                "/source_refs/0/objectId",
                json!("c".repeat(40)),
                Action::HoldIncomplete,
            ),
            (
                "/pages/0/0/lastMergeTargetCommit/commitId",
                json!("c".repeat(40)),
                Action::HoldIncomplete,
            ),
            (
                "/pages/0/0/lastMergeSourceCommit/commitId",
                json!("c".repeat(40)),
                Action::HoldIncomplete,
            ),
            (
                "/pages/0/0/createdBy/id",
                azure_input()["repository_id"].clone(),
                Action::HoldForeign,
            ),
            (
                "/pages/0/0/sourceRefName",
                json!("refs/heads/renovo/other"),
                Action::HoldForeign,
            ),
            ("/records/0/head", json!("c".repeat(40)), Action::HoldManual),
            ("/pages", json!([[]]), Action::HoldIncomplete),
            ("/complete", json!(false), Action::HoldIncomplete),
        ] {
            let mut input = azure_input();
            *input.pointer_mut(pointer).unwrap() = change;
            assert_eq!(run(&input), action, "{pointer}");
        }
        let mut input = azure_input();
        input["pages"][0][0]["forkSource"] = json!({"name":"refs/heads/renovo/test"});
        input["desired"] = json!([]);
        assert_eq!(run(&input), Action::HoldForeign);
    }

    #[test]
    fn azure_rejects_invalid_scope_or_missing_commit_information() {
        for (pointer, change) in [
            ("/source_refs", Value::Null),
            ("/source_refs/0/name", json!("refs/tags/renovo/test")),
            ("/repository_id", bitbucket()["repository_id"].clone()),
            ("/bot_id", json!(3)),
            ("/base_sha", json!("0000")),
            ("/pages/0/0/status", json!("completed")),
            ("/pages/0/0/repository/id", azure_input()["bot_id"].clone()),
            ("/pages/0/0/targetRefName", json!("main")),
            ("/pages/0/0/lastMergeSourceCommit", Value::Null),
            ("/pages/0/0/lastMergeTargetCommit", Value::Null),
        ] {
            let mut input = azure_input();
            *input.pointer_mut(pointer).unwrap() = change;
            assert_eq!(
                decisions(input.to_string().as_bytes()),
                Err(BAD),
                "{pointer}"
            );
        }
        let mut input = azure_input();
        input["source_refs"] = json!([input["source_refs"][0], input["source_refs"][0]]);
        assert_eq!(decisions(input.to_string().as_bytes()), Err(BAD));
    }
}
