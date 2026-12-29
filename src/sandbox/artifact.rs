//! Single-manifest, offline artifact generation with no host bind mounts.
use super::{Cancellation, Limits, SandboxError, spec, supervisor};
use crate::{isolation::Job, providers};

mod memory;
pub use memory::{WorkerMemory, generate_artifact_memory};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const SEPARATOR: &str = "RENOVO_END_MANIFEST_1";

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

fn recipe(manager: &str) -> Result<Recipe, SandboxError> {
    match manager {
        "npm" => Ok(Recipe {
            manifest: "package.json",
            lockfile: "package-lock.json",
            generate: "npm install --offline --package-lock-only --ignore-scripts --no-audit --no-fund --no-update-notifier",
        }),
        "bundler" => Ok(Recipe {
            manifest: "Gemfile",
            lockfile: "Gemfile.lock",
            generate: "bundle lock --local",
        }),
        "cargo" => Ok(Recipe {
            manifest: "Cargo.toml",
            lockfile: "Cargo.lock",
            generate: "mkdir src && touch src/lib.rs && cargo generate-lockfile --offline",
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

fn prepare(
    job: &Job,
    manifest: &str,
    previous: Option<&str>,
) -> Result<(Recipe, String), SandboxError> {
    let recipe = recipe(&job.manager)?;
    if job.updates.is_empty()
        || manifest.len() > MAX_BYTES
        || previous.is_some_and(|s| s.len() > MAX_BYTES || s.contains('\0'))
        || manifest.contains(['\0'])
        || manifest.contains(SEPARATOR)
        || job.workspace.contains([':', '\\'])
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
    let mut edited = manifest.to_owned();
    for update in &job.updates {
        if update.dep.file != file || update.dep.manager != job.manager {
            return Err(SandboxError::InvalidWorkspace);
        }
        edited = providers::edit(&edited, update).map_err(|_| SandboxError::InvalidWorkspace)?;
    }
    if edited.len() > MAX_BYTES || edited.contains(SEPARATOR) {
        return Err(SandboxError::InvalidWorkspace);
    }
    Ok((recipe, edited))
}

// All interpolated text is fixed by the trusted recipe. Repository data only
// travels on stdin. The shell reads lines literally, then streams the old lock.
fn script(recipe: &Recipe, has_previous: bool) -> String {
    let prior = if has_previous {
        format!("cat > {}", recipe.lockfile)
    } else {
        String::new()
    };
    format!(
        r#"set -eu
umask 077
mkdir workspace
cd workspace
found=0
while IFS= read -r line; do
    if [ "$line" = "{SEPARATOR}" ]; then found=1; break; fi
    printf '%s\n' "$line"
done > {manifest}
test "$found" = 1
{prior}
( {generate} ) </dev/null >/dev/null 2>&1
test -f {lock}
test ! -L {lock}
cat {lock}
"#,
        manifest = recipe.manifest,
        generate = recipe.generate,
        lock = recipe.lockfile
    )
}

fn read_result(manager: &str, bytes: Vec<u8>) -> Result<String, SandboxError> {
    if bytes.is_empty() || bytes.len() > MAX_BYTES || bytes.contains(&0) {
        return Err(SandboxError::InvalidArtifact);
    }
    let content = String::from_utf8(bytes).map_err(|_| SandboxError::InvalidArtifact)?;
    let recognized = match manager {
        "npm" => serde_json::from_str::<serde_json::Value>(&content).is_ok_and(|v| {
            matches!(v["lockfileVersion"].as_u64(), Some(2 | 3)) && v["packages"][""].is_object()
        }),
        "cargo" => toml_edit::ImDocument::parse(content.as_str()).is_ok_and(|doc| {
            doc.as_table()
                .get("package")
                .is_some_and(toml_edit::Item::is_array_of_tables)
        }),
        "bundler" => {
            content.lines().any(|line| line == "DEPENDENCIES")
                && content.lines().any(|line| line == "PLATFORMS")
        }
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
    generate_with(
        image,
        job,
        manifest,
        previous_lock,
        limits,
        cancellation,
        |flags, input, limit| supervisor::run(flags, limits, cancellation, Some(input), limit),
    )
}

pub(super) fn generate_with(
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
    cancellation.check()?;
    Ok(Artifact {
        path: task.path,
        content: read_result(&job.manager, bytes)?,
    })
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
    let (recipe, mut edited) = prepare(job, manifest, previous_lock)?;
    let mut command = script(&recipe, previous_lock.is_some());
    if measure {
        command.push_str(memory::TRAILER);
    }
    let mut flags = spec(image, &["/bin/sh", "-c", &command], limits)?;
    flags.insert(1, "--interactive".into());
    if !edited.ends_with('\n') {
        edited.push('\n');
    }
    edited.push_str(SEPARATOR);
    edited.push('\n');
    edited.push_str(previous_lock.unwrap_or_default());
    Ok(Invocation {
        flags,
        input: edited,
        path: path(&job.workspace, recipe.lockfile),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Update;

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
        let cmd = script(&recipe, false);
        assert!(!cmd.contains("never-interpolate"));
        assert!(cmd.contains("--offline"));
        assert!(cmd.contains("--ignore-scripts"));
        assert!(prepare(&job, SEPARATOR, None).is_err());
        job.workspace = "other".into();
        assert!(prepare(&job, source, None).is_err());
    }

    #[test]
    fn rejects_invalid_lockfiles_and_manager_mismatch() {
        let npm = br#"{"lockfileVersion":3,"packages":{"":{}}}"#;
        assert!(read_result("npm", npm.to_vec()).is_ok());
        assert!(read_result("bundler", npm.to_vec()).is_err());
        assert!(read_result("cargo", b"[[package]]\nname='test'\n".to_vec()).is_ok());
        assert!(read_result("bundler", b"PLATFORMS\n  ruby\nDEPENDENCIES\n".to_vec()).is_ok());
        assert!(read_result("npm", Vec::new()).is_err());
        assert!(read_result("npm", vec![0; MAX_BYTES + 1]).is_err());
        assert!(recipe("unsupported").is_err());
    }
}
