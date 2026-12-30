//! Inspect one pre-approved pair of branches on GitLab.com using only GET.
mod rehearsal;
pub use rehearsal::replay;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
use std::num::NonZeroU64;
use std::time::{Duration, Instant};
use url::Url;
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "GitLab inspection failed";
const STALE: &str = "GitLab remote state differs from approval";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval<'a> {
    project_id: u64,
    repository: &'a str,
    base: &'a str,
    revision: &'a str,
    tree: &'a str,
    commit: &'a str,
    bearer: &'a str,
    #[serde(default)]
    expectation: Expectation,
}

#[derive(Default, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum Expectation {
    #[default]
    #[serde(skip_deserializing)]
    Observe,
    Absent {},
    Existing {
        id: NonZeroU64,
        iid: NonZeroU64,
        author_id: NonZeroU64,
        draft: bool,
    },
}

impl Expectation {
    fn accepts(&self, observed: Option<&MergeRequest>) -> bool {
        match *self {
            Self::Observe => true,
            Self::Absent {} => observed.is_none(),
            Self::Existing {
                id,
                iid,
                author_id,
                draft,
            } => observed.is_some_and(|row| {
                row.id == id.get()
                    && row.iid == iid.get()
                    && row.author.id == author_id.get()
                    && row.draft == draft
            }),
        }
    }
}

#[derive(Deserialize)]
struct Project {
    id: u64,
    path_with_namespace: String,
    archived: bool,
}
#[derive(Deserialize, PartialEq, Eq)]
struct Author {
    id: u64,
}
#[derive(Deserialize, PartialEq, Eq)]
struct MergeRequest {
    id: u64,
    iid: u64,
    #[serde(deserialize_with = "crate::unique_json::object")]
    author: Author,
    state: String,
    draft: bool,
    // A missing timestamp is incomplete evidence, not an explicit null.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    merged_at: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    closed_at: Option<String>,
    closed_by: Option<Author>,
    merge_commit_sha: Option<String>,
    detailed_merge_status: Option<String>,
    #[serde(default)]
    rebase_in_progress: bool,
    source_project_id: u64,
    target_project_id: u64,
    project_id: u64,
    source_branch: String,
    target_branch: String,
    sha: String,
}
#[derive(Deserialize)]
struct Branch {
    name: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    commit: Commit,
}
#[derive(Deserialize)]
struct Commit {
    id: String,
    parent_ids: Vec<String>,
}

pub(crate) fn path_safe(name: &str) -> bool {
    name.len() <= 512
        && name.split('/').all(|part| {
            (1..=100).contains(&part.len())
                && !part.starts_with(['.', '-'])
                && !part.ends_with('.')
                && !part.ends_with(".lock")
                && !part.contains("..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

// These states concern the existence or stability of the MR and its diff.
// CI, review and mergeability checks are separate from branch identity.
pub(crate) fn stable_source(status: Option<&str>, rebasing: bool) -> bool {
    !rebasing && !matches!(status, Some("commits_status" | "not_open" | "preparing"))
}

fn hash(v: &str) -> bool {
    v.len() == 40
        && v.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && v.bytes().any(|b| b != b'0')
}

fn inspect(
    a: &Approval<'_>,
    mut get: impl FnMut(&str) -> Result<Zeroizing<Vec<u8>>>,
) -> Result<Value> {
    let head = format!("renovo/{}/{}", a.revision, a.tree);
    if a.project_id == 0
        || !a.repository.contains('/')
        || !path_safe(a.repository)
        || !path_safe(a.base)
        || a.base == head
        || ![a.revision, a.tree, a.commit].into_iter().all(hash)
        || a.commit == a.revision
        || !(1..=4096).contains(&a.bearer.len())
        || !a
            .bearer
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._~+/=".contains(&c))
    {
        return Err(FAILED);
    }
    let first = observe(a, &head, &mut get)?;
    if first != observe(a, &head, &mut get)? {
        return Err(STALE);
    }
    let mr = first.map(|mr| json!({"iid":mr.iid,"draft":mr.draft}));
    Ok(json!({"merge_request":mr,"head":a.commit,"base":a.revision}))
}

// A single matching merge request is the only reusable identity. Do not
// construct a list of remote records when the server ignores per_page.
fn candidate(body: &[u8]) -> Result<Option<MergeRequest>> {
    use serde::de::{Deserializer, IgnoredAny, SeqAccess, Visitor};

    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Row(#[serde(deserialize_with = "crate::unique_json::object")] MergeRequest);
    struct Page;
    impl<'de> Visitor<'de> for Page {
        type Value = Result<Option<MergeRequest>>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a merge request list")
        }

        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut rows: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let Some(Row(first)) = rows.next_element()? else {
                return Ok(Ok(None));
            };
            if rows.next_element::<IgnoredAny>()?.is_none() {
                return Ok(Ok(Some(first)));
            }
            while rows.next_element::<IgnoredAny>()?.is_some() {}
            Ok(Err(STALE))
        }
    }

    let mut decoder = serde_json::Deserializer::from_slice(body);
    let observed = decoder.deserialize_seq(Page).map_err(|_| FAILED)?;
    decoder.end().map_err(|_| FAILED)?;
    observed
}

fn observe(
    a: &Approval<'_>,
    head: &str,
    get: &mut impl FnMut(&str) -> Result<Zeroizing<Vec<u8>>>,
) -> Result<Option<MergeRequest>> {
    let project: Project =
        crate::unique_json::from_object(&get(&a.repository.replace('/', "%2F"))?)
            .map_err(|_| FAILED)?;
    let id = project.id;
    if project.archived || id != a.project_id || project.path_with_namespace != a.repository {
        return Err(STALE);
    }
    // Search the staged source across all targets. Filtering by the approved
    // base would make a retargeted MR look absent on a publication retry.
    let query = format!(
        "{id}/merge_requests?state=all&scope=all&source_branch={}&per_page=2",
        head.replace('/', "%2F")
    );
    let mr = candidate(&get(&query)?)?;
    if !a.expectation.accepts(mr.as_ref()) {
        return Err(STALE);
    }
    if let Some(row) = &mr
        && (row.id == 0
            || row.iid == 0
            || row.author.id == 0
            || row.project_id != id
            || row.source_project_id != id
            || row.target_project_id != id
            || row.state != "opened"
            || row.closed_at.is_some()
            || row.merged_at.is_some()
            || row.closed_by.is_some()
            || row.merge_commit_sha.is_some()
            || !stable_source(row.detailed_merge_status.as_deref(), row.rebase_in_progress)
            || row.source_branch != head
            || row.target_branch != a.base
            || row.sha != a.commit)
    {
        return Err(STALE);
    }
    let end: Vec<serde::de::IgnoredAny> =
        serde_json::from_slice(&get(&format!("{query}&page=2"))?).map_err(|_| FAILED)?;
    if !end.is_empty() {
        return Err(STALE);
    }
    for (branch, sha) in [(head, a.commit), (a.base, a.revision)] {
        let query = format!("{id}/repository/branches/{}", branch.replace('/', "%2F"));
        let current: Branch = crate::unique_json::from_object(&get(&query)?).map_err(|_| FAILED)?;
        if current.name != branch
            || current.commit.id != sha
            || (branch == head && current.commit.parent_ids.as_slice() != [a.revision])
        {
            return Err(STALE);
        }
    }
    Ok(mr)
}

/// Read one supervisor-owned approval. Never pass repository configuration here.
pub fn status(input: impl Read) -> Result<Value> {
    const LIMIT: usize = 16384;
    let mut data = Zeroizing::new(Vec::with_capacity(LIMIT + 1));
    input
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| FAILED)?;
    if data.len() > LIMIT {
        return Err(FAILED);
    }
    let a: Approval<'_> = crate::unique_json::from_object(&data).map_err(|_| FAILED)?;
    let start = Instant::now();
    let mut remaining = 64 * 1024 * 1024usize;
    inspect(&a, |path| {
        if start.elapsed() >= Duration::from_secs(90) {
            return Err(STALE);
        }
        let url = Url::parse(&format!("https://gitlab.com/api/v4/projects/{path}"))
            .map_err(|_| FAILED)?;
        let bytes = crate::isolation::gitlab_get(&url, a.bearer).map_err(|_| FAILED)?;
        remaining = remaining.checked_sub(bytes.len()).ok_or(STALE)?;
        Ok(bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn approval() -> Approval<'static> {
        Approval {
            project_id: 7,
            repository: "example/nested/project",
            base: "release/main",
            revision: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            tree: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            commit: "cccccccccccccccccccccccccccccccccccccccc",
            bearer: "fixture",
            expectation: Expectation::Observe,
        }
    }
    fn pages() -> [Value; 4] {
        let a = approval();
        let branch = format!("renovo/{}/{}", a.revision, a.tree);
        [
            json!({"id":7,"path_with_namespace":a.repository,"archived":false}),
            json!([{"id":121,"iid":42,"author":{"id":6},"state":"opened","merged_at":null,"closed_at":null,"draft":true,"project_id":7,"source_project_id":7,"target_project_id":7,"source_branch":branch,"target_branch":a.base,"sha":a.commit,"description":"private"}]),
            json!({"name":branch,"commit":{"id":a.commit,"parent_ids":[a.revision]}}),
            json!({"name":a.base,"commit":{"id":a.revision,"parent_ids":[]}}),
        ]
    }
    fn simulate(pages: [Value; 4]) -> Result<Value> {
        repeat(pages, |_, _| {})
    }
    fn repeat(pages: [Value; 4], change: impl FnMut(usize, &mut Value)) -> Result<Value> {
        simulate_with(approval(), pages, change)
    }
    fn simulate_with(
        a: Approval<'_>,
        pages: [Value; 4],
        mut change: impl FnMut(usize, &mut Value),
    ) -> Result<Value> {
        let branch = format!("renovo%2F{}%2F{}", a.revision, a.tree);
        let id = a.project_id;
        let paths = [
            "example%2Fnested%2Fproject".to_string(),
            format!("{id}/merge_requests?state=all&scope=all&source_branch={branch}&per_page=2"),
            format!("{id}/repository/branches/{branch}"),
            format!("{id}/repository/branches/release%2Fmain"),
        ];
        let mut count = 0;
        let value = inspect(&a, |path| {
            let index = count % 5;
            count += 1;
            let mut page = if index == 2 {
                assert_eq!(path, format!("{}&page=2", paths[1]));
                json!([])
            } else {
                let slot = if index < 2 { index } else { index - 1 };
                assert_eq!(path, paths[slot]);
                pages[slot].clone()
            };
            change(count, &mut page);
            Ok(Zeroizing::new(page.to_string().into_bytes()))
        })?;
        assert_eq!(count, 10);
        Ok(value)
    }

    #[test]
    fn positional_records_and_overfull_lists_are_not_authoritative() {
        let mut project = pages();
        project[0] = json!([7, approval().repository, false]);
        assert_eq!(simulate(project), Err(FAILED));
        let mut author = pages();
        author[1][0]["author"] = json!([6]);
        assert_eq!(simulate(author), Err(FAILED));
        let mut tip = pages();
        tip[2]["commit"] = json!([approval().commit, [approval().revision]]);
        assert_eq!(simulate(tip), Err(FAILED));
        let first = pages()[1][0].clone();
        let excess = serde_json::to_vec(&vec![first; 128]).unwrap();
        assert!(matches!(candidate(&excess), Err(STALE)));
        for raw in ["[] []", "[[]]", "{}", "[null]"] {
            assert!(matches!(candidate(raw.as_bytes()), Err(FAILED)));
        }
    }

    #[test]
    fn returns_only_approved_identity_and_draft_status() {
        let a = approval();
        let mut pages = pages();
        for draft in [true, false] {
            pages[1][0]["draft"] = json!(draft);
            assert_eq!(
                simulate(pages.clone()),
                Ok(
                    json!({"merge_request":{"iid":42,"draft":draft},"head":a.commit,"base":a.revision})
                )
            );
        }
        pages[1] = json!([]);
        assert_eq!(
            simulate(pages.clone()),
            Ok(json!({"merge_request":null,"head":a.commit,"base":a.revision}))
        );
        pages[3]["commit"]["id"] = json!(a.commit);
        assert_eq!(simulate(pages), Err(STALE));
    }

    #[test]
    fn repeated_observation_rejects_drift_and_nonempty_terminal_pages() {
        for (step, path, value) in [
            (3, "", json!([{}])),
            (6, "/id", json!(9)),
            (7, "", json!([])),
            (7, "/0/id", json!(122)),
            (7, "/0/iid", json!(44)),
            (7, "/0/author/id", json!(8)),
            (7, "/0/draft", json!(false)),
            (8, "", json!([{}])),
            (9, "/commit/id", json!(approval().tree)),
            (10, "/commit/id", json!(approval().tree)),
        ] {
            let result = repeat(pages(), |i, page| {
                if i == step {
                    *page.pointer_mut(path).unwrap() = value.clone();
                }
            });
            assert_eq!(result, Err(STALE));
        }
        let description = repeat(pages(), |i, page| {
            if i == 7 {
                page[0]["description"] = json!("edited");
            }
        });
        assert_eq!(description, simulate(pages()));
        let mut empty = pages();
        empty[1] = json!([]);
        let appeared = repeat(empty, |i, page| {
            if i == 7 {
                *page = pages()[1].clone();
            }
        });
        assert_eq!(appeared, Err(STALE));
    }

    #[test]
    fn a_retargeted_request_never_looks_absent_or_reusable() {
        for step in [2, 7] {
            let result = repeat(pages(), |i, page| {
                if i == step {
                    page[0]["target_branch"] = json!("release/other");
                }
            });
            assert_eq!(result, Err(STALE));
        }
        let mut data = pages();
        let mut other = data[1][0].clone();
        other["target_branch"] = json!("release/other");
        data[1].as_array_mut().unwrap().push(other);
        assert_eq!(simulate(data), Err(STALE));
    }

    #[test]
    fn ledger_preconditions_hold_on_disappearance_replacement_or_promotion() {
        let check = |expectation, data| {
            let mut a = approval();
            a.expectation = expectation;
            simulate_with(a, data, |_, _| {})
        };
        let expected = || {
            serde_json::from_value(json!({
                "mode":"existing","id":121,"iid":42,"author_id":6,"draft":true
            }))
            .unwrap()
        };
        assert_eq!(check(expected(), pages()), simulate(pages()));
        assert_eq!(check(Expectation::Absent {}, pages()), Err(STALE));
        let mut empty = pages();
        empty[1] = json!([]);
        assert_eq!(check(expected(), empty.clone()), Err(STALE));
        let absent = serde_json::from_value(json!({"mode":"absent"})).unwrap();
        assert_eq!(check(absent, empty.clone()), simulate(empty));
        for (path, value) in [
            ("/0/id", json!(222)),
            ("/0/iid", json!(44)),
            ("/0/author/id", json!(8)),
            ("/0/draft", json!(false)),
        ] {
            let mut data = pages();
            *data[1].pointer_mut(path).unwrap() = value;
            assert_eq!(check(expected(), data), Err(STALE));
        }
    }

    #[test]
    fn invalid_ledger_identity_never_starts_a_read() {
        let a = approval();
        let mut request = json!({
            "project_id":a.project_id,"repository":a.repository,"base":a.base,
            "revision":a.revision,"tree":a.tree,"commit":a.commit,"bearer":a.bearer
        });
        for invalid in [
            Value::Null,
            json!({}),
            json!({"mode":"existing","id":121}),
            json!({"mode":"existing","id":121,"iid":42,"author_id":0,"draft":true}),
            json!({"mode":"absent","iid":42}),
            json!({"mode":"observe"}),
        ] {
            request["expectation"] = invalid;
            let bytes = request.to_string();
            assert!(serde_json::from_str::<Approval<'_>>(&bytes).is_err());
        }
    }

    #[test]
    fn foreign_ambiguous_closed_and_stale_states_are_held() {
        for (page, pointer, value) in [
            (0, "/path_with_namespace", json!("other/nested/project")),
            (0, "/id", json!(8)),
            (1, "/0/project_id", json!(8)),
            (1, "/0/source_project_id", json!(8)),
            (1, "/0/target_project_id", json!(8)),
            (1, "/0/sha", json!(approval().revision)),
            (1, "/0/id", json!(0)),
            (1, "/0/iid", json!(0)),
            (1, "/0/author/id", json!(0)),
            (1, "/0/state", json!("closed")),
            (1, "/0/state", json!("merged")),
            (1, "/0/source_branch", json!("other")),
            (1, "/0/target_branch", json!("other")),
            (
                2,
                "/commit/parent_ids",
                json!([approval().revision, approval().tree]),
            ),
            (2, "/commit/id", json!(approval().tree)),
            (3, "/name", json!("other")),
            (3, "/commit/id", json!(approval().tree)),
        ] {
            let mut pages = pages();
            *pages[page].pointer_mut(pointer).unwrap() = value;
            assert_eq!(simulate(pages), Err(STALE), "{pointer}");
        }
        let mut pages = pages();
        pages[1] = json!([pages[1][0], pages[1][0]]);
        assert_eq!(simulate(pages), Err(STALE));
    }

    #[test]
    fn both_reads_require_explicit_terminal_timestamps() {
        for step in [2, 7] {
            for field in ["merged_at", "closed_at"] {
                let result = repeat(pages(), |i, page| {
                    if i == step {
                        assert_eq!(
                            page[0].as_object_mut().unwrap().remove(field),
                            Some(Value::Null)
                        );
                    }
                });
                assert_eq!(result, Err(FAILED));
            }
        }
    }

    #[test]
    fn archived_project_and_terminal_metadata_do_not_look_open() {
        let mut archived = pages();
        archived[0]["archived"] = json!(true);
        assert_eq!(simulate(archived), Err(STALE));
        for key in ["merged_at", "closed_at"] {
            let mut data = pages();
            data[1][0][key] = json!("present");
            assert_eq!(simulate(data), Err(STALE));
        }
    }

    #[test]
    fn source_transitions_block_a_retry_without_conflating_ci_or_auto_merge() {
        for (field, value) in [
            ("closed_by", json!({"id":6})),
            ("merge_commit_sha", json!(approval().commit)),
            ("rebase_in_progress", json!(true)),
            ("detailed_merge_status", json!("commits_status")),
            ("detailed_merge_status", json!("not_open")),
            ("detailed_merge_status", json!("preparing")),
        ] {
            // Matching incomplete responses on both passes must also fail.
            let mut data = pages();
            data[1][0][field] = value;
            assert_eq!(simulate(data), Err(STALE), "{field}");
        }
        let mut data = pages();
        data[1][0]["merge_user"] = json!({"id":6});
        data[1][0]["rebase_in_progress"] = json!(false);
        data[1][0]["detailed_merge_status"] = json!("ci_still_running");
        assert_eq!(simulate(data), simulate(pages()));
    }

    #[test]
    fn absent_request_still_requires_both_branches_on_both_passes() {
        for step in [4, 5, 9, 10] {
            let mut a = approval();
            a.expectation = Expectation::Absent {};
            let mut data = pages();
            data[1] = json!([]);
            let result = simulate_with(a, data, |index, page| {
                if index == step {
                    *page = json!({"message":"404 Branch Not Found"});
                }
            });
            assert_eq!(result, Err(FAILED));
        }
    }

    #[test]
    fn mandatory_project_id_binds_the_first_response() {
        let a = approval();
        let mut request = json!({"repository":a.repository,"base":a.base,"revision":a.revision,"tree":a.tree,"commit":a.commit,"bearer":a.bearer});
        assert_eq!(status(request.to_string().as_bytes()), Err(FAILED));
        request["project_id"] = json!(8);
        let encoded = request.to_string();
        let input: Approval<'_> = serde_json::from_str(&encoded).unwrap();
        let mut calls = 0;
        let result = inspect(&input, |_| {
            calls += 1;
            Ok(Zeroizing::new(pages()[0].to_string().into_bytes()))
        });
        assert_eq!(result, Err(STALE));
        assert_eq!(calls, 1);
    }

    #[test]
    fn incomplete_remote_reads_never_become_absence() {
        for index in 0..4 {
            let mut pages = pages();
            pages[index] = Value::Null;
            assert_eq!(simulate(pages), Err(FAILED));
        }
        let mut unknown = pages();
        unknown[0].as_object_mut().unwrap().remove("archived");
        assert_eq!(simulate(unknown), Err(FAILED));
        for field in ["source_project_id", "author", "id"] {
            let mut data = pages();
            data[1][0].as_object_mut().unwrap().remove(field);
            assert_eq!(simulate(data), Err(FAILED));
        }
        assert_eq!(inspect(&approval(), |_| Err(FAILED)), Err(FAILED));
    }

    #[test]
    fn rejects_invalid_input_before_transport() {
        for name in [
            "project",
            "org/../project",
            "org/foo%2Fbar",
            "org//repo",
            "org/repo?x",
            "org/repo#frag",
        ] {
            let mut a = approval();
            a.repository = name;
            assert_eq!(inspect(&a, |_| panic!("unexpected transport")), Err(FAILED));
        }
        let mut a = approval();
        a.project_id = 0;
        assert_eq!(inspect(&a, |_| panic!("unexpected transport")), Err(FAILED));
        let mut a = approval();
        a.bearer = "test\n";
        assert_eq!(inspect(&a, |_| panic!("unexpected transport")), Err(FAILED));
        assert_eq!(status(&[b' '; 16385][..]), Err(FAILED));
        assert_eq!(
            status(br#"{"bearer":"private","host":"example.invalid"}"#.as_slice()),
            Err(FAILED)
        );
        for uri in [
            "https://gitlab.com.example.invalid/api/v4/projects/7",
            "https://gitlab.com/api/v4/users/7",
            "http://gitlab.com/api/v4/projects/7",
        ] {
            assert_eq!(
                crate::isolation::gitlab_get(&Url::parse(uri).unwrap(), "fixture"),
                Err(crate::isolation::Denied::OutsideJob)
            );
        }
    }
}
