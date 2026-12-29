//! Local publisher for a trusted Git repository. Never check out proposed content.
use crate::publish::VerifiedPatch;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Serialize)]
pub struct Published {
    pub branch: String,
    pub commit: String,
    pub created: bool,
}

fn git(index: &Path, args: &[&str], data: &[u8]) -> Result<Vec<u8>, String> {
    let mut child = Command::new("git")
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_INDEX_FILE", index)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "Renovo")
        .env("GIT_COMMITTER_NAME", "Renovo")
        .env("GIT_AUTHOR_EMAIL", "renovo@example.invalid")
        .env("GIT_COMMITTER_EMAIL", "renovo@example.invalid")
        .args([
            "--no-replace-objects",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "git unavailable")?;
    let written = child
        .stdin
        .take()
        .ok_or("git input unavailable")?
        .write_all(data);
    let out = child.wait_with_output().map_err(|_| "git interrupted")?;
    if !out.status.success() || written.is_err() {
        return Err("git operation rejected".into());
    }
    Ok(out.stdout)
}

fn oid(index: &Path, args: &[&str], data: &[u8]) -> Result<String, String> {
    let bytes = git(index, args, data)?;
    let id = bytes.trim_ascii();
    if !matches!(id.len(), 40 | 64) || !id.iter().all(u8::is_ascii_hexdigit) {
        return Err("invalid Git object id".into());
    }
    Ok(String::from_utf8_lossy(id).into_owned())
}

/// Derive a content-addressed, create-only local branch from verified changes.
/// A private index preserves all unrelated staged and unstaged changes.
pub fn create_branch(
    patch: &VerifiedPatch,
    files: &BTreeMap<String, String>,
) -> Result<Published, String> {
    let dir = tempfile::tempdir().map_err(|_| "cannot allocate private index")?;
    let index = &dir.path().join("index");
    let base = patch.revision();
    if oid(index, &["rev-parse", "--verify", "HEAD"], b"")? != base {
        return Err("HEAD changed since planning".into());
    }
    git(index, &["read-tree", base], b"")?;
    let mut entries = Vec::new();
    for (path, contents) in patch.files() {
        let old = files.get(path).ok_or("missing original file")?;
        let blob = oid(index, &["hash-object", "--stdin"], old.as_bytes())?;
        let record = git(
            index,
            &["--literal-pathspecs", "ls-tree", "-z", base, "--", path],
            b"",
        )?;
        let mode = if record.starts_with(b"100755 ") {
            "100755"
        } else {
            "100644"
        };
        if record != format!("{mode} blob {blob}\t{path}\0").as_bytes() {
            return Err("snapshot differs from base or file is not regular".into());
        }
        let new = oid(
            index,
            &["hash-object", "-w", "--stdin"],
            contents.as_bytes(),
        )?;
        entries.extend_from_slice(format!("{mode} {new}\t{path}\0").as_bytes());
    }
    git(index, &["update-index", "-z", "--index-info"], &entries)?;
    let tree = oid(index, &["write-tree"], b"")?;
    let branch = format!("renovo/{base}/{tree}");
    let reference = format!("refs/heads/{branch}");
    let existing = git(
        index,
        &["for-each-ref", "--format=%(refname)", &reference],
        b"",
    )?;
    if !existing.is_empty() {
        let commit = oid(index, &["rev-parse", "--verify", &reference], b"")?;
        let meta = git(
            index,
            &["show", "--no-patch", "--format=%T %P", &commit],
            b"",
        )?;
        if meta.trim_ascii() != format!("{tree} {base}").as_bytes() {
            return Err("branch diverged".into());
        }
        return Ok(Published {
            branch,
            commit,
            created: false,
        });
    }
    let commit = oid(
        index,
        &["commit-tree", &tree, "-p", base],
        b"Update dependency manifests\n",
    )?;
    let transaction =
        format!("start\nverify HEAD {base}\ncreate {reference} {commit}\nprepare\ncommit\n");
    git(index, &["update-ref", "--stdin"], transaction.as_bytes())?;
    Ok(Published {
        branch,
        commit,
        created: true,
    })
}

/// Read only explicitly selected regular blobs. Neither the index nor dirty
/// working files participate. All paths resolve against the same revision.
pub fn capture(paths: &[String]) -> Result<(String, BTreeMap<String, String>), String> {
    if paths.is_empty() || paths.len() > 4096 {
        return Err("select 1 to 4096 manifests".into());
    }
    let dir = tempfile::tempdir().map_err(|_| "cannot allocate private index")?;
    let index = &dir.path().join("index");
    let base = oid(index, &["rev-parse", "--verify", "HEAD"], b"")?;
    let mut files = BTreeMap::new();
    let mut remaining = 16 * 1024 * 1024;
    for p in paths {
        if !valid_path(p) || files.contains_key(p) {
            return Err("invalid or duplicate path".into());
        }
        let record = git(
            index,
            &["--literal-pathspecs", "ls-tree", "-z", "-l", &base, "--", p],
            b"",
        )?;
        let (meta, path) = std::str::from_utf8(&record)
            .ok()
            .and_then(|s| s.strip_suffix('\0'))
            .and_then(|s| s.split_once('\t'))
            .ok_or("manifest not found")?;
        let fields: Vec<_> = meta.split_whitespace().collect();
        let [mode, "blob", hash, size] = fields[..] else {
            return Err("expected a regular blob".into());
        };
        if path != p || !matches!(mode, "100644" | "100755") {
            return Err("refusing non-regular manifest".into());
        }
        let size: usize = size.parse().map_err(|_| "invalid object size")?;
        if size > remaining {
            return Err("snapshot too large".into());
        }
        remaining -= size;
        let body = git(index, &["cat-file", "blob", hash], b"")?;
        if body.len() != size {
            return Err("inconsistent file length".into());
        }
        files.insert(
            p.clone(),
            String::from_utf8(body).map_err(|_| "expected UTF-8 manifest")?,
        );
    }
    Ok((base, files))
}
pub fn valid_path(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|p| {
            !matches!(p, "" | "." | "..")
                && !p.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".git")
        })
}
