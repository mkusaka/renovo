//! Authenticated, read-only collection. No URL is derived from a response.
use super::{
    Approval, Identity, Input, LIMIT, Observed, Policy, Pull, Report, RequiredCheck, Review,
    RunList, Scope, check, component, validate,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    io::Read,
    time::{Duration, Instant},
};
use url::Url;
use zeroize::Zeroizing;

type Body = Zeroizing<Vec<u8>>;
type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "GitHub lifecycle collection failed";
const STALE: &str = "GitHub lifecycle evidence is stale or incomplete";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    repository: &'a str,
    owner_id: u64,
    bearer: &'a str,
    schema: u8,
    expected: Scope,
    bot_id: u64,
    authorized_approvers: Vec<u64>,
    required_reviewers: Vec<u64>,
    required_checks: Vec<RequiredCheck>,
    approval: Option<Approval>,
}

#[derive(Deserialize)]
struct Repository {
    id: u64,
    owner: Identity,
    full_name: String,
    archived: bool,
    disabled: bool,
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

fn decode<T: DeserializeOwned>(bytes: Body) -> Result<T> {
    serde_json::from_slice(&bytes).map_err(|_| FAILED)
}

fn recheck(a: &Request<'_>, get: &mut impl FnMut(&str) -> Result<Body>) -> Result<()> {
    let repo: Repository = decode(get("")?)?;
    let scope = &a.expected;
    if repo.id != scope.repository_id
        || repo.owner.id != a.owner_id
        || repo.full_name != a.repository
        || repo.archived
        || repo.disabled
    {
        return Err(STALE);
    }
    for (name, sha) in [(&scope.base, &scope.base_sha), (&scope.branch, &scope.head)] {
        let tip: Branch = decode(get(&format!("/branches/{}", name.replace('/', "%2F")))?)?;
        if &tip.name != name || &tip.commit.sha != sha {
            return Err(STALE);
        }
    }
    Ok(())
}

// Both endpoints must end in an empty page, including after a short page.
// Check counts refer to the complete list and must be stable across pages.
fn pages<T>(
    mut fetch: impl FnMut(usize) -> Result<(Vec<T>, Option<usize>)>,
) -> Result<Vec<Vec<T>>> {
    let mut result = Vec::new();
    let mut count = 0;
    let mut total = None;
    for page in 1..=11 {
        let (rows, observed) = fetch(page)?;
        if page == 1 {
            total = observed;
        }
        if observed != total || total.is_some_and(|n| n > 1000) || rows.len() > 100 {
            return Err(STALE);
        }
        if rows.is_empty() {
            if total.is_some_and(|n| n != count) {
                return Err(STALE);
            }
            result.push(rows);
            return Ok(result);
        }
        if count != 100 * (page - 1) || count + rows.len() > total.unwrap_or(1000) {
            return Err(STALE);
        }
        count += rows.len();
        result.push(rows);
    }
    Err(STALE)
}

// Reduced offline projections may omit these fields. Live GETs must
// establish the PR object and the account type of each approving user.
fn pull(body: Body) -> Result<Pull> {
    let pull: Pull = decode(body)?;
    if pull.id.is_none_or(|id| id == 0) {
        return Err(STALE);
    }
    Ok(pull)
}

fn reviews(body: Body) -> Result<(Vec<Review>, Option<usize>)> {
    let rows: Vec<Review> = decode(body)?;
    if rows
        .iter()
        .any(|r| r.state == "APPROVED" && r.user.kind.is_none())
    {
        return Err(STALE);
    }
    Ok((rows, None))
}

fn checks(body: Body) -> Result<(Vec<super::super::Run>, Option<usize>)> {
    let runs: RunList = decode(body)?;
    Ok((runs.check_runs, Some(runs.total_count)))
}

// A matching PR head cannot detect a dismissal or rerun. Revisit each
// projected page in order, including the empty sentinel, and drop it at once.
fn confirm<T: PartialEq>(
    first: &[Vec<T>],
    mut fetch: impl FnMut(usize) -> Result<(Vec<T>, Option<usize>)>,
) -> Result<()> {
    let count: usize = first.iter().map(Vec::len).sum();
    for (index, expected) in first.iter().enumerate() {
        let (rows, total) = fetch(index + 1)?;
        if &rows != expected || total.is_some_and(|n| n != count) {
            return Err(STALE);
        }
    }
    Ok(())
}

fn scan(mut a: Request<'_>, mut get: impl FnMut(&str) -> Result<Body>) -> Result<Report> {
    let (owner, name) = a.repository.split_once('/').ok_or(FAILED)?;
    if !component(owner)
        || !component(name)
        || a.owner_id == 0
        || !(1..=4096).contains(&a.bearer.len())
        || !a
            .bearer
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
    {
        return Err(FAILED);
    }
    let policy = Policy {
        required_github_checks: std::mem::take(&mut a.required_checks),
        ..Default::default()
    };
    validate(
        a.schema,
        &a.expected,
        a.bot_id,
        &a.authorized_approvers,
        &a.required_reviewers,
        &policy,
    )?;
    recheck(&a, &mut get)?;
    let path = format!("/pulls/{}", a.expected.number);
    let before = pull(get(&path)?)?;
    if a.expected
        .pull_id
        .is_some_and(|id| before.id != Some(id.get()))
    {
        return Err(STALE);
    }
    let review_path = |page| format!("{path}/reviews?per_page=100&page={page}");
    let check_path = |page| {
        format!(
            "/commits/{}/check-runs?filter=latest&per_page=100&page={page}",
            a.expected.head
        )
    };
    let review_pages = pages(|page| reviews(get(&review_path(page))?))?;
    let runs = pages(|page| checks(get(&check_path(page))?))?;
    confirm(&review_pages, |page| reviews(get(&review_path(page))?))?;
    confirm(&runs, |page| checks(get(&check_path(page))?))?;
    let check_runs: Vec<_> = runs.into_iter().flatten().collect();
    let after = pull(get(&path)?)?;
    recheck(&a, &mut get)?;
    let observed = Observed {
        scope: a.expected.clone(),
        before,
        after,
        review_pages,
        runs: RunList {
            total_count: check_runs.len(),
            check_runs,
        },
        complete: true,
    };
    check(Input {
        schema: a.schema,
        expected: a.expected,
        bot_id: a.bot_id,
        authorized_approvers: a.authorized_approvers,
        required_reviewers: a.required_reviewers,
        required_checks: policy.required_github_checks,
        approval: a.approval,
        observed,
    })
}

/// Read a supervisor-only private pipe. The credential is borrowed from a
/// zeroizing buffer and passed only to the fixed GitHub.com GET transport.
pub fn collect(reader: impl Read) -> Result<Report> {
    let mut data = Zeroizing::new(Vec::with_capacity(LIMIT as usize + 1));
    reader
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| FAILED)?;
    if data.len() as u64 > LIMIT {
        return Err(FAILED);
    }
    let a: Request<'_> = serde_json::from_slice(&data).map_err(|_| FAILED)?;
    let root = format!("https://api.github.com/repos/{}", a.repository);
    let bearer = a.bearer;
    let start = Instant::now();
    let mut remaining = 64 * 1024 * 1024usize;
    scan(a, |path| {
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
    use super::super::Status;
    use super::*;
    use serde_json::{Value, json};

    fn fixture() -> (Value, Value) {
        let mut a: Value =
            serde_json::from_str(include_str!("../../../../fixtures/github-lifecycle.json"))
                .unwrap();
        let snapshot = a.as_object_mut().unwrap().remove("observed").unwrap();
        a["bearer"] = json!("fixture");
        a["owner_id"] = json!(3);
        a["repository"] = json!("example/project");
        (a, snapshot)
    }

    fn replay(change: impl FnMut(usize, &mut Value)) -> Result<Report> {
        replay_width(40, change)
    }

    fn replay_width(width: usize, change: impl FnMut(usize, &mut Value)) -> Result<Report> {
        replay_request(width, None, change)
    }

    fn replay_request(
        width: usize,
        receipt: Option<u64>,
        mut change: impl FnMut(usize, &mut Value),
    ) -> Result<Report> {
        let (mut a, snapshot) = fixture();
        if let Some(id) = receipt {
            a["expected"]["pull_id"] = json!(id);
            a["approval"]["scope"]["pull_id"] = json!(id);
        }
        let expand = |value: Value| {
            value
                .to_string()
                .replace(&"a".repeat(40), &"a".repeat(width))
                .replace(&"b".repeat(40), &"b".repeat(width))
        };
        let data = expand(a);
        let snapshot: Value = serde_json::from_str(&expand(snapshot)).unwrap();
        let mut i = 0;
        let path = format!(
            "/commits/{}/check-runs?filter=latest&per_page=100&page=",
            "a".repeat(width)
        );
        let result = scan(serde_json::from_str(&data).unwrap(), |p| {
            i += 1;
            let mut row = match (i, p) {
                (1 | 14, "") => snapshot["before"]["head"]["repo"].clone(),
                (2 | 15, "/branches/main") => {
                    json!({"name":"main","commit":{"sha":"b".repeat(width)}})
                }
                (3 | 16, "/branches/renovo%2Ftest") => {
                    json!({"name":"renovo/test","commit":{"sha":"a".repeat(width)}})
                }
                (4, "/pulls/2") => snapshot["before"].clone(),
                (5 | 9, "/pulls/2/reviews?per_page=100&page=1") => {
                    snapshot["review_pages"][0].clone()
                }
                (6 | 10, "/pulls/2/reviews?per_page=100&page=2") => json!([]),
                (7 | 11, p) if p == format!("{path}1") => snapshot["runs"].clone(),
                (8 | 12, p) if p == format!("{path}2") => json!({"total_count":1,"check_runs":[]}),
                (13, "/pulls/2") => snapshot["after"].clone(),
                _ => panic!("unexpected request"),
            };
            change(i, &mut row);
            Ok(Zeroizing::new(row.to_string().into_bytes()))
        });
        if result.is_ok() {
            assert_eq!(i, 16);
        }
        result
    }

    #[test]
    fn stale_receipt_aborts_before_review_or_check_reads() {
        let (_, snapshot) = fixture();
        let id = snapshot["before"]["id"].as_u64().unwrap();
        assert_eq!(
            replay_request(40, Some(id), |_, _| {}).unwrap().status,
            Status::ChecksPassed
        );
        let result = replay_request(40, Some(id + 1), |step, _| assert!(step <= 4));
        assert_eq!(result.unwrap_err(), STALE);
    }

    #[test]
    fn full_width_head_drives_live_check_and_review_selection() {
        let report = replay_width(64, |_, _| {}).unwrap();
        assert_eq!(report.status, Status::ChecksPassed);
        let result = replay_width(64, |step, row| {
            if step == 16 {
                row["commit"]["sha"] = json!("a".repeat(40));
            }
        });
        assert_eq!(result.unwrap_err(), STALE);
    }

    #[test]
    fn exact_get_sequence_uses_only_the_trusted_target() {
        assert_eq!(replay(|_, _| {}).unwrap().status, Status::ChecksPassed);
        for i in [1, 2, 3, 14, 15, 16] {
            let result = replay(|step, row| {
                if step == i {
                    if i == 1 || i == 14 {
                        row["owner"]["id"] = json!(8);
                    } else {
                        row["commit"]["sha"] = json!("c".repeat(40));
                    }
                }
            });
            assert_eq!(result.unwrap_err(), STALE);
        }
        for (steps, path, expected) in [
            ([4, 4], "/user/id", Status::HoldChanged),
            ([5, 9], "/0/user/id", Status::HoldReviews),
            ([7, 11], "/check_runs/0/app/id", Status::HoldChecks),
            ([13, 13], "/head/repo/id", Status::HoldChanged),
        ] {
            assert_eq!(
                replay(|i, row| if steps.contains(&i) {
                    *row.pointer_mut(path).unwrap() = json!(66);
                })
                .unwrap()
                .status,
                expected
            );
        }
    }

    #[test]
    fn live_identity_and_approver_account_type_must_be_known() {
        for step in [4, 13] {
            let missing = replay(|i, row| {
                if i == step {
                    row.as_object_mut().unwrap().remove("id");
                }
            });
            assert_eq!(missing.unwrap_err(), STALE);
        }
        let moved = replay(|i, row| {
            if i == 13 {
                row["id"] = json!(88);
            }
        });
        assert_eq!(moved.unwrap().status, Status::HoldChanged);
        let missing = replay(|i, row| {
            if i == 5 {
                row[0]["user"].as_object_mut().unwrap().remove("type");
            }
        });
        assert_eq!(missing.unwrap_err(), STALE);
        let bot = replay(|i, row| {
            if matches!(i, 5 | 9) {
                row[0]["user"]["type"] = json!("Bot");
            }
        });
        assert_eq!(bot.unwrap().status, Status::HoldReviews);
    }

    #[test]
    fn second_pass_detects_dismissal_rerun_and_page_drift() {
        let (_, snapshot) = fixture();
        for (step, path, value) in [
            (9, "/0/state", json!("DISMISSED")),
            (9, "/0/id", json!(57)),
            (9, "/0/user/id", json!(12)),
            (9, "/0/user/type", json!("Bot")),
            (9, "/0/commit_id", json!("b".repeat(40))),
            (9, "", json!([])),
            (10, "", snapshot["review_pages"][0].clone()),
            (12, "", snapshot["runs"].clone()),
            (11, "/check_runs/0/id", json!(43)),
            (11, "/check_runs/0/status", json!("queued")),
            (11, "/check_runs/0/conclusion", json!("failure")),
            (11, "/check_runs/0/app/id", json!(10)),
            (11, "/check_runs/0/name", json!("other")),
            (11, "/check_runs/0/head_sha", json!("b".repeat(40))),
            (11, "/total_count", json!(2)),
            (12, "/total_count", json!(0)),
        ] {
            let result = replay(|i, row| {
                if i == step {
                    *row.pointer_mut(path).unwrap() = value.clone();
                }
            });
            assert_eq!(result.unwrap_err(), STALE);
        }
    }

    #[test]
    fn second_pass_ignores_unrelated_response_fields() {
        let result = replay(|i, row| match i {
            9 => row[0]["body"] = json!("updated comment"),
            11 => row["check_runs"][0]["details_url"] = json!("ignored"),
            _ => {}
        });
        assert_eq!(result.unwrap().status, Status::ChecksPassed);
    }

    #[test]
    fn unstable_or_truncated_pages_fail_closed() {
        let (_, snapshot) = fixture();
        for step in [6, 7, 8] {
            let result = replay(|i, row| {
                if i != step {
                    return;
                }
                if i == 6 {
                    *row = snapshot["review_pages"][0].clone();
                } else {
                    row["total_count"] = json!(2);
                }
            });
            assert_eq!(result.unwrap_err(), STALE);
        }
        assert!(pages(|_| Ok((vec![0; 101], None))).is_err());
        assert!(pages(|_| Ok((vec![0; 100], None))).is_err());
        assert!(pages(|_| Ok((vec![0; 100], Some(1001)))).is_err());
        assert!(pages(|_| Ok((Vec::<u8>::new(), Some(2)))).is_err());
        let full = pages(|p| Ok((vec![0; if p == 11 { 0 } else { 100 }], Some(1000)))).unwrap();
        assert_eq!(full.len(), 11);
        let mut seen = 0;
        confirm(&full, |page| {
            seen = page;
            Ok((full[page - 1].clone(), Some(1000)))
        })
        .unwrap();
        assert_eq!(seen, 11);
    }

    #[test]
    fn invalid_approval_policy_or_target_is_rejected_before_any_get() {
        for (key, val) in [
            ("repository", json!("example/project?query")),
            ("repository", json!("../project")),
            ("owner_id", json!(0)),
            ("bearer", json!("")),
            ("required_checks", json!([])),
        ] {
            let (mut a, _) = fixture();
            a[key] = val;
            let input = a.to_string();
            assert!(
                scan(serde_json::from_str(&input).unwrap(), |_| panic!(
                    "unexpected GET"
                ))
                .is_err()
            );
        }
        let (mut a, snapshot) = fixture();
        a["observed"] = snapshot;
        assert_eq!(collect(a.to_string().as_bytes()).unwrap_err(), FAILED);
        assert_eq!(collect(std::io::repeat(0)).unwrap_err(), FAILED);
    }
}
