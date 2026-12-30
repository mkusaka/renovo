//! Single-manifest, offline artifact generation with no host bind mounts.
use super::{Cancellation, Limits, SandboxError, spec, supervisor};
use crate::{isolation::Job, providers};

#[cfg(all(test, target_os = "linux"))]
mod bridge;
mod bundler;
mod cargo;
mod memory;
mod npm;
pub use memory::{WorkerMemory, generate_artifact_memory};

const MAX_BYTES: usize = 8 * 1024 * 1024;

/// Untrusted output. An SCM publisher must independently validate lockfile
/// semantics and provenance before accepting this as a proposed file change.
pub struct Artifact {
    pub path: String,
    pub content: String,
}

struct Recipe {
    manifest: &'static str,
    lockfile: &'static str,
    generate: &'static str,
}

// Start each resolver with a fresh environment. Keep the image's executable
// search path and only directory settings needed by that toolchain.
fn recipe(manager: &str) -> Result<Recipe, SandboxError> {
    match manager {
        "npm" => Ok(Recipe {
            manifest: "package.json",
            lockfile: "package-lock.json",
            generate: r#"env -i HOME=/tmp PATH="$PATH" npm install --offline --package-lock-only --ignore-scripts --no-audit --no-fund --no-update-notifier"#,
        }),
        "bundler" => Ok(Recipe {
            manifest: "Gemfile",
            lockfile: "Gemfile.lock",
            generate: r#"env -i HOME=/tmp PATH="$PATH" ${GEM_HOME+"GEM_HOME=$GEM_HOME"} ${GEM_PATH+"GEM_PATH=$GEM_PATH"} bundle lock --local"#,
        }),
        "cargo" => Ok(Recipe {
            manifest: "Cargo.toml",
            lockfile: "Cargo.lock",
            generate: r#"mkdir src && touch src/lib.rs && env -i HOME=/tmp PATH="$PATH" ${CARGO_HOME+"CARGO_HOME=$CARGO_HOME"} ${RUSTUP_HOME+"RUSTUP_HOME=$RUSTUP_HOME"} cargo generate-lockfile --offline"#,
        }),
        _ => Err(SandboxError::InvalidWorkspace),
    }
}

fn path(workspace: &str, name: &str) -> String {
    if workspace == "." {
        name.to_owned()
    } else {
        format!("{workspace}/{name}")
    }
}

/// Bound both unedited input files before admitting a job. The supervisor
/// charges their UTF-8 bytes, excluding the small decimal framing header.
pub fn worker_input_bytes(manifest: &str, previous: Option<&str>) -> Result<usize, SandboxError> {
    let lock = previous.unwrap_or_default();
    if manifest.is_empty()
        || manifest.len() > MAX_BYTES
        || lock.len() > MAX_BYTES
        || manifest.contains('\0')
        || lock.contains('\0')
    {
        return Err(SandboxError::InvalidWorkspace);
    }
    Ok(manifest.len() + lock.len())
}

fn prepare(
    job: &Job,
    manifest: &str,
    previous: Option<&str>,
) -> Result<(Recipe, String), SandboxError> {
    let recipe = recipe(&job.manager)?;
    worker_input_bytes(manifest, previous)?;
    if job.workspace.contains([':', '\\'])
        || job.workspace.chars().any(char::is_control)
        || (job.workspace != "."
            && job
                .workspace
                .split('/')
                .any(|p| matches!(p, "" | "." | "..") || p.eq_ignore_ascii_case(".git")))
    {
        return Err(SandboxError::InvalidWorkspace);
    }
    let file = path(&job.workspace, recipe.manifest);
    if job
        .updates
        .iter()
        .any(|u| u.dep.file != file || u.dep.manager != job.manager)
    {
        return Err(SandboxError::InvalidWorkspace);
    }
    let bad = |_| SandboxError::InvalidWorkspace;
    let batch = providers::npm_batch::reconstruct(&file, manifest, &job.updates);
    let edited = match batch.map_err(bad)? {
        Some(output) => output,
        None => {
            let (first, rest) = job
                .updates
                .split_first()
                .ok_or(SandboxError::InvalidWorkspace)?;
            let mut output = providers::edit(manifest, first).map_err(bad)?;
            for update in rest {
                output = providers::edit(&output, update).map_err(bad)?;
            }
            output
        }
    };
    if edited.is_empty() || edited.len() > MAX_BYTES || edited.contains('\0') {
        return Err(SandboxError::InvalidWorkspace);
    }
    Ok((recipe, edited))
}

// Check the entire private batch before the broker opens a credential.
// Keep only one tentative edit alive. Launch reconstructs it from the same
// immutable inputs under the selected worker reservation.
#[cfg(target_os = "linux")]
pub(crate) fn check_worker_inputs(
    jobs: &[Job],
    files: &std::collections::BTreeMap<String, String>,
) -> Result<(), SandboxError> {
    for job in jobs {
        let spec = recipe(&job.manager)?;
        let manifest = files
            .get(&path(&job.workspace, spec.manifest))
            .ok_or(SandboxError::InvalidWorkspace)?;
        let previous = files.get(&path(&job.workspace, spec.lockfile));
        prepare(job, manifest, previous.map(String::as_str))?;
    }
    Ok(())
}

// The supervisor writes decimal UTF-8 byte lengths followed by two exact
// payloads. Only fixed recipe literals and static limits reach the command.
fn frame(mut edited: String, previous: Option<&str>) -> String {
    let previous = previous.unwrap_or_default();
    let header = format!("{}:{}\n", edited.len(), previous.len());
    edited.reserve_exact(header.len() + previous.len());
    edited.insert_str(0, &header);
    edited.push_str(previous);
    edited
}

fn script(recipe: &Recipe, has_previous: bool, verify: &str) -> String {
    let prior = if has_previous {
        format!(
            r#"tail -c "+$((manifest_size + 1))" {manifest} > {lock}
test "$(wc -c < {lock})" -eq "$prior_size"
truncate -s "$manifest_size" {manifest}"#,
            manifest = recipe.manifest,
            lock = recipe.lockfile
        )
    } else {
        r#"test "$prior_size" = 0"#.to_owned()
    };
    format!(
        r#"set -eu
umask 077
mkdir workspace
cd workspace
check_size() {{
    case "$1" in ''|*[!0-9]*|0?*) exit 1 ;; esac
    test "${{#1}}" -le 7
    test "$1" -le {MAX_BYTES}
}}
IFS= read -r frame
case "$frame" in *:*) ;; *) exit 1 ;; esac
manifest_size=${{frame%%:*}}
prior_size=${{frame#*:}}
test "$manifest_size" != 0
check_size "$manifest_size"
check_size "$prior_size"
# Read the pipe once. Buffered utilities may consume bytes of the next file.
cat > {manifest}
test "$(wc -c < {manifest})" -eq "$((manifest_size + prior_size))"
{prior}
test "$(wc -c < {manifest})" -eq "$manifest_size"
( {generate} ) </dev/null >/dev/null 2>&1
{verify}
test -f {lock}
test ! -L {lock}
cat {lock}
"#,
        manifest = recipe.manifest,
        generate = recipe.generate,
        lock = recipe.lockfile
    )
}

fn read_result<const PINNED: bool>(
    job: &Job,
    manifest: &str,
    bytes: Vec<u8>,
) -> Result<String, SandboxError> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES || bytes.contains(&0) {
        return Err(SandboxError::InvalidArtifact);
    }
    let content = String::from_utf8(bytes).map_err(|_| SandboxError::InvalidArtifact)?;
    let recognized = match job.manager.as_str() {
        "npm" => npm::recognizes(&content, manifest, &job.updates, PINNED),
        "cargo" => cargo::recognizes(&content, manifest, &job.updates, PINNED),
        "bundler" => bundler::recognizes(&content, &job.updates, PINNED),
        _ => false,
    };
    if recognized {
        Ok(content)
    } else {
        Err(SandboxError::InvalidArtifact)
    }
}

/// Apply planned edits to the original manifest, then run a fixed offline
/// command in a fresh rootless container. The trusted image must contain its
/// toolchain, shell and required offline dependency cache. No repository paths
/// are mounted or forwarded as command arguments.
pub fn generate_artifact(
    image: &str,
    job: &Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
) -> Result<Artifact, SandboxError> {
    generate_artifact_cancellable(
        image,
        job,
        manifest,
        previous_lock,
        limits,
        &Cancellation::default(),
    )
}

/// Cancellation also applies during the runtime preflight and all stream I/O.
pub fn generate_artifact_cancellable(
    image: &str,
    job: &Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
    cancellation: &Cancellation,
) -> Result<Artifact, SandboxError> {
    generate_with::<false>(
        image,
        job,
        manifest,
        previous_lock,
        limits,
        cancellation,
        |flags, input, limit| supervisor::run(flags, limits, cancellation, Some(input), limit),
    )
}

pub(super) fn generate_with<const PINNED: bool>(
    image: &str,
    job: &Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
    cancellation: &Cancellation,
    launch: impl FnOnce(Vec<String>, &[u8], usize) -> Result<Vec<u8>, SandboxError>,
) -> Result<Artifact, SandboxError> {
    cancellation.check()?;
    let task = invocation(image, job, manifest, previous_lock, limits, false)?;
    let bytes = launch(task.flags, task.input.as_bytes(), MAX_BYTES)?;
    admit(task.input, cancellation, || {
        Ok(Artifact {
            path: task.path,
            content: read_result::<PINNED>(job, manifest, bytes)?,
        })
    })
}

// The resolver is finished. Release the frame before allocating any parse
// trees and discard a completed result if a sibling failed during validation.
fn admit<T>(
    input: String,
    cancellation: &Cancellation,
    validate: impl FnOnce() -> Result<T, SandboxError>,
) -> Result<T, SandboxError> {
    drop(input);
    cancellation.check()?;
    let result = validate()?;
    cancellation.check()?;
    Ok(result)
}

struct Invocation {
    flags: Vec<String>,
    input: String,
    path: String,
}

fn invocation(
    image: &str,
    job: &Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
    measure: bool,
) -> Result<Invocation, SandboxError> {
    let (recipe, edited) = prepare(job, manifest, previous_lock)?;
    let mut command = super::worker::preflight(limits);
    let verify = super::worker::VERIFY;
    command.push_str(&script(&recipe, previous_lock.is_some(), verify));
    if measure {
        command.push_str(memory::TRAILER);
    }
    let mut flags = spec(image, &["/bin/sh", "-c", &command], limits)?;
    flags.insert(1, "--interactive".into());
    Ok(Invocation {
        flags,
        input: frame(edited, previous_lock),
        path: path(&job.workspace, recipe.lockfile),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Update;

    #[test]
    fn admission_checks_cancellation_before_and_after_parsing() {
        let signal = Cancellation::default();
        let sibling = signal.clone();
        let candidate = admit(String::new(), &signal, || {
            sibling.cancel();
            Ok("parsed")
        });
        assert_eq!(candidate, Err(SandboxError::Cancelled));
        let denied: Result<(), _> = admit(String::new(), &signal, || panic!("unexpected parse"));
        assert_eq!(denied, Err(SandboxError::Cancelled));

        let fresh = Cancellation::default();
        let reject = || Err(SandboxError::InvalidArtifact);
        let invalid: Result<(), _> = admit(String::new(), &fresh, reject);
        assert_eq!(invalid, Err(SandboxError::InvalidArtifact));
        assert_eq!(admit(String::new(), &fresh, || Ok(1)), Ok(1));
    }

    #[test]
    fn grouped_edits_keep_the_sequential_result_and_workspace_checks() {
        for current in ["1.0.0", "^1.0.0"] {
            let source =
                format!(r#"{{"dependencies":{{"a":"{current}","b":"1.0.0","c":"1.0.0"}}}}"#);
            let updates = providers::extract("web/package.json", &source)
                .unwrap()
                .into_iter()
                .rev()
                .map(|dep| Update {
                    dep,
                    next: "1.2.0".into(),
                })
                .collect();
            let mut job = Job {
                manager: "npm".into(),
                workspace: "web".into(),
                updates,
            };
            assert_eq!(job.updates.len(), 3);
            let mut expected = source.clone();
            for update in &job.updates {
                expected = providers::edit(&expected, update).unwrap();
            }
            assert_eq!(prepare(&job, &source, None).unwrap().1, expected);
            job.updates[2].dep.current = "1.0.5".into();
            assert!(prepare(&job, &source, None).is_err());
            job.updates[2].dep.current = current.into();
            job.updates[2].dep.file = "other/package.json".into();
            assert!(prepare(&job, &source, None).is_err());
            job.updates.clear();
            assert!(prepare(&job, &source, None).is_err());
        }
    }

    #[test]
    fn only_trusted_literals_enter_the_command() {
        let source = r#"{"name":"never-interpolate","dependencies":{"demo":"1.0.0"}}"#;
        let dep = providers::extract("web/package.json", source)
            .unwrap()
            .remove(0);
        let mut job = Job {
            manager: "npm".into(),
            workspace: "web".into(),
            updates: vec![Update {
                dep,
                next: "1.1.0".into(),
            }],
        };
        let (recipe, edited) = prepare(&job, source, None).unwrap();
        assert!(edited.contains("1.1.0"));
        let cmd = script(&recipe, false, super::super::worker::VERIFY);
        assert!(!cmd.contains("never-interpolate"));
        assert!(cmd.contains("--offline"));
        assert!(cmd.contains("--ignore-scripts"));
        assert!(prepare(&job, source, Some("bad\0lock")).is_err());
        for measure in [false, true] {
            let launch = invocation(
                &format!("sha256:{}", "a".repeat(64)),
                &job,
                source,
                None,
                Limits {
                    memory_mib: 256,
                    timeout_secs: 30,
                },
                measure,
            )
            .unwrap();
            let command = launch.flags.last().unwrap();
            let (guard, _) = command.split_once("IFS= read -r frame").unwrap();
            assert!(guard.contains(super::super::worker::CHECK));
            assert!(command.contains(super::super::worker::VERIFY));
            assert!(guard.contains(r#"bounded "$memory" 268435456"#));
            assert!(!command.contains("never-interpolate"));
        }
        job.workspace = "other".into();
        assert!(prepare(&job, source, None).is_err());
    }

    #[test]
    fn rejects_invalid_lockfiles_and_manager_mismatch() {
        let read_result = |manager: &str, bytes| {
            super::read_result::<false>(
                &Job {
                    manager: manager.into(),
                    workspace: ".".into(),
                    updates: Vec::new(),
                },
                "{}",
                bytes,
            )
        };
        let npm = br#"{"lockfileVersion":3,"packages":{"":{}}}"#;
        assert!(read_result("npm", npm.to_vec()).is_ok());
        assert!(read_result("bundler", npm.to_vec()).is_err());
        assert!(read_result("cargo", b"[[package]]\nname='test'\n".to_vec()).is_err());
        assert!(read_result("bundler", b"PLATFORMS\n  ruby\nDEPENDENCIES\n".to_vec()).is_err());
        assert!(read_result("npm", Vec::new()).is_err());
        assert!(read_result("npm", vec![0; MAX_BYTES + 1]).is_err());
        assert!(recipe("unsupported").is_err());
    }

    #[cfg(target_os = "linux")]
    fn bridge(data: &str, previous: bool) -> (tempfile::TempDir, std::process::Output) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let root = tempfile::tempdir().unwrap();
        let fake = Recipe {
            manifest: "manifest",
            lockfile: "lock",
            generate: "touch launched && if ! test -f lock; then printf generated > lock; fi",
        };
        let mut child = Command::new("/bin/sh")
            .env_clear()
            .current_dir(root.path())
            .args(["-c", &script(&fake, previous, "")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(data.as_bytes())
            .unwrap();
        (root, child.wait_with_output().unwrap())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stdin_preserves_exact_payloads_across_pipe_boundaries() {
        for n in [1, 4095, 131073] {
            let manifest = format!(
                "{}\r\nRENOVO_END_MANIFEST_1\n\\$HOME\n\u{03bb}",
                "a".repeat(n)
            );
            for prior in [
                None,
                Some("first line\r\nsecond\n"),
                Some("\u{03bb} without newline"),
                Some(""),
            ] {
                let data = frame(manifest.clone(), prior);
                let (root, result) = bridge(&data, prior.is_some());
                assert!(result.status.success() && result.stderr.is_empty());
                assert_eq!(result.stdout, prior.unwrap_or("generated").as_bytes());
                assert_eq!(
                    std::fs::read(root.path().join("workspace/manifest")).unwrap(),
                    manifest.as_bytes()
                );
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn malformed_or_truncated_input_never_launches_the_resolver() {
        for (data, previous) in [
            ("", false),
            ("0:0\n", false),
            ("1\na", false),
            ("1:0", false),
            ("3:0\nab", false),
            ("1:1\nab", false),
            ("1:2\nab", true),
            ("1:1\nabc", true),
            ("1:0\nab", false),
            ("1:1:0\nab", true),
            ("+1:0\na", false),
            ("1:01\nab", true),
            ("8388609:0\na", false),
            ("1:999999999999999\na", true),
        ] {
            let (root, result) = bridge(data, previous);
            assert!(!result.status.success() && result.stdout.is_empty());
            assert!(!root.path().join("workspace/launched").exists());
        }
    }
}
