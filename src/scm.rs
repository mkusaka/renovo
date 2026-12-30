//! Join vendor list responses to the publisher's durable PR ledger.
//! Neither a PR title nor a branch prefix is proof of ownership.
pub mod github;
mod gitlab;
mod review;
mod vendor;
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
    #[serde(rename = "bitbucket-server")]
    BitbucketServer,
    Codecommit,
    Gerrit,
    #[serde(rename = "scm-manager")]
    ScmManager,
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
    #[serde(default, deserialize_with = "present")]
    base_sha: Option<String>,
    #[serde(default, deserialize_with = "present")]
    github_base: Option<github::Snapshot>,
    #[serde(default, deserialize_with = "present")]
    gitlab_base: Option<gitlab::Snapshot>,
    #[serde(default, deserialize_with = "present")]
    observed_base: Option<ObservedBase>,
    source_refs: Option<Vec<GitRef>>,
    repository_metadata: Option<Value>,
    listed_ids: Option<Vec<String>>,
    base: String,
    desired: Vec<Group>,
    records: Vec<Record>,
    pages: Vec<review::Page>,
    complete: bool,
}
/// Independent supervisor projection. The caller authenticates the origin
/// and binds the observed ref to this repository before replay.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservedBase {
    repository_id: Value,
    branch: String,
    sha: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GitRef {
    name: String,
    object_id: String,
    #[serde(default)]
    is_locked: bool,
    is_locked_by: Option<serde::de::IgnoredAny>,
}
type Result<T> = std::result::Result<T, &'static str>;
const BAD: &str = "invalid SCM snapshot";

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    value: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(value).map(Some)
}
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
    canonical_id(value, 40)
}

fn canonical_id(value: &str, width: usize) -> bool {
    value.len() == width && commit(value) && !value.bytes().any(|b| b.is_ascii_uppercase())
}

fn valid_head(value: &str, width: Option<usize>) -> bool {
    width.map_or_else(|| commit(value), |n| canonical_id(value, n))
}

fn matches_id(row: &Value, path: &str, expected: &Value) -> Result<bool> {
    let actual = row.pointer(path).ok_or(BAD)?;
    if let Some(expected) = expected.as_str() {
        Ok(uuid(actual, expected.starts_with('{'))? == expected)
    } else {
        Ok(id(actual, "")? == id(expected, "")?)
    }
}

fn check_gitea_or_forgejo(row: &Value) -> Result<()> {
    // These providers populate the merge actor and commit on completed
    // merges. GitHub can expose a test merge SHA for an open pull request.
    if ["merged_by", "merge_commit_sha"]
        .iter()
        .any(|field| row.get(field).is_some_and(|value| !value.is_null()))
    {
        return Err(BAD);
    }
    for side in ["base", "head"] {
        let tip = &row[side];
        let repository = id(tip, "/repo/id")?;
        // Projected rows can omit the redundant scalar, but a supplied
        // repo_id must identify the same repository as the nested object.
        if tip.get("repo_id").is_some() && id(tip, "/repo_id")? != repository {
            return Err(BAD);
        }
    }
    Ok(())
}

fn branch(name: &str, qualified: bool) -> Result<&str> {
    if qualified {
        name.strip_prefix("refs/heads/")
            .filter(|b| !b.is_empty())
            .ok_or(BAD)
    } else {
        Ok(name)
    }
}

fn git_refs(refs: Option<Vec<GitRef>>, azure: bool) -> Result<BTreeMap<String, String>> {
    let mut tips = BTreeMap::new();
    for entry in refs.ok_or(BAD)? {
        let name = branch(&entry.name, true)?;
        if (azure
            && (!name.starts_with("renovo/") || entry.is_locked || entry.is_locked_by.is_some()))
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
    normalize(serde_json::from_slice(bytes).map_err(|_| BAD)?)
}

fn normalize(input: Input) -> Result<Vec<Decision>> {
    let Input {
        platform,
        repository_id,
        bot_id,
        base_sha,
        github_base,
        gitlab_base,
        observed_base,
        source_refs,
        repository_metadata,
        listed_ids,
        base,
        desired,
        records,
        pages,
        mut complete,
    } = input;
    let pages = review::pages(platform, pages, &mut complete)?;
    let gerrit = matches!(platform, Platform::Gerrit);
    let manager = matches!(platform, Platform::ScmManager);
    let azure = matches!(platform, Platform::Azure);
    let bitbucket = matches!(platform, Platform::Bitbucket);
    let server = matches!(platform, Platform::BitbucketServer);
    let mut code = if matches!(platform, Platform::Codecommit) {
        Some(vendor::CodeCommit::new(
            &repository_id,
            &bot_id,
            repository_metadata.as_ref().ok_or(BAD)?,
            listed_ids.ok_or(BAD)?,
        )?)
    } else {
        if (!manager && repository_metadata.is_some()) || listed_ids.is_some() {
            return Err(BAD);
        }
        None
    };
    let cloud = azure || bitbucket;
    if (github_base.is_some() && !matches!(platform, Platform::Github))
        || (gitlab_base.is_some() && !matches!(platform, Platform::Gitlab))
        || (observed_base.is_some()
            && !matches!(
                platform,
                Platform::Gitea
                    | Platform::Forgejo
                    | Platform::Bitbucket
                    | Platform::BitbucketServer
                    | Platform::Azure
                    | Platform::Codecommit
                    | Platform::Gerrit
            ))
    {
        return Err(BAD);
    }
    let exact_sha = cloud
        || server
        || code.is_some()
        || gerrit
        || manager
        || github_base.is_some()
        || gitlab_base.is_some()
        || observed_base.is_some();
    let tips = if azure || manager {
        git_refs(source_refs, azure)?
    } else if source_refs.is_some() {
        return Err(BAD);
    } else {
        BTreeMap::new()
    };
    if gerrit {
        review::project(&repository_id)?;
        id(&bot_id, "")?;
    } else if manager {
        review::repository(repository_metadata.as_ref().ok_or(BAD)?, &repository_id)?;
        label(&bot_id, "")?;
    } else if cloud {
        uuid(&repository_id, bitbucket)?;
        uuid(&bot_id, bitbucket)?;
    } else if code.is_none() {
        id(&repository_id, "")?;
        id(&bot_id, "")?;
    }
    let approved = match base_sha.as_deref() {
        Some(sha) if github_base.is_some() && canonical_id(sha, sha.len()) => sha,
        Some(sha) if exact_sha && cloud_sha(sha) => sha,
        None if !exact_sha => "",
        _ => return Err(BAD),
    };
    if let Some(snapshot) = &github_base {
        complete &= snapshot.check(id(&repository_id, "")?, &base, approved)?;
    }
    if let Some(snapshot) = &gitlab_base {
        complete &= snapshot.check(id(&repository_id, "")?, &base, approved)?;
        snapshot.check_sources(&pages)?;
    }
    if let Some(observation) = &observed_base {
        if observation.repository_id != repository_id
            || observation.branch != base
            || !crate::gitlab::path_safe(&base)
            || !cloud_sha(&observation.sha)
        {
            return Err(BAD);
        }
        complete &= observation.sha == approved;
    }
    if manager {
        complete &= tips.get(&base).map(String::as_str) == Some(approved);
    }
    if base.trim().is_empty() || pages.is_empty() {
        return Err(BAD);
    }
    let width = exact_sha.then_some(approved.len());
    // Unpinned inputs have no trusted target SHA to establish object format.
    // Still require a single format across all records and observations.
    let mut basic_width = records.first().map(|r| r.head.len());
    if !exact_sha && records.iter().any(|r| Some(r.head.len()) != basic_width) {
        return Err(BAD);
    }
    let mut ledger = Ledger::new(records, width, gerrit, complete)?;
    for review::Row(row) in pages.into_iter().flatten() {
        let observation = if gerrit {
            review::gerrit(&row, &repository_id, &bot_id, &base, approved)?
        } else if manager {
            review::manager(&row, &bot_id, &base, &tips)?
        } else if let Some(api) = &mut code {
            api.read(&row, &base, approved)?
        } else if server {
            vendor::server(&row, &repository_id, &bot_id, &base, approved)?
        } else {
            let gitlab = matches!(platform, Platform::Gitlab);
            if matches!(platform, Platform::Gitea | Platform::Forgejo) {
                check_gitea_or_forgejo(&row)?;
            }
            if (!cloud
                && (row.get("merged").is_some_and(|v| v != false)
                    || ["merged_at", "closed_at"]
                        .iter()
                        .any(|field| row.get(field).is_some_and(|v| !v.is_null()))))
                || (gitlab && row.get("project_id").is_some_and(|id| id != &repository_id))
                || (azure
                    && (["/repository/isDisabled", "/repository/isInMaintenance"]
                        .iter()
                        .any(|path| row.pointer(path).is_some_and(|v| v != false))
                        || ["closedDate", "closedBy"]
                            .iter()
                            .any(|field| row.get(field).is_some_and(|v| !v.is_null()))))
                || (bitbucket && row.get("closed_by").is_some_and(|v| !v.is_null()))
                || (matches!(
                    platform,
                    Platform::Github | Platform::Gitea | Platform::Forgejo
                ) && ["/base/repo/archived", "/base/repo/disabled"]
                    .iter()
                    .any(|path| row.pointer(path).is_some_and(|v| v != false)))
            {
                return Err(BAD);
            }
            let mut current = match &github_base {
                Some(snapshot) => snapshot.pr_current(&row, approved)?,
                None => true,
            };
            if gitlab {
                current = gitlab::mr_current(&row, gitlab_base.as_ref().map(|_| approved))?;
            }
            if cloud || observed_base.is_some() {
                let observed = label(
                    &row,
                    if azure {
                        "/lastMergeTargetCommit/commitId"
                    } else if bitbucket {
                        "/destination/commit/hash"
                    } else {
                        "/base/sha"
                    },
                )?;
                if !cloud_sha(observed) {
                    return Err(BAD);
                }
                current = approved == observed;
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
            if !matches_id(&row, repo, &repository_id)?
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
            let head = label(&row, head)?;
            if !valid_head(head, width) {
                return Err(BAD);
            }
            if !exact_sha {
                if *basic_width.get_or_insert(head.len()) != head.len() {
                    return Err(BAD);
                }
                if !gitlab && row.pointer("/base/sha").is_some() {
                    let base_tip = label(&row, "/base/sha")?;
                    if !commit(base_tip) || base_tip.len() != head.len() {
                        return Err(BAD);
                    }
                }
            }
            let fork = azure && row.get("forkSource").is_some_and(|v| !v.is_null());
            if azure && !fork && branch == base {
                return Err(BAD);
            }
            let owned = matches_id(&row, author, &bot_id)?
                && matches_id(&row, source, &repository_id)?
                && !fork;
            vendor::Observation {
                number,
                source: branch,
                head,
                owned,
                current,
            }
        };
        ledger.observe(observation, azure.then_some(&tips))?;
    }
    ledger.complete &= code.as_ref().is_none_or(vendor::CodeCommit::complete);
    ledger.decisions(&desired)
}

/// Shared publication state. The live reader can join typed PRs directly
/// without re-encoding their metadata into an offline snapshot.
struct Ledger {
    pending: BTreeMap<u64, Record>,
    seen: BTreeSet<u64>,
    changes: BTreeSet<String>,
    open: Vec<PullRequest>,
    complete: bool,
    gerrit: bool,
}
impl Ledger {
    fn new(
        records: Vec<Record>,
        width: Option<usize>,
        gerrit: bool,
        complete: bool,
    ) -> Result<Self> {
        let mut ledger = BTreeMap::new();
        let mut branches = BTreeSet::new();
        for record in records {
            if record.number == 0
                || !valid_head(&record.head, width)
                || !(if gerrit {
                    review::change_id(&record.branch)
                } else {
                    record.branch.starts_with("renovo/")
                })
                || !branches.insert(record.branch.clone())
                || ledger.insert(record.number, record).is_some()
            {
                return Err(BAD);
            }
        }

        Ok(Self {
            pending: ledger,
            seen: BTreeSet::new(),
            changes: BTreeSet::new(),
            open: Vec::new(),
            gerrit,
            complete,
        })
    }

    fn observe(
        &mut self,
        observation: vendor::Observation<'_>,
        tips: Option<&BTreeMap<String, String>>,
    ) -> Result<()> {
        let vendor::Observation {
            number,
            source: branch,
            head,
            owned,
            current,
        } = observation;
        if !self.seen.insert(number) || (self.gerrit && !self.changes.insert(branch.to_owned())) {
            return Err(BAD);
        }
        self.complete &= current;
        let Some(record) = self.pending.remove(&number) else {
            if branch.starts_with("renovo/") || (self.gerrit && owned) {
                self.complete = false;
            }
            return Ok(());
        };
        let bot_owned = owned && record.branch == branch;
        if bot_owned && let Some(tips) = tips {
            // Last merge evaluation can lag the current ref.
            self.complete &= tips.get(branch).map(String::as_str) == Some(head);
        }
        self.open.push(PullRequest {
            number,
            group: record.group,
            head: head.into(),
            bot_owned,
            manually_edited: head != record.head,
        });
        Ok(())
    }

    fn decisions(self, desired: &[Group]) -> Result<Vec<Decision>> {
        reconcile(
            desired,
            &self.open,
            self.complete && self.pending.is_empty(),
        )
        .map_err(|_| BAD)
    }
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
            for field in ["merged", "closed_at", "merged_at"] {
                let mut conflict = input.clone();
                conflict["pages"][0][0][field] = json!(true);
                assert!(decisions(conflict.to_string().as_bytes()).is_err());
            }
            let mut disabled = input.clone();
            let pr = &mut disabled["pages"][0][0];
            if platform == "gitlab" {
                pr["project_id"] = json!(8)
            } else {
                pr["base"]["repo"]["archived"] = json!(true)
            }
            assert!(decisions(disabled.to_string().as_bytes()).is_err());
            if matches!(platform, "gitea" | "forgejo") {
                let mut fork = input.clone();
                fork["pages"][0][0]["head"]["repo"]["id"] = json!(9);
                assert_eq!(run(&fork), Action::HoldForeign);
            }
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
    fn contradictory_vendor_metadata_rejects_a_nominally_open_request() {
        let mut azure = azure_input();
        azure["pages"][0][0]["repository"]["isDisabled"] = json!(true);
        assert!(decisions(azure.to_string().as_bytes()).is_err());
        let mut cloud = bitbucket();
        cloud["pages"][0][0]["closed_by"] = json!({"uuid":cloud["bot_id"]});
        assert!(decisions(cloud.to_string().as_bytes()).is_err());
    }

    #[test]
    fn azure_requires_an_available_repository_and_unlocked_sources() {
        let mut input = azure_input();
        input["pages"][0][0]["repository"]["isInMaintenance"] = json!(false);
        input["pages"][0][0]["closedBy"] = Value::Null;
        input["source_refs"][0]["isLocked"] = json!(false);
        input["source_refs"][0]["isLockedBy"] = Value::Null;
        assert_eq!(
            decisions(input.to_string().as_bytes()).unwrap()[0].action,
            Action::Unchanged
        );
        for (path, value) in [
            ("/pages/0/0/repository/isInMaintenance", json!(true)),
            ("/pages/0/0/repository/isInMaintenance", Value::Null),
            ("/pages/0/0/closedBy", json!({"id":input["bot_id"]})),
            ("/source_refs/0/isLocked", json!(true)),
            ("/source_refs/0/isLocked", json!("false")),
            ("/source_refs/0/isLockedBy", json!({"id":input["bot_id"]})),
        ] {
            let mut changed = input.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert_eq!(
                decisions(changed.to_string().as_bytes()),
                Err(BAD),
                "{path}"
            );
        }
        input["pages"][0][0]["sourceRefName"] = json!("refs/heads/main");
        assert_eq!(decisions(input.to_string().as_bytes()), Err(BAD));
        input["pages"][0][0]["forkSource"] = json!({"name":"refs/heads/main"});
        assert_eq!(
            decisions(input.to_string().as_bytes()).unwrap()[0].action,
            Action::HoldForeign
        );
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
