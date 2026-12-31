//! Create or recover a draft for an independently staged, approved remote commit.
//! The one-request supervisor supplies the exact repository, base and commit.
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use zeroize::Zeroizing;

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedPull {
    id: std::num::NonZeroU64,
    number: std::num::NonZeroU64,
}

fn expected_pull<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<ExpectedPull>, D::Error> {
    crate::unique_json::object(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval<'a> {
    repository: &'a str,
    repository_id: u64,
    owner_id: u64,
    #[serde(default)]
    bot_id: u64,
    #[serde(default, deserialize_with = "expected_pull")]
    expected_pull: Option<ExpectedPull>,
    base: &'a str,
    revision: &'a str,
    tree: &'a str,
    commit: &'a str,
    bearer: &'a str,
}

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "GitHub publication failed";
const STALE: &str = "remote state differs from approval";
const MAX: usize = 1024 * 1024;

fn label(v: &str) -> bool {
    (1..=100).contains(&v.len())
        && !v.starts_with(['.', '-'])
        && !v.ends_with(['.'])
        && !v.contains("..")
        && !v.ends_with(".lock")
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

fn hash(v: &str) -> bool {
    matches!(v.len(), 40 | 64)
        && v.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        && v.bytes().any(|c| c != b'0')
}

// Serialize compact JSON into a quoted curl config value. Only quote and
// backslash need a second escape because serde already escaped controls.
// Finish validation before starting the authenticated process.
struct ConfigLine(Vec<u8>);

impl Write for ConfigLine {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        // Leave room for the closing quote even on a partial write.
        let room = 8 * MAX - 1 - self.0.len();
        if data.len() > room {
            return Err(std::io::Error::other(FAILED));
        }
        let mut start = 0;
        for (i, &byte) in data.iter().enumerate() {
            if matches!(byte, b'"' | b'\\') {
                if i - start + 2 > 8 * MAX - 1 - self.0.len() {
                    return Err(std::io::Error::other(FAILED));
                }
                self.0.extend_from_slice(&data[start..i]);
                self.0.extend_from_slice(&[b'\\', byte]);
                start = i + 1;
            } else if byte < 32 {
                return Err(std::io::Error::other(FAILED));
            }
        }
        if data.len() - start > 8 * MAX - 1 - self.0.len() {
            return Err(std::io::Error::other(FAILED));
        }
        self.0.extend_from_slice(&data[start..]);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn payload(value: Value) -> Result<String> {
    let mut line = ConfigLine(vec![b'"']);
    serde_json::to_writer(&mut line, &value).map_err(|_| FAILED)?;
    line.0.push(b'"');
    String::from_utf8(line.0).map_err(|_| FAILED)
}

fn matches_repository(a: &Approval<'_>, repo: &Value) -> bool {
    repo["id"].as_u64() == Some(a.repository_id)
        && repo["owner"]["id"].as_u64() == Some(a.owner_id)
        && repo["full_name"] == a.repository
        && repo["archived"] == false
        && repo["disabled"] == false
}

fn confirm_repository(a: &Approval<'_>) -> Result<()> {
    if !matches_repository(a, &send(a, "", None)?) {
        return Err(STALE);
    }
    Ok(())
}

fn request(a: &Approval<'_>, path: &str, body: Option<Value>) -> Result<Value> {
    if body.is_some() {
        confirm_repository(a)?;
    }
    send(a, path, body)
}

fn send(a: &Approval<'_>, path: &str, body: Option<Value>) -> Result<Value> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args([
            "--disable",
            "--silent",
            "--globoff",
            "--proto",
            "=https",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "5",
            "--max-time",
            "20",
            "--config",
            "-",
            "--header",
            "Accept: application/vnd.github+json",
            "--header",
            "Content-Type: application/json",
            "--write-out",
            "%{http_code}",
        ]);
    let payload = body.map(payload).transpose()?;
    let status = if payload.is_some() { b"201" } else { b"200" };
    let mut child = cmd
        .arg(format!(
            "https://api.github.com/repos/{}{path}",
            a.repository
        ))
        .spawn()
        .map_err(|_| FAILED)?;
    let mut out = Zeroizing::new(Vec::new());
    let result = (|| -> std::io::Result<()> {
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other(FAILED))?;
        writeln!(input, "header = \"Authorization: Bearer {}\"", a.bearer)?;
        if let Some(line) = payload {
            writeln!(input, "data-binary = {line}")?;
        }
        drop(input);
        child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other(FAILED))?
            .take((MAX + 4) as u64)
            .read_to_end(&mut out)?;
        Ok(())
    })();
    if result.is_err() || out.len() > MAX + 3 {
        let _ = child.kill();
    }
    if !child.wait().map_err(|_| FAILED)?.success() || result.is_err() || out.len() > MAX + 3 {
        return Err(FAILED);
    }
    response(path, out.strip_suffix(status).ok_or(FAILED)?)
}

// Ignore PR bodies, labels and reviewer profiles during deserialization.
// Derived struct readers also reject repeated decision fields.
#[derive(Deserialize, serde::Serialize)]
#[serde(transparent)]
struct Record<T>(
    #[serde(
        deserialize_with = "crate::unique_json::object",
        bound(deserialize = "T: Deserialize<'de>")
    )]
    T,
);

#[derive(Deserialize, serde::Serialize)]
struct Owner {
    id: u64,
}

#[derive(Deserialize, serde::Serialize)]
struct Repository {
    id: u64,
    full_name: String,
    owner: Record<Owner>,
    archived: bool,
    disabled: bool,
}

#[derive(Deserialize, serde::Serialize)]
struct Tip {
    sha: String,
    r#ref: String,
    user: Record<Owner>,
    repo: Record<Repository>,
}

#[derive(Deserialize, serde::Serialize)]
struct Pull {
    id: u64,
    number: u64,
    user: Record<Owner>,
    // Both timestamps are nullable but required. The list endpoint omits
    // the separate merged flag, which must be a boolean when provided.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    closed_at: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    merged_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    merged_by: Option<Record<Owner>>,
    #[serde(default)]
    merged: bool,
    state: String,
    draft: bool,
    head: Record<Tip>,
    base: Record<Tip>,
}

#[derive(Deserialize, serde::Serialize)]
struct ObjectId {
    sha: String,
}

#[derive(Deserialize, serde::Serialize)]
struct Commit {
    sha: String,
    tree: Record<ObjectId>,
    parents: Option<Vec<Record<ObjectId>>>,
}

#[derive(Deserialize, serde::Serialize)]
struct Target {
    r#type: String,
    sha: String,
}

#[derive(Deserialize, serde::Serialize)]
struct Reference {
    r#ref: String,
    object: Record<Target>,
}

fn response(path: &str, bytes: &[u8]) -> Result<Value> {
    fn project<T: serde::de::DeserializeOwned + serde::Serialize>(bytes: &[u8]) -> Result<Value> {
        let record: T = serde_json::from_slice(bytes).map_err(|_| FAILED)?;
        serde_json::to_value(record).map_err(|_| FAILED)
    }
    match path {
        "" => project::<Record<Repository>>(bytes),
        "/pulls" => project::<Record<Pull>>(bytes),
        _ if path.starts_with("/pulls?") => project::<Vec<Record<Pull>>>(bytes),
        "/git/trees" | "/git/commits" => project::<Record<ObjectId>>(bytes),
        _ if path.starts_with("/git/commits/") => project::<Record<Commit>>(bytes),
        _ if path.starts_with("/git/matching-refs/") => project::<Vec<Record<Reference>>>(bytes),
        "/git/refs" => project::<Record<Reference>>(bytes),
        _ if path.starts_with("/git/ref/") => project::<Record<Reference>>(bytes),
        _ => Err(FAILED),
    }
}

fn consistent_ids(revision: &str, tree: &str, commit: &str) -> bool {
    [revision, tree, commit]
        .into_iter()
        .all(|v| v.len() == revision.len() && hash(v))
}

fn validate(a: &Approval<'_>) -> Result<()> {
    let (owner, repo) = a.repository.split_once('/').ok_or(FAILED)?;
    if ![owner, repo, a.base].into_iter().all(label)
        || a.repository_id == 0
        || a.owner_id == 0
        || !consistent_ids(a.revision, a.tree, a.commit)
        || !(1..=4096).contains(&a.bearer.len())
        || !a
            .bearer
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    {
        return Err(FAILED);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Inspect,
    Draft,
}

// A repeated object ID can appear on multiple refs. Check the full
// association on every read and on the create-only response.
fn commit_ref(record: &Value, reference: &str, sha: &str) -> Result<()> {
    if record["ref"] == reference
        && record["object"]["type"] == "commit"
        && record["object"]["sha"] == sha
    {
        Ok(())
    } else {
        Err(STALE)
    }
}

fn check_refs(
    a: &Approval<'_>,
    head: &str,
    api: &mut impl FnMut(&str, Option<Value>) -> Result<Value>,
) -> Result<()> {
    for (name, sha) in [(head, a.commit), (a.base, a.revision)] {
        let current = api(&format!("/git/ref/heads/{name}"), None)?;
        commit_ref(&current, &format!("refs/heads/{name}"), sha)?;
    }
    Ok(())
}

// A repository-local number alone does not identify a GitHub pull request.
// Bind the global ID across both observations without expanding the CLI report.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ObservedPull {
    id: u64,
    number: u64,
    draft: bool,
}

fn checked_pull(a: &Approval<'_>, head: &str, pr: &Value) -> Result<ObservedPull> {
    if pr["state"] != "open"
        || pr["user"]["id"].as_u64() != Some(a.bot_id)
        || pr.get("closed_at") != Some(&Value::Null)
        || pr.get("merged_at") != Some(&Value::Null)
        || pr.get("merged_by").is_some_and(|value| !value.is_null())
        || pr.get("merged").is_some_and(|value| value != false)
        || pr["head"]["sha"] != a.commit
        || pr["base"]["sha"] != a.revision
        || pr["head"]["ref"] != head
        || pr["base"]["ref"] != a.base
        || ["head", "base"].iter().any(|side| {
            pr[side]["user"]["id"].as_u64() != Some(a.owner_id)
                || !matches_repository(a, &pr[side]["repo"])
        })
    {
        return Err(STALE);
    }
    Ok(ObservedPull {
        id: pr["id"].as_u64().filter(|n| *n > 0).ok_or(STALE)?,
        number: pr["number"].as_u64().filter(|n| *n > 0).ok_or(FAILED)?,
        draft: pr["draft"].as_bool().ok_or(STALE)?,
    })
}

fn find_pull(
    a: &Approval<'_>,
    head: &str,
    query: &str,
    api: &mut impl FnMut(&str, Option<Value>) -> Result<Value>,
) -> Result<Option<ObservedPull>> {
    let list = api(query, None)?;
    let found = match list.as_array().ok_or(FAILED)?.as_slice() {
        [] => None,
        [pr] => Some(checked_pull(a, head, pr)?),
        _ => return Err(STALE),
    };
    let end = api(&format!("{query}&page=2"), None)?;
    if !end.as_array().ok_or(FAILED)?.is_empty() {
        return Err(STALE);
    }
    Ok(found)
}

fn execute(
    mode: Mode,
    a: &Approval<'_>,
    mut api: impl FnMut(&str, Option<Value>) -> Result<Value>,
) -> Result<Value> {
    validate(a)?;
    if a.bot_id == 0 {
        return Err(FAILED);
    }
    let (owner, _) = a.repository.split_once('/').ok_or(FAILED)?;
    let head = format!("renovo/{}/{}", a.revision, a.tree);
    let meta = api(&format!("/git/commits/{}", a.commit), None)?;
    if meta["sha"] != a.commit
        || meta["tree"]["sha"] != a.tree
        || meta["parents"][0]["sha"] != a.revision
        || meta["parents"].as_array().map(Vec::len) != Some(1)
    {
        return Err(STALE);
    }
    // A retargeted PR still owns its staged head. Filtering by base
    // would hide it on a lost-response retry.
    let query = format!("/pulls?state=all&head={owner}:{head}&per_page=2");
    let first = find_pull(a, &head, &query, &mut api)?;
    if let Some(expected) = a.expected_pull {
        let observed = first.ok_or(STALE)?;
        if observed.id != expected.id.get() || observed.number != expected.number.get() {
            return Err(STALE);
        }
    }
    if mode == Mode::Draft && first.is_some_and(|pr| !pr.draft) {
        return Err(STALE);
    }
    check_refs(a, &head, &mut api)?;
    if first != find_pull(a, &head, &query, &mut api)? {
        return Err(STALE);
    }
    if mode == Mode::Inspect {
        let found = first.map(|pr| json!({"number":pr.number,"draft":pr.draft}));
        return Ok(json!({"pull_request":found,"head":a.commit,"base":a.revision}));
    }
    if let Some(pr) = first {
        return Ok(json!({"number":pr.number,"created":false}));
    }
    let body = json!({"title":"Update dependency manifests","head":head,"base":a.base,"draft":true,
        "maintainer_can_modify":false});
    let created = api("/pulls", Some(body))?;
    let observed = checked_pull(a, &head, &created)?;
    if !observed.draft {
        return Err(STALE);
    }
    check_refs(a, &head, &mut api)?;
    if find_pull(a, &head, &query, &mut api)? != Some(observed) {
        return Err(STALE);
    }
    Ok(json!({"number":observed.number,"created":true}))
}

/// Accept exactly one trusted approval over a private pipe. Never read repository JSON here.
pub fn draft(input: impl Read) -> Result<Value> {
    read_approval(input, true, |a| {
        execute(Mode::Draft, a, |path, body| request(a, path, body))
    })
}

/// Reconcile an interrupted draft request with a read-only credential.
pub fn status(input: impl Read) -> Result<Value> {
    read_approval(input, true, |a| {
        execute(Mode::Inspect, a, |path, body| {
            if body.is_some() {
                return Err(FAILED);
            }
            request(a, path, None)
        })
    })
}

fn local_stage_error(error: String) -> &'static str {
    if error == crate::workspace::PENDING_NODE_LOCK {
        crate::workspace::PENDING_NODE_LOCK
    } else {
        STALE
    }
}

/// Inspect the exact committed objects without credentials or network I/O.
pub fn check_stage(revision: &str, tree: &str, commit: &str) -> Result<Value> {
    if !consistent_ids(revision, tree, commit) {
        return Err(STALE);
    }
    let entries =
        crate::git::approved_entries(revision, tree, commit).map_err(local_stage_error)?;
    Ok(json!({"files":entries.len(),"tree":tree,"commit":commit,"revision":revision}))
}

pub fn stage(input: impl Read) -> Result<Value> {
    read_approval(input, false, |a| {
        let entries = crate::git::approved_entries(a.revision, a.tree, a.commit)
            .map_err(local_stage_error)?;
        stage_entries(a, entries, |path, body| request(a, path, body))
    })
}

fn stage_entries(
    a: &Approval<'_>,
    entries: Vec<Value>,
    mut api: impl FnMut(&str, Option<Value>) -> Result<Value>,
) -> Result<Value> {
    validate(a)?;
    let head = format!("heads/renovo/{}/{}", a.revision, a.tree);
    let reference = format!("refs/{head}");
    let base_path = format!("/git/ref/heads/{}", a.base);
    let base_ref = format!("refs/heads/{}", a.base);
    commit_ref(&api(&base_path, None)?, &base_ref, a.revision)?;
    let refs = api(&format!("/git/matching-refs/{head}"), None)?;
    let refs = refs.as_array().ok_or(FAILED)?;
    let (commit, created) = match refs.as_slice() {
        [r] if r["ref"] == reference && r["object"]["type"] == "commit" => {
            let id = r["object"]["sha"]
                .as_str()
                .filter(|v| v.len() == a.revision.len() && hash(v))
                .ok_or(STALE)?;
            (id.to_string(), false)
        }
        [] => {
            let parent = api(&format!("/git/commits/{}", a.revision), None)?;
            if parent["sha"] != a.revision {
                return Err(STALE);
            }
            let root = parent["tree"]["sha"]
                .as_str()
                .filter(|v| v.len() == a.revision.len() && hash(v))
                .ok_or(STALE)?;
            let mut proposal = json!({"base_tree":root});
            proposal["tree"] = Value::Array(entries);
            let tree = api("/git/trees", Some(proposal))?;
            if tree["sha"] != a.tree {
                return Err(STALE);
            }
            let commit = api(
                "/git/commits",
                Some(
                    json!({"message":"Update dependency manifests","tree":a.tree,"parents":[a.revision]}),
                ),
            )?;
            (
                commit["sha"]
                    .as_str()
                    .filter(|v| v.len() == a.revision.len() && hash(v))
                    .ok_or(FAILED)?
                    .to_string(),
                true,
            )
        }
        _ => return Err(STALE),
    };
    let meta = api(&format!("/git/commits/{commit}"), None)?;
    if meta["sha"] != commit
        || meta["tree"]["sha"] != a.tree
        || meta["parents"][0]["sha"] != a.revision
        || meta["parents"].as_array().map(Vec::len) != Some(1)
    {
        return Err(STALE);
    }
    commit_ref(&api(&base_path, None)?, &base_ref, a.revision)?;
    if created {
        let r = api("/git/refs", Some(json!({"ref":reference,"sha":commit})))?;
        commit_ref(&r, &reference, &commit)?;
    }
    let observed = api(&format!("/git/ref/{head}"), None)?;
    commit_ref(&observed, &reference, &commit)?;
    commit_ref(&api(&base_path, None)?, &base_ref, a.revision)?;
    Ok(json!({"commit":commit,"branch":head.trim_start_matches("heads/"),"created":created}))
}

fn read_approval(
    input: impl Read,
    require_author: bool,
    operation: impl FnOnce(&Approval<'_>) -> Result<Value>,
) -> Result<Value> {
    let mut data = Zeroizing::new(Vec::with_capacity(16385));
    input
        .take(16385)
        .read_to_end(&mut data)
        .map_err(|_| FAILED)?;
    if data.len() > 16384 {
        return Err(FAILED);
    }
    let a: Approval<'_> = crate::unique_json::from_object(&data).map_err(|_| FAILED)?;
    validate(&a)?;
    if (require_author && a.bot_id == 0) || (!require_author && a.expected_pull.is_some()) {
        return Err(FAILED);
    }
    confirm_repository(&a)?;
    let result = operation(&a)?;
    confirm_repository(&a)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    #[test]
    fn publication_decisions_require_named_records_at_every_level() {
        for (pin, valid) in [
            (json!({"id":101,"number":7}), true),
            (json!(null), false),
            (json!([101, 7]), false),
            (json!({"id":101}), false),
            (json!({"number":7}), false),
            (json!({"id":101,"number":0}), false),
            (json!({"id":0,"number":7}), false),
            (json!({"id":101,"number":7,"extra":1}), false),
        ] {
            let raw = json!({"repository":"org/app","repository_id":7,"owner_id":3,"bot_id":9,
                "base":"main","revision":"base","tree":"tree","commit":"commit","bearer":"unused","expected_pull":pin}).to_string();
            assert_eq!(
                crate::unique_json::from_object::<Approval<'_>>(raw.as_bytes()).is_ok(),
                valid
            );
        }
        for (path, value) in [
            ("", json!([7,"a/b",{"id":3},false,false])),
            (
                "",
                json!({"id":7,"full_name":"a/b","owner":[3],"archived":false,"disabled":false}),
            ),
            ("/git/trees", json!(["tree"])),
            ("/git/commits/tip", json!({"sha":"tip","tree":["tree"]})),
            (
                "/git/commits/tip",
                json!({"sha":"tip","tree":{"sha":"tree"},"parents":[["base"]]}),
            ),
            (
                "/git/refs",
                json!({"ref":"refs/heads/main","object":["commit","tip"]}),
            ),
            (
                "/git/matching-refs/heads/main",
                json!([["refs/heads/main",{"type":"commit","sha":"tip"}]]),
            ),
        ] {
            assert_eq!(response(path, value.to_string().as_bytes()), Err(FAILED));
        }
        let approval = br#"["org/app",7,3,9,"main","base","tree","commit","unused"]"#;
        assert!(crate::unique_json::from_object::<Approval<'_>>(approval).is_err());
    }

    #[test]
    fn remote_decisions_drop_display_data_and_reject_duplicate_identity() {
        let repo = json!({
            "id":7,"full_name":"a/b","owner":{"id":3},"archived":false,"disabled":false
        });
        let tip = json!({"ref":"main","sha":"abc","repo":repo,"user":{"id":3}});
        let pr = json!({
            "id":101,"number":1,"user":{"id":4},"state":"open","draft":true,"head":tip,"base":tip,
            "closed_at":null,"merged_at":null,"merged":false
        });
        for field in ["user", "merged_by"] {
            let mut positional = pr.clone();
            positional[field] = json!([4]);
            assert_eq!(
                response("/pulls", positional.to_string().as_bytes()),
                Err(FAILED)
            );
            assert_eq!(
                response(
                    "/pulls?state=all",
                    json!([positional]).to_string().as_bytes()
                ),
                Err(FAILED)
            );
        }
        let mut input = pr.clone();
        input.as_object_mut().unwrap().remove("merged");
        input["body"] = json!("x".repeat(65536));
        input["head"]["repo"]["owner"]["login"] = json!("ignored");
        let wire = input.to_string();
        assert_eq!(response("/pulls", wire.as_bytes()), Ok(pr.clone()));
        let mut detail = input.clone();
        detail["merged_by"] = Value::Null;
        detail["merge_commit_sha"] = json!("a".repeat(40));
        assert_eq!(
            response("/pulls", detail.to_string().as_bytes()),
            Ok(pr.clone())
        );
        detail["merged_by"] = json!({"id":9,"login":"ignored"});
        let projected = response("/pulls", detail.to_string().as_bytes()).unwrap();
        assert_eq!(projected["merged_by"], json!({"id":9}));
        let page = response("/pulls?state=all", json!([detail]).to_string().as_bytes()).unwrap();
        assert_eq!(page[0], projected);
        let list = format!("[{wire}]");
        assert_eq!(
            response("/pulls?state=all", list.as_bytes()),
            Ok(json!([pr]))
        );
        for field in ["closed_at", "merged_at"] {
            let mut missing = input.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert_eq!(
                response("/pulls", missing.to_string().as_bytes()),
                Err(FAILED)
            );
        }
        for side in ["head", "base"] {
            let mut missing = input.clone();
            missing[side].as_object_mut().unwrap().remove("user");
            assert_eq!(
                response("/pulls", missing.to_string().as_bytes()),
                Err(FAILED)
            );
        }
        input["merged"] = Value::Null;
        assert_eq!(
            response("/pulls", input.to_string().as_bytes()),
            Err(FAILED)
        );
        for invalid in [
            wire.replacen(r#""id":7"#, r#""id":9,"id":7"#, 1),
            wire.replacen(r#""id":101"#, r#""id":101,"id":101"#, 1),
            wire.replacen(r#""id":101,"#, "", 1),
            wire.replacen(r#""id":101"#, r#""id":null"#, 1),
        ] {
            assert_eq!(response("/pulls", invalid.as_bytes()), Err(FAILED));
            let page = format!("[{invalid}]");
            assert_eq!(response("/pulls?state=all", page.as_bytes()), Err(FAILED));
        }
    }

    #[test]
    fn git_projections_drop_tree_contents_and_reject_ambiguous_replies() {
        let response_body = br#"{"sha":"a","tree":[{"path":"ignored"}]}"#;
        assert_eq!(
            response("/git/trees", response_body),
            Ok(json!({"sha":"a"}))
        );
        let ambiguous = br#"{"sha":"a","sha":"b"}"#;
        assert_eq!(response("/git/commits", ambiguous), Err(FAILED));
        let parent = br#"{"sha":"a","tree":{"sha":"b"},"parents":[{"sha":"c","sha":"d"}]}"#;
        assert_eq!(response("/git/commits/a", parent), Err(FAILED));
        let tip = br#"{"ref":"r","object":{"type":"tag","type":"commit","sha":"a"}}"#;
        assert_eq!(response("/git/refs", tip), Err(FAILED));
        let list = br#"[{"ref":"r","ref":"other","object":{"type":"commit","sha":"a"}}]"#;
        assert_eq!(response("/git/matching-refs/r", list), Err(FAILED));
        assert_eq!(response("/unrecognized", response_body), Err(FAILED));
    }

    #[test]
    fn publication_body_matches_nested_json_with_an_encoded_size_cap() {
        let controls = (0u8..32).map(char::from).collect::<String>();
        for body in [
            json!({"tree":[{"path":"dir/é","content":controls},{"content":"\\\"\n¡日!"}]}),
            json!({"parents":["a","b"],"draft":true,"n":10,"more":null}),
        ] {
            let expected = serde_json::to_string(&body.to_string()).unwrap();
            assert_eq!(payload(body).unwrap(), expected);
        }
        // Two outer quotes plus two escaped inner quotes.
        assert_eq!(
            payload(Value::String("x".repeat(8 * MAX - 6)))
                .unwrap()
                .len(),
            8 * MAX
        );
        assert!(payload(Value::String("x".repeat(8 * MAX - 5))).is_err());
        assert!(payload(Value::String("\\".repeat(2 * MAX))).is_err());
    }

    use super::*;

    #[test]
    fn drafts_are_create_only_and_never_reopen_closed_work() {
        for width in [40, 64] {
            check_drafts_are_create_only_and_never_reopen_closed_work(width);
        }
    }
    fn check_drafts_are_create_only_and_never_reopen_closed_work(width: usize) {
        let revision = "a".repeat(width);
        let tree = "b".repeat(width);
        let commit = "c".repeat(width);
        let mut a = Approval {
            repository: "example/project",
            repository_id: 7,
            owner_id: 3,
            bot_id: 4,
            expected_pull: None,
            base: "main",
            revision: &revision,
            tree: &tree,
            commit: &commit,
            bearer: "synthetic",
        };
        let head = format!("renovo/{revision}/{tree}");
        let pr = json!({"id":101,"number":7,"user":{"id":4},"draft":true,"state":"open",
            "closed_at":null,"merged_at":null,
            "head":{"ref":head,"sha":commit,"user":{"id":3},"repo":{"full_name":a.repository,"id":7,"owner":{"id":3},"archived":false,"disabled":false}},
            "base":{"ref":"main","sha":revision,"user":{"id":3},"repo":{"full_name":a.repository,"id":7,"owner":{"id":3},"archived":false,"disabled":false}}});
        for scenario in [
            "new",
            "existing",
            "author",
            "merged",
            "closed_at",
            "merged_at",
            "merged_by",
            "merged_by_after_write",
            "changed_number",
            "changed_id",
            "zero_id",
            "changed_id_after_write",
            "head_owner",
            "base_owner",
            "wrong_owner_after_write",
            "closed_after_write",
            "missing_after_write",
            "terminal",
            "closed",
            "ready",
            "unknown_draft",
            "changed",
            "foreign",
            "transferred",
            "retargeted",
            "archived",
            "disabled",
            "recreated",
            "wrong_tree",
            "stale_after_write",
            "moved_after_write",
            "moved_existing",
            "unrelated_ref",
        ] {
            let mut writes = 0;
            let mut reads = 0;
            let result = execute(Mode::Draft, &a, |path, body| {
                if path.starts_with("/git/commits/") {
                    return Ok(
                        json!({"sha":commit,"tree":{"sha":if scenario=="wrong_tree" {"wrong"}else{&tree}},"parents":[{"sha":revision}]}),
                    );
                }
                if path.ends_with("&page=2") {
                    return Ok(if scenario == "terminal" && reads == 2 {
                        json!([pr])
                    } else {
                        json!([])
                    });
                }
                if path.starts_with("/pulls?") {
                    reads += 1;
                    assert!(!path.contains("&base="));
                    let mut saved = pr.clone();
                    match scenario {
                        "existing" | "moved_existing" => {}
                        "new" if writes > 0 => {}
                        "changed_id_after_write" if writes > 0 => saved["id"] = json!(102),
                        "changed_id" => saved["id"] = json!(reads),
                        "zero_id" => saved["id"] = json!(0),
                        "author" => saved["user"]["id"] = json!(9),
                        "head_owner" => saved["head"]["user"]["id"] = json!(a.bot_id),
                        "base_owner" => saved["base"]["user"]["id"] = json!(a.bot_id),
                        "closed_after_write" if writes > 0 => saved["closed_at"] = json!("present"),
                        "closed_at" => saved["closed_at"] = json!("present"),
                        "merged_at" => saved["merged_at"] = json!("present"),
                        "merged_by" => saved["merged_by"] = json!({"id":9}),
                        "merged_by_after_write" if writes > 0 => {
                            saved["merged_by"] = json!({"id":9})
                        }
                        "merged" => saved["merged"] = json!(true),
                        "changed_number" => saved["number"] = json!(reads),
                        "ready" => saved["draft"] = json!(false),
                        "archived" => saved["base"]["repo"]["archived"] = json!(true),
                        "disabled" => saved["head"]["repo"]["disabled"] = json!(true),
                        "retargeted" => saved["base"]["ref"] = json!("other"),
                        "unknown_draft" => saved["draft"] = Value::Null,
                        "closed" => saved["state"] = json!("closed"),
                        "transferred" => saved["base"]["repo"]["owner"]["id"] = json!(9),
                        "recreated" => saved["head"]["repo"]["id"] = json!(9),
                        "foreign" => saved["head"]["repo"]["full_name"] = json!("other/project"),
                        _ => return Ok(json!([])),
                    }
                    return Ok(json!([saved]));
                }
                if path.starts_with("/git/ref/heads/") {
                    let id = if matches!(scenario, "changed" | "moved_existing")
                        || (scenario == "moved_after_write" && writes > 0)
                    {
                        "wrong"
                    } else if path.ends_with("main") {
                        &revision
                    } else {
                        &commit
                    };
                    let name = if scenario == "unrelated_ref" {
                        "heads/other"
                    } else {
                        path.strip_prefix("/git/ref/").unwrap()
                    };
                    return Ok(
                        json!({"ref":format!("refs/{name}"),"object":{"sha":id,"type":"commit"}}),
                    );
                }
                assert_eq!(path, "/pulls");
                assert_eq!(body.unwrap()["draft"], true);
                writes += 1;
                let mut created = pr.clone();
                match scenario {
                    "stale_after_write" => created["head"]["sha"] = json!("wrong"),
                    "wrong_owner_after_write" => created["head"]["user"]["id"] = json!(a.bot_id),
                    _ => {}
                }
                Ok(created)
            });
            assert_eq!(
                writes,
                usize::from(matches!(
                    scenario,
                    "new"
                        | "stale_after_write"
                        | "moved_after_write"
                        | "missing_after_write"
                        | "changed_id_after_write"
                        | "wrong_owner_after_write"
                        | "closed_after_write"
                        | "merged_by_after_write"
                ))
            );
            if matches!(scenario, "new" | "existing") {
                assert_eq!(result, Ok(json!({"number":7,"created":scenario=="new"})));
            } else {
                assert_eq!(result, Err(STALE));
            }
        }
        for scenario in [
            "missing",
            "existing",
            "moved",
            "ambiguous",
            "closed",
            "changed_id",
            "merged_by",
        ] {
            let mut reads = 0;
            let result = execute(Mode::Inspect, &a, |path, body| {
                assert!(body.is_none());
                if path.starts_with("/git/commits/") {
                    return Ok(
                        json!({"sha":commit,"tree":{"sha":tree},"parents":[{"sha":revision}]}),
                    );
                }
                if path.ends_with("&page=2") {
                    return Ok(json!([]));
                }
                if path.starts_with("/pulls?") {
                    reads += 1;
                    return Ok(match scenario {
                        "changed_id" => {
                            let mut row = pr.clone();
                            row["id"] = json!(reads);
                            json!([row])
                        }
                        "missing" => json!([]),
                        "merged_by" => {
                            let mut row = pr.clone();
                            row["merged_by"] = json!({"id":9});
                            json!([row])
                        }
                        "ambiguous" => json!([pr, pr]),
                        "closed" => json!([{"state":"closed"}]),
                        _ => json!([pr]),
                    });
                }
                assert!(path.starts_with("/git/ref/heads/"));
                let id = if path.ends_with("main") && scenario != "moved" {
                    &revision
                } else {
                    &commit
                };
                Ok(
                    json!({"ref":format!("refs/{}", path.strip_prefix("/git/ref/").unwrap()), "object":{"sha":id,"type":"commit"}}),
                )
            });
            match scenario {
                "missing" => assert!(result.unwrap()["pull_request"].is_null()),
                "existing" => assert_eq!(
                    result.unwrap()["pull_request"],
                    json!({"number":7,"draft":true})
                ),
                _ => assert_eq!(result, Err(STALE)),
            }
        }
        for (id, number, present, matched) in [
            (101u64, 7u64, true, true),
            (102, 7, true, false),
            (101, 8, true, false),
            (101, 7, false, false),
        ] {
            a.expected_pull = Some(ExpectedPull {
                id: id.try_into().unwrap(),
                number: number.try_into().unwrap(),
            });
            for mode in [Mode::Draft, Mode::Inspect] {
                let result = execute(mode, &a, |path, body| {
                    assert!(body.is_none(), "a bound retry cannot create a replacement");
                    if path.starts_with("/git/commits/") {
                        return Ok(
                            json!({"sha":commit,"tree":{"sha":tree},"parents":[{"sha":revision}]}),
                        );
                    }
                    if path.starts_with("/pulls?") {
                        return Ok(if present && !path.ends_with("&page=2") {
                            json!([pr])
                        } else {
                            json!([])
                        });
                    }
                    let sha = if path.ends_with("main") {
                        &revision
                    } else {
                        &commit
                    };
                    Ok(
                        json!({"ref":format!("refs/{}", path.strip_prefix("/git/ref/").unwrap()), "object":{"sha":sha,"type":"commit"}}),
                    )
                });
                if matched {
                    assert!(result.is_ok());
                } else {
                    assert_eq!(result, Err(STALE));
                }
            }
        }
        a.expected_pull = None;
        a.bot_id = 0;
        assert_eq!(
            execute(Mode::Draft, &a, |_, _| panic!("unexpected network request")),
            Err(FAILED)
        );
        a.bot_id = 4;
        a.repository = "example/../project";
        assert_eq!(
            execute(Mode::Draft, &a, |_, _| panic!("unexpected network request")),
            Err(FAILED)
        );
    }
}

#[cfg(test)]
mod stage_tests {
    use super::*;

    #[test]
    fn lost_ref_acknowledgement_rechecks_existing_commit_and_both_tips_without_writing() {
        for width in [40, 64] {
            let base = "a".repeat(width);
            let tree = "b".repeat(width);
            let commit = "c".repeat(width);
            let local = "d".repeat(width);
            let approval = Approval {
                repository: "example/project",
                repository_id: 7,
                owner_id: 3,
                bot_id: 4,
                expected_pull: None,
                base: "main",
                revision: &base,
                tree: &tree,
                commit: &local,
                bearer: "synthetic",
            };
            let branch = format!("renovo/{base}/{tree}");
            let reference = format!("refs/heads/{branch}");
            let main = json!({"ref":"refs/heads/main","object":{"type":"commit","sha":base}});
            let tip = json!({"ref":reference,"object":{"type":"commit","sha":commit}});
            let meta = json!({"sha":commit,"tree":{"sha":tree},"parents":[{"sha":base}]});
            let entries = vec![json!({"path":"package.json","content":"{}"})];
            let mut writes = Vec::new();
            let lost = stage_entries(&approval, entries.clone(), |path, body| {
                if body.is_some() {
                    writes.push(path.to_owned());
                }
                match path {
                    "/git/ref/heads/main" => Ok(main.clone()),
                    "/git/trees" => Ok(json!({"sha":tree})),
                    "/git/commits" => Ok(json!({"sha":commit})),
                    "/git/refs" => {
                        assert_eq!(body, Some(json!({"ref":reference,"sha":commit})));
                        Err(FAILED)
                    }
                    _ if path == format!("/git/matching-refs/heads/{branch}") => Ok(json!([])),
                    _ if path == format!("/git/commits/{base}") => {
                        Ok(json!({"sha":base,"tree":{"sha":local}}))
                    }
                    _ if path == format!("/git/commits/{commit}") => Ok(meta.clone()),
                    _ => panic!("unexpected endpoint"),
                }
            });
            assert_eq!(lost, Err(FAILED));
            assert_eq!(writes, ["/git/trees", "/git/commits", "/git/refs"]);

            let reads = [
                ("/git/ref/heads/main".to_owned(), main.clone()),
                (format!("/git/matching-refs/heads/{branch}"), json!([tip])),
                (format!("/git/commits/{commit}"), meta),
                ("/git/ref/heads/main".to_owned(), main.clone()),
                (format!("/git/ref/heads/{branch}"), tip),
                ("/git/ref/heads/main".to_owned(), main),
            ];
            for drift in [
                Some((0, "/object/sha")),
                Some((2, "/parents/0/sha")),
                Some((2, "/tree/sha")),
                Some((3, "/object/sha")),
                Some((4, "/object/sha")),
                Some((5, "/object/sha")),
                None,
            ] {
                let mut steps = reads.clone();
                if let Some((index, field)) = drift {
                    *steps[index].1.pointer_mut(field).unwrap() = json!(local);
                }
                let mut steps = steps.into_iter();
                let result = stage_entries(&approval, entries.clone(), |path, body| {
                    assert!(body.is_none());
                    let (expected, response) = steps.next().unwrap();
                    assert_eq!(path, expected);
                    Ok(response)
                });
                if let Some((index, _)) = drift {
                    assert_eq!(result, Err(STALE));
                    assert_eq!(steps.len(), reads.len() - index - 1);
                } else {
                    assert_eq!(
                        result,
                        Ok(json!({"commit":commit,"branch":branch,"created":false}))
                    );
                    assert_eq!(steps.len(), 0);
                }
            }
        }
    }

    #[test]
    fn remote_ref_is_create_only_and_bound_to_the_approved_tree() {
        for width in [40, 64] {
            check_remote_ref_is_create_only_and_bound_to_the_approved_tree(width);
        }
    }
    fn check_remote_ref_is_create_only_and_bound_to_the_approved_tree(width: usize) {
        let base = "a".repeat(width);
        let tree = "b".repeat(width);
        let commit = "c".repeat(width);
        let local = "d".repeat(width);
        let reference = format!("refs/heads/renovo/{base}/{tree}");
        let approval = Approval {
            repository: "example/project",
            repository_id: 7,
            owner_id: 3,
            bot_id: 4,
            expected_pull: None,
            base: "main",
            revision: &base,
            tree: &tree,
            commit: &local,
            bearer: "synthetic",
        };
        let other = "e".repeat(104 - width);
        assert!(!consistent_ids(&base, &tree, &other));
        assert!(!consistent_ids(&base, &other, &local));
        assert!(!consistent_ids(&other, &tree, &local));
        for scenario in [
            "create",
            "recover",
            "drift",
            "moved",
            "diverged",
            "wrong_width",
            "wrong_base_ref",
            "wrong_created_type",
            "wrong_observed_ref",
            "wrong_final_base_type",
        ] {
            let mut posts = Vec::new();
            let mut checks = 0;
            let result = stage_entries(
                &approval,
                vec![json!({"path":"package.json","content":"{}"})],
                |path, body| {
                    if body.is_some() {
                        posts.push(path.to_owned());
                    }
                    let existing = json!({"ref":reference,"object":{"type":"commit","sha":commit}});
                    Ok(match path {
                        "/git/ref/heads/main" => {
                            checks += 1;
                            let name = if scenario == "wrong_base_ref" {
                                "refs/heads/other"
                            } else {
                                "refs/heads/main"
                            };
                            let kind = if scenario == "wrong_final_base_type" && checks == 3 {
                                "tag"
                            } else {
                                "commit"
                            };
                            let sha = if scenario == "moved" && checks > 1 {
                                &commit
                            } else {
                                &base
                            };
                            json!({"ref":name,"object":{"type":kind,"sha":sha}})
                        }
                        "/git/trees" => {
                            assert_eq!(body.unwrap()["tree"][0]["path"], "package.json");
                            json!({"sha":if scenario=="drift"{&base}else{&tree}})
                        }
                        "/git/commits" => json!({"sha":commit}),
                        "/git/refs" => {
                            assert_eq!(body.unwrap()["ref"], reference);
                            if scenario == "wrong_created_type" {
                                json!({"ref":reference,"object":{"type":"tag","sha":commit}})
                            } else {
                                existing
                            }
                        }
                        _ if path.starts_with("/git/matching-refs/") => {
                            if matches!(scenario, "recover" | "diverged") {
                                json!([existing])
                            } else {
                                json!([])
                            }
                        }
                        _ if path.starts_with("/git/ref/heads/renovo/") => {
                            if scenario == "wrong_observed_ref" {
                                json!({"ref":"refs/heads/other","object":{"type":"commit","sha":commit}})
                            } else {
                                existing
                            }
                        }
                        _ if path == format!("/git/commits/{base}") => {
                            json!({"sha":base,"tree":{"sha":if scenario=="wrong_width"{&other}else{&local}}})
                        }
                        _ if path == format!("/git/commits/{commit}") => {
                            json!({"sha":commit,"tree":{"sha":if scenario=="diverged"{&local}else{&tree}},"parents":[{"sha":base}]})
                        }
                        _ => panic!("unexpected endpoint"),
                    })
                },
            );
            if matches!(scenario, "create" | "recover") {
                assert_eq!(result.unwrap()["commit"], commit);
            } else {
                assert_eq!(result, Err(STALE));
            }
            if matches!(
                scenario,
                "create" | "wrong_created_type" | "wrong_observed_ref" | "wrong_final_base_type"
            ) {
                assert_eq!(posts, ["/git/trees", "/git/commits", "/git/refs"])
            } else {
                assert!(!posts.iter().any(|p| p == "/git/refs"))
            }
            if scenario == "recover" {
                assert!(posts.is_empty())
            }
        }
    }
}
