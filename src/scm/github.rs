//! Read a bounded, independently approved GitHub.com snapshot for reconciliation.
//! Every network call is a GET. Neither PR content nor a worker controls the host.
use super::{Decision, Group, Ledger, Record, Result, canonical_id, vendor::Observation};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::time::{Duration, Instant};
use url::Url;
use zeroize::Zeroizing;

const FAILED: &str = "GitHub snapshot failed";
const STALE: &str = "GitHub snapshot is stale or incomplete";
const LIMIT: usize = 4 * 1024 * 1024;
const PAGE_SIZE: usize = 50;
const MAX_ROWS: usize = 1000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval<'a> {
    repository: &'a str,
    repository_id: u64,
    owner_id: u64,
    bot_id: u64,
    base: &'a str,
    base_sha: &'a str,
    bearer: &'a str,
    desired: Vec<Group>,
    records: Vec<Record>,
    complete: bool,
}

#[derive(Deserialize, PartialEq, Eq)]
struct User {
    id: u64,
}
#[derive(Deserialize, PartialEq, Eq)]
struct Repository {
    id: u64,
    full_name: String,
    owner: User,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    disabled: bool,
}
#[derive(Deserialize, PartialEq, Eq)]
struct Tip {
    sha: String,
    #[serde(rename = "ref")]
    branch: String,
    repo: Repository,
}
#[derive(Deserialize, PartialEq, Eq)]
struct Pull {
    number: u64,
    state: String,
    user: User,
    head: Tip,
    base: Tip,
    closed_at: Option<String>,
    merged_at: Option<String>,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
    commit: Commit,
}
#[derive(Deserialize)]
struct Commit {
    sha: String,
}

/// Offline evidence from two GET responses, independent of PR metadata.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    repository: String,
    owner_id: u64,
    repository_metadata: Repository,
    branch: Branch,
}

impl Snapshot {
    pub(super) fn check(&self, repository_id: u64, base: &str, sha: &str) -> Result<bool> {
        let (owner, name) = self.repository.split_once('/').ok_or(FAILED)?;
        if !component(owner)
            || !component(name)
            || !component(base)
            || self.owner_id == 0
            || !self
                .repository_metadata
                .matches(repository_id, self.owner_id, &self.repository)
            || self.branch.name != base
            || !canonical_id(&self.branch.commit.sha, sha.len())
        {
            return Err(FAILED);
        }
        Ok(self.branch.commit.sha == sha)
    }

    pub(super) fn pr_current(&self, row: &serde_json::Value, sha: &str) -> Result<bool> {
        let observed = super::label(row, "/base/sha")?;
        if !canonical_id(observed, sha.len()) {
            return Err(FAILED);
        }
        for path in ["/base/repo", "/head/repo"] {
            let repo = row.pointer(path).ok_or(FAILED)?;
            if super::id(repo, "/id")? == self.repository_metadata.id
                && (super::id(repo, "/owner/id")? != self.owner_id
                    || super::label(repo, "/full_name")? != self.repository)
            {
                return Err(FAILED);
            }
        }
        Ok(observed == sha)
    }
}

impl Repository {
    fn matches(&self, id: u64, owner: u64, name: &str) -> bool {
        !self.archived
            && !self.disabled
            && self.id == id
            && self.owner.id == owner
            && self.full_name == name
    }
}

type Body = Zeroizing<Vec<u8>>;

fn component(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && !s.starts_with(['.', '-'])
        && !s.ends_with('.')
        && !s.ends_with(".lock")
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
}
// Bind every live observation to the approved repository object format.
// Offline vendor fixtures and write approvals keep their own contracts.
fn validate(a: &Approval<'_>) -> Result<()> {
    let (owner, repo) = a.repository.split_once('/').ok_or(FAILED)?;
    if !component(owner)
        || !component(repo)
        || !component(a.base)
        || !canonical_id(a.base_sha, a.base_sha.len())
        || [a.repository_id, a.owner_id, a.bot_id].contains(&0)
        || !(1..=4096).contains(&a.bearer.len())
        || !a
            .bearer
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~+/=".contains(&c))
        || a.records.len() > 64
        || a.records.iter().any(|r| {
            !r.branch.starts_with("renovo/")
                || r.branch.len() > 256
                || !r.branch.split('/').all(component)
                || !canonical_id(&r.head, a.base_sha.len())
                || r.number == 0
        })
    {
        return Err(FAILED);
    }
    Ok(())
}
fn matches(repo: &Repository, a: &Approval<'_>) -> bool {
    repo.matches(a.repository_id, a.owner_id, a.repository)
}

fn check_repo(a: &Approval<'_>, get: &mut impl FnMut(&str) -> Result<Body>) -> Result<()> {
    let repo: Repository = serde_json::from_slice(&get("")?).map_err(|_| FAILED)?;
    if !matches(&repo, a) {
        return Err(STALE);
    }
    Ok(())
}
fn tip(name: &str, width: usize, get: &mut impl FnMut(&str) -> Result<Body>) -> Result<String> {
    let branch: Branch =
        serde_json::from_slice(&get(&format!("/branches/{}", name.replace('/', "%2F")))?)
            .map_err(|_| FAILED)?;
    if branch.name != name || !canonical_id(&branch.commit.sha, width) {
        return Err(STALE);
    }
    Ok(branch.commit.sha)
}
fn list(
    a: &Approval<'_>,
    get: &mut impl FnMut(&str) -> Result<Body>,
) -> Result<BTreeMap<u64, Pull>> {
    let mut result = BTreeMap::new();
    let mut short = false;
    for page in 1..=MAX_ROWS / PAGE_SIZE + 1 {
        let path = format!(
            "/pulls?state=open&base={}&sort=created&direction=asc&per_page={PAGE_SIZE}&page={page}",
            a.base
        );
        let rows: Vec<Pull> = serde_json::from_slice(&get(&path)?).map_err(|_| FAILED)?;
        if rows.is_empty() {
            return Ok(result);
        }
        if short || rows.len() > PAGE_SIZE || result.len() + rows.len() > MAX_ROWS {
            return Err(STALE);
        }
        short = rows.len() < PAGE_SIZE;
        for row in rows {
            if !matches(&row.base.repo, a)
                || row.base.branch != a.base
                || row.base.sha != a.base_sha
                || row.state != "open"
                || row.closed_at.is_some()
                || row.merged_at.is_some()
                || row.number == 0
                || row.user.id == 0
                || row.head.branch.trim().is_empty()
                || row.head.branch.chars().any(char::is_control)
                || !canonical_id(&row.head.sha, a.base_sha.len())
                || row.head.repo.id == 0
                || row.head.repo.owner.id == 0
                || (row.head.repo.id == a.repository_id && !matches(&row.head.repo, a))
                || result.insert(row.number, row).is_some()
            {
                return Err(STALE);
            }
        }
    }
    Err(STALE)
}

fn inspect(
    mut a: Approval<'_>,
    mut get: impl FnMut(&str) -> Result<Body>,
) -> Result<Vec<Decision>> {
    validate(&a)?;
    // Reject duplicate approvals before issuing even a metadata read.
    let mut ledger = Ledger::new(
        std::mem::take(&mut a.records),
        Some(a.base_sha.len()),
        false,
        a.complete,
    )?;
    check_repo(&a, &mut get)?;
    if tip(a.base, a.base_sha.len(), &mut get)? != a.base_sha {
        return Err(STALE);
    }
    let rows = list(&a, &mut get)?;
    for record in ledger.pending.values() {
        if let Some(row) = rows.get(&record.number)
            && row.user.id == a.bot_id
            && row.head.branch == record.branch
            && matches(&row.head.repo, &a)
        {
            ledger.complete &= tip(&record.branch, a.base_sha.len(), &mut get)? == row.head.sha;
        }
    }
    if rows != list(&a, &mut get)? || tip(a.base, a.base_sha.len(), &mut get)? != a.base_sha {
        return Err(STALE);
    }
    check_repo(&a, &mut get)?;
    for (number, pull) in rows {
        ledger.observe(
            Observation {
                number,
                source: &pull.head.branch,
                head: &pull.head.sha,
                owned: pull.user.id == a.bot_id && pull.head.repo.id == a.repository_id,
                current: true,
            },
            None,
        )?;
    }
    ledger.decisions(&a.desired)
}

/// Accept only a trusted supervisor envelope over a private pipe.
pub fn status(input: impl Read) -> Result<Vec<Decision>> {
    let mut data = Zeroizing::new(Vec::with_capacity(LIMIT + 1));
    input
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| FAILED)?;
    if data.len() > LIMIT {
        return Err(FAILED);
    }
    let a: Approval<'_> = serde_json::from_slice(&data).map_err(|_| FAILED)?;
    let root = format!("https://api.github.com/repos/{}", a.repository);
    let bearer = a.bearer;
    let start = Instant::now();
    let mut remaining = 64 * 1024 * 1024usize;
    inspect(a, |path| {
        if start.elapsed() >= Duration::from_secs(90) {
            return Err(STALE);
        }
        let url = Url::parse(&format!("{root}{path}")).map_err(|_| FAILED)?;
        let bytes = crate::isolation::github_get(&url, bearer).map_err(|_| FAILED)?;
        remaining = remaining.checked_sub(bytes.len()).ok_or(STALE)?;
        Ok(bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reconcile::Action;
    use serde_json::{Value, json};

    fn approval() -> Value {
        let group = json!({"name":"weekly","updates":[{"dep":{"manager":"npm","datasource":"npm","file":"package.json","name":"widget","current":"1.0.0"},"next":"1.1.0"}]});
        json!({"repository":"example/project","repository_id":7,"owner_id":3,"bot_id":4,"base":"main","base_sha":"b".repeat(40),
      "records":[{"number":2,"branch":"renovo/test","head":"a".repeat(40),"group":group}],"complete":true,
      "desired":[group],"bearer":"fixture"})
    }
    fn repo() -> Value {
        json!({"id":7,"owner":{"id":3},"full_name":"example/project"})
    }
    fn row() -> Value {
        json!({"number":2,"state":"open","user":{"id":4},"title":"ignored","body":"private",
      "head":{"repo":repo(),"sha":"a".repeat(40),"ref":"renovo/test"},
      "base":{"repo":repo(),"sha":"b".repeat(40),"ref":"main"}})
    }
    fn scan(mut change: impl FnMut(usize, &str, &mut Value)) -> Result<Vec<Decision>> {
        let data = approval().to_string();
        let a: Approval<'_> = serde_json::from_str(&data).unwrap();
        let mut count = 0;
        inspect(a, |path| {
            count += 1;
            let mut page = match path {
                "" => repo(),
                "/branches/main" => json!({"name":"main","commit":{"sha":"b".repeat(40)}}),
                "/branches/renovo%2Ftest" => {
                    json!({"name":"renovo/test","commit":{"sha":"a".repeat(40)}})
                }
                "/pulls?state=open&base=main&sort=created&direction=asc&per_page=50&page=1" => {
                    json!([row()])
                }
                "/pulls?state=open&base=main&sort=created&direction=asc&per_page=50&page=2" => {
                    json!([])
                }
                _ => panic!("unexpected request"),
            };
            change(count, path, &mut page);
            Ok(Zeroizing::new(page.to_string().into_bytes()))
        })
    }
    #[test]
    fn live_snapshot_preserves_the_full_approved_revision() {
        for width in [40, 64] {
            let mut input = approval();
            input["base_sha"] = json!("b".repeat(width));
            input["complete"] = json!(false);
            input["records"] = json!([]);
            let data = input.to_string();
            let scan_tip = |observed: usize| {
                inspect(serde_json::from_str(&data).unwrap(), |path| {
                    let body = match path {
                        "" => repo(),
                        "/branches/main" => {
                            json!({"name":"main","commit":{"sha":"b".repeat(observed)}})
                        }
                        p if p.starts_with("/pulls?") => json!([]),
                        _ => panic!("unexpected request"),
                    };
                    Ok(Zeroizing::new(body.to_string().into_bytes()))
                })
            };
            assert_eq!(scan_tip(width).unwrap()[0].action, Action::HoldIncomplete);
            assert!(scan_tip(104 - width).is_err());
            input["records"] = approval()["records"].clone();
            input["records"][0]["head"] = json!("a".repeat(104 - width));
            let data = input.to_string();
            assert!(
                inspect(serde_json::from_str(&data).unwrap(), |_| panic!(
                    "unexpected request"
                ))
                .is_err()
            );
        }
    }

    #[test]
    fn stable_snapshot_joins_the_existing_ledger() {
        let mut calls = 0;
        let result = scan(|_, _, _| calls += 1).unwrap();
        assert_eq!(calls, 9);
        assert_eq!(result[0].action, Action::Unchanged);
        assert_eq!(
            result[0].expected_head.as_deref(),
            Some("a".repeat(40).as_str())
        );
        assert!(!serde_json::to_string(&result).unwrap().contains("private"));
    }
    #[test]
    fn changed_or_missing_branches_and_lists_fail_closed() {
        for index in [1, 2, 3, 6, 8, 9] {
            assert_eq!(
                scan(|call, _, page| if call == index {
                    match index {
                        1 | 9 => page["owner"]["id"] = json!(44),
                        2 | 8 => page["commit"]["sha"] = json!("c".repeat(40)),
                        3 => page[0]["base"]["sha"] = json!("c".repeat(40)),
                        _ => *page = json!([]),
                    }
                }),
                Err(STALE)
            );
        }
        let result = scan(|_, path, page| {
            if path.starts_with("/branches/renovo") {
                page["commit"]["sha"] = json!("c".repeat(40));
            }
        })
        .unwrap();
        assert_eq!(result[0].action, Action::HoldIncomplete);
        let result = scan(|_, path, page| {
            if path.starts_with("/pulls") {
                *page = json!([]);
            }
        })
        .unwrap();
        assert_eq!(result[0].action, Action::HoldIncomplete);
    }
    #[test]
    fn inactive_repositories_and_claimed_merged_rows_are_rejected() {
        for key in ["disabled", "archived"] {
            assert_eq!(
                scan(|_, path, page| if path.is_empty() {
                    page[key] = json!(true)
                }),
                Err(STALE)
            );
            assert_eq!(
                scan(|_, path, page| if path.ends_with("page=1") {
                    page[0]["base"]["repo"][key] = json!(true)
                }),
                Err(STALE)
            );
        }
        assert_eq!(
            scan(|_, path, page| if path.ends_with("page=1") {
                page[0]["merged_at"] = json!("present")
            }),
            Err(STALE)
        );
    }

    #[test]
    fn a_fork_cannot_cause_a_branch_read() {
        let result = scan(|_, path, page| {
            assert!(!path.starts_with("/branches/renovo"));
            if path.ends_with("page=1") {
                page[0]["head"]["repo"] =
                    json!({"id":9,"owner":{"id":5},"full_name":"fork/project"})
            }
        })
        .unwrap();
        assert_eq!(result[0].action, Action::HoldForeign);
    }
    #[test]
    fn typed_reads_agree_with_offline_ledger_decisions() {
        for mutation in ["none", "author", "manual", "branch", "absent"] {
            let mut observed = row();
            match mutation {
                "author" => observed["user"]["id"] = json!(88),
                "manual" => observed["head"]["sha"] = json!("f".repeat(40)),
                "branch" => observed["head"]["ref"] = json!("renovo/other"),
                _ => {}
            }
            let rows = if mutation == "absent" {
                json!([])
            } else {
                json!([observed])
            };
            let live = scan(|_, path, page| {
                if path.ends_with("page=1") {
                    *page = rows.clone()
                }
                if mutation == "manual" && path.starts_with("/branches/renovo") {
                    page["commit"]["sha"] = json!("f".repeat(40));
                }
            })
            .unwrap();
            let mut offline = approval();
            let fields = offline.as_object_mut().unwrap();
            for name in ["base_sha", "bearer", "owner_id", "repository"] {
                fields.remove(name);
            }
            offline["platform"] = json!("github");
            offline["pages"] = json!([rows]);
            assert_eq!(
                live,
                crate::scm::decisions(offline.to_string().as_bytes()).unwrap(),
                "{mutation}"
            );
        }
    }

    fn replay() -> Value {
        let mut v = approval();
        let fields = v.as_object_mut().unwrap();
        for name in ["repository", "owner_id", "bearer"] {
            fields.remove(name);
        }
        v["platform"] = json!("github");
        v["github_base"] = json!({"owner_id":3,"repository":"example/project","repository_metadata":repo(),
            "branch":{"name":"main","commit":{"sha":"b".repeat(40)}}});
        v["pages"] = json!([[row()]]);
        v
    }

    #[test]
    fn replay_binds_all_github_ids_to_the_approved_width() {
        let fields = [
            ("/base_sha", "b"),
            ("/github_base/branch/commit/sha", "b"),
            ("/pages/0/0/base/sha", "b"),
            ("/pages/0/0/head/sha", "a"),
            ("/records/0/head", "a"),
        ];
        let mut v = replay();
        for (path, digit) in fields {
            *v.pointer_mut(path).unwrap() = json!(digit.repeat(64));
        }
        let result = crate::scm::decisions(v.to_string().as_bytes()).unwrap();
        assert_eq!(result[0].action, Action::Unchanged);
        for (path, digit) in fields {
            for invalid in [digit.repeat(40), "A".repeat(64), "0".repeat(64)] {
                let mut bad = v.clone();
                *bad.pointer_mut(path).unwrap() = json!(invalid);
                assert!(crate::scm::decisions(bad.to_string().as_bytes()).is_err());
            }
        }
    }

    #[test]
    fn replay_checks_target_even_with_empty_pages() {
        let action = |v: &Value| {
            crate::scm::decisions(v.to_string().as_bytes())
                .unwrap()
                .remove(0)
                .action
        };
        let mut v = replay();
        assert_eq!(action(&v), Action::Unchanged);
        v["pages"][0][0]["base"]["sha"] = json!("c".repeat(40));
        assert_eq!(action(&v), Action::HoldIncomplete);
        v["records"] = json!([]);
        v["pages"] = json!([[]]);
        assert_eq!(action(&v), Action::Create);
        v["github_base"]["branch"]["commit"]["sha"] = json!("c".repeat(40));
        assert_eq!(action(&v), Action::HoldIncomplete);
    }

    #[test]
    fn replay_rejects_wrong_scope_and_incomplete_evidence() {
        for (path, change) in [
            ("/base_sha", Value::Null),
            ("/github_base", Value::Null),
            ("/platform", json!("forgejo")),
            ("/github_base/repository", json!("other/project")),
            ("/github_base/owner_id", json!(99)),
            ("/github_base/branch/name", json!("other")),
            ("/github_base/repository_metadata/id", json!(88)),
            ("/pages/0/0/base/repo/owner/id", json!(99)),
            ("/pages/0/0/head/repo/full_name", json!("other/project")),
            ("/pages/0/0/base/sha", json!("short")),
        ] {
            let mut v = replay();
            *v.pointer_mut(path).unwrap() = change;
            assert!(
                crate::scm::decisions(v.to_string().as_bytes()).is_err(),
                "{path}"
            );
        }
        for name in ["base_sha", "github_base"] {
            let mut v = replay();
            v.as_object_mut().unwrap().remove(name);
            assert!(crate::scm::decisions(v.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn pagination_requires_unique_numbers_and_a_terminal_empty_page() {
        let data = approval().to_string();
        let a: Approval<'_> = serde_json::from_str(&data).unwrap();
        for duplicate in [true, false] {
            let mut calls = 0;
            let found = list(&a, &mut |_| {
                calls += 1;
                let rows = match calls {
                    1 => (1..=PAGE_SIZE)
                        .map(|n| {
                            let mut p = row();
                            p["number"] = json!(n);
                            p
                        })
                        .collect::<Vec<_>>(),
                    2 => {
                        let mut p = row();
                        if !duplicate {
                            p["number"] = json!(PAGE_SIZE + 1)
                        }
                        vec![p]
                    }
                    3 => vec![],
                    _ => panic!("unexpected page"),
                };
                Ok(Zeroizing::new(serde_json::to_vec(&rows).unwrap()))
            });
            assert_eq!(
                found.map(|r| r.len()),
                if duplicate {
                    Err(STALE)
                } else {
                    Ok(PAGE_SIZE + 1)
                }
            );
        }
        assert_eq!(list(&a, &mut |_| Err(FAILED)).map(|r| r.len()), Err(FAILED));
    }
    #[test]
    fn duplicate_approved_branch_or_number_never_issues_a_read() {
        for (field, replacement) in [("branch", json!("renovo/other")), ("number", json!(33))] {
            let mut request = approval();
            let mut duplicate = request["records"][0].clone();
            duplicate[field] = replacement;
            request["records"].as_array_mut().unwrap().push(duplicate);
            let bytes = request.to_string();
            let a = serde_json::from_str(&bytes).unwrap();
            assert!(inspect(a, |_| panic!("unexpected read")).is_err());
        }
    }

    #[test]
    fn rejects_unapproved_scope_before_contact() {
        for (field, bad) in [
            ("base", json!("main?next=x")),
            ("repository", json!("user/other/repo")),
            ("owner_id", json!(0)),
            ("base_sha", json!("abc")),
            ("bearer", json!("header\n")),
        ] {
            let mut input = approval();
            input[field] = bad;
            let data = input.to_string();
            if let Ok(a) = serde_json::from_str(&data) {
                assert_eq!(inspect(a, |_| panic!("unexpected request")), Err(FAILED));
            } else {
                assert_eq!(status(data.as_bytes()), Err(FAILED));
            }
        }
        for url in [
            "https://api.github.com.evil.invalid/repos/a/b",
            "https://api.github.com/user",
            "https://example.invalid/repos/a/b",
        ] {
            assert!(crate::isolation::github_get(&Url::parse(url).unwrap(), "fixture").is_err());
        }
    }
}
