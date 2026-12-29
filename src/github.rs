//! Create or recover a draft for an independently staged, approved remote commit.
//! The one-request supervisor supplies the exact repository, base and commit.
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval<'a> {
    repository: &'a str,
    base: &'a str,
    revision: &'a str,
    tree: &'a str,
    commit: &'a str,
    bearer: &'a str,
}

type Result<T> = std::result::Result<T, &'static str>;
const FAILED: &str = "draft publication failed";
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
    v.len() == 40
        && v.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        && v.bytes().any(|c| c != b'0')
}

fn request(a: &Approval<'_>, path: &str, body: Option<Value>) -> Result<Value> {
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
            "--header",
            "@-",
            "--header",
            "Accept: application/vnd.github+json",
            "--header",
            "Content-Type: application/json",
            "--write-out",
            "%{http_code}",
        ]);
    let status = if let Some(data) = body {
        cmd.arg("--data-binary").arg(data.to_string());
        b"201"
    } else {
        b"200"
    };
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
        writeln!(input, "Authorization: Bearer {}", a.bearer)?;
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
    serde_json::from_slice(out.strip_suffix(status).ok_or(FAILED)?).map_err(|_| FAILED)
}

fn execute(
    a: &Approval<'_>,
    mut api: impl FnMut(&str, Option<Value>) -> Result<Value>,
) -> Result<Value> {
    let (owner, repo) = a.repository.split_once('/').ok_or(FAILED)?;
    if ![owner, repo, a.base].into_iter().all(label)
        || ![a.revision, a.tree, a.commit].into_iter().all(hash)
        || !(1..=4096).contains(&a.bearer.len())
        || !a
            .bearer
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    {
        return Err(FAILED);
    }
    let head = format!("renovo/{}/{}", a.revision, a.tree);
    let check = |pr: &Value| -> Result<u64> {
        if pr["state"] != "open"
            || pr["head"]["sha"] != a.commit
            || pr["base"]["sha"] != a.revision
            || pr["head"]["ref"] != head
            || pr["base"]["ref"] != a.base
            || ["head", "base"]
                .iter()
                .any(|side| pr[side]["repo"]["full_name"] != a.repository)
        {
            return Err(STALE);
        }
        pr["number"].as_u64().filter(|n| *n > 0).ok_or(FAILED)
    };
    let meta = api(&format!("/git/commits/{}", a.commit), None)?;
    if meta["sha"] != a.commit
        || meta["tree"]["sha"] != a.tree
        || meta["parents"][0]["sha"] != a.revision
        || meta["parents"].as_array().map(Vec::len) != Some(1)
    {
        return Err(STALE);
    }
    let list = api(
        &format!(
            "/pulls?state=all&head={owner}:{head}&base={}&per_page=2",
            a.base
        ),
        None,
    )?;
    let (pr, created) = match list.as_array().ok_or(FAILED)?.as_slice() {
        [pr] => (pr.clone(), false),
        [] => {
            for (name, sha) in [(&head[..], a.commit), (a.base, a.revision)] {
                let current = api(&format!("/git/ref/heads/{name}"), None)?;
                if current["object"]["sha"] != sha || current["object"]["type"] != "commit" {
                    return Err(STALE);
                }
            }
            let body = json!({"title":"Update dependency manifests","head":head,"base":a.base,"draft":true,
                "maintainer_can_modify":false});
            let pr = api("/pulls", Some(body))?;
            if pr["draft"] != true {
                return Err(STALE);
            }
            (pr, true)
        }
        _ => return Err(STALE),
    };
    Ok(json!({"number":check(&pr)?,"created":created}))
}

/// Accept exactly one trusted approval over a private pipe. Never read repository JSON here.
pub fn draft(input: impl Read) -> Result<Value> {
    let mut data = Zeroizing::new(Vec::with_capacity(16385));
    input
        .take(16385)
        .read_to_end(&mut data)
        .map_err(|_| FAILED)?;
    if data.len() > 16384 {
        return Err(FAILED);
    }
    let a: Approval<'_> = serde_json::from_slice(&data).map_err(|_| FAILED)?;
    execute(&a, |path, body| request(&a, path, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_are_create_only_and_never_reopen_closed_work() {
        let revision = "a".repeat(40);
        let tree = "b".repeat(40);
        let commit = "c".repeat(40);
        let mut a = Approval {
            repository: "example/project",
            base: "main",
            revision: &revision,
            tree: &tree,
            commit: &commit,
            bearer: "synthetic",
        };
        let head = format!("renovo/{revision}/{tree}");
        let pr = json!({"number":7,"draft":true,"state":"open",
            "head":{"ref":head,"sha":commit,"repo":{"full_name":a.repository}},
            "base":{"ref":"main","sha":revision,"repo":{"full_name":a.repository}}});
        for scenario in [
            "new",
            "existing",
            "closed",
            "changed",
            "foreign",
            "wrong_tree",
            "stale_after_write",
        ] {
            let mut writes = 0;
            let result = execute(&a, |path, body| {
                if path.starts_with("/git/commits/") {
                    return Ok(
                        json!({"sha":commit,"tree":{"sha":if scenario=="wrong_tree" {"wrong"}else{&tree}},"parents":[{"sha":revision}]}),
                    );
                }
                if path.starts_with("/pulls?") {
                    let mut saved = pr.clone();
                    match scenario {
                        "existing" => {}
                        "closed" => saved["state"] = json!("closed"),
                        "foreign" => saved["head"]["repo"]["full_name"] = json!("other/project"),
                        _ => return Ok(json!([])),
                    }
                    return Ok(json!([saved]));
                }
                if path.starts_with("/git/ref/heads/") {
                    let id = if scenario == "changed" {
                        "wrong"
                    } else if path.ends_with("main") {
                        &revision
                    } else {
                        &commit
                    };
                    return Ok(json!({"object":{"sha":id,"type":"commit"}}));
                }
                assert_eq!(path, "/pulls");
                assert_eq!(body.unwrap()["draft"], true);
                writes += 1;
                let mut created = pr.clone();
                if scenario == "stale_after_write" {
                    created["head"]["sha"] = json!("wrong")
                }
                Ok(created)
            });
            assert_eq!(
                writes,
                usize::from(matches!(scenario, "new" | "stale_after_write"))
            );
            if matches!(scenario, "new" | "existing") {
                assert_eq!(result, Ok(json!({"number":7,"created":scenario=="new"})));
            } else {
                assert_eq!(result, Err(STALE));
            }
        }
        a.repository = "example/../project";
        assert_eq!(
            execute(&a, |_, _| panic!("unexpected network request")),
            Err(FAILED)
        );
    }
}
