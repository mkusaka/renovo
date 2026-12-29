//! A trusted supervisor selects the image for each manager. Only a single
//! manifest and its existing lock are sent to any given container.
use crate::{
    Group,
    budget::Scheduler,
    isolation::{Job, jobs},
    sandbox::{Artifact, Cancellation, Limits, generate_artifact_cancellable},
};
use serde::Deserialize;
use std::{collections::BTreeMap, num::NonZeroU64, sync::mpsc};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    image: String,
    memory_mib: u32,
    timeout_secs: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    capacity_mib: NonZeroU64,
    workers: usize,
    managers: BTreeMap<String, Policy>,
    group: Group,
    files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    schema: u8,
    capacity_mib: NonZeroU64,
    workers: usize,
    managers: BTreeMap<String, Policy>,
}

struct Work<'a> {
    job: Job,
    manifest: &'a str,
    previous: Option<&'a str>,
    policy: &'a Policy,
    lock: String,
}

type Files = BTreeMap<String, String>;
const INVALID: &str = "invalid artifact batch";
const FAILED: &str = "artifact batch failed";

pub fn artifacts(input: &[u8]) -> Result<Files, &'static str> {
    let request: Request = serde_json::from_slice(input).map_err(|_| INVALID)?;
    let runtime = Runtime {
        schema: request.schema,
        capacity_mib: request.capacity_mib,
        workers: request.workers,
        managers: request.managers,
    };
    generate(&runtime, &request.group, &request.files)
}

pub fn generate(runtime: &Runtime, group: &Group, files: &Files) -> Result<Files, &'static str> {
    crate::workspace::ensure_independent(files, group.updates.iter().map(|u| u.dep.file.as_str()))
        .map_err(|_| INVALID)?;
    run(runtime, group, files, |w, signal| {
        generate_artifact_cancellable(
            &w.policy.image,
            &w.job,
            w.manifest,
            w.previous,
            Limits {
                memory_mib: w.policy.memory_mib,
                timeout_secs: w.policy.timeout_secs,
            },
            signal,
        )
        .map_err(|_| FAILED)
    })
}

fn run(
    req: &Runtime,
    group: &Group,
    originals: &Files,
    execute: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
) -> Result<Files, &'static str> {
    if req.schema != 1 || !(1..=16).contains(&req.workers) || group.updates.is_empty() {
        return Err(INVALID);
    }
    let mut queue = Scheduler::new(req.capacity_mib);
    for job in jobs(group).map_err(|_| INVALID)? {
        let policy = req.managers.get(&job.manager).ok_or(INVALID)?;
        let memory = NonZeroU64::new(policy.memory_mib.into()).ok_or(INVALID)?;
        let file = &job.updates.first().ok_or(INVALID)?.dep.file;
        let (name, lock_name) = match job.manager.as_str() {
            "npm" => ("package.json", "package-lock.json"),
            "bundler" => ("Gemfile", "Gemfile.lock"),
            "cargo" => ("Cargo.toml", "Cargo.lock"),
            _ => return Err(INVALID),
        };
        if !crate::git::valid_path(file)
            || file.rsplit('/').next() != Some(name)
            || job.updates.iter().any(|u| u.dep.file != *file)
        {
            return Err(INVALID);
        }
        let lock = if job.workspace == "." {
            lock_name.to_owned()
        } else {
            format!("{}/{lock_name}", job.workspace)
        };
        let previous = originals.get(&lock).map(String::as_str);
        let manifest = originals.get(file).ok_or(INVALID)?;
        queue
            .enqueue(
                Work {
                    job,
                    manifest,
                    previous,
                    policy,
                    lock,
                },
                memory,
            )
            .map_err(|_| INVALID)?;
        if queue.pending() > 128 {
            return Err(INVALID);
        }
    }
    let signal = Cancellation::default();
    let mut files = Files::new();
    let mut remaining = 32 * 1024 * 1024;
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let mut active = 0;
        while active > 0 || queue.pending() > 0 {
            while active < req.workers && !signal.is_cancelled() {
                let Some((work, permit)) = queue.dispatch() else {
                    break;
                };
                let sender = tx.clone();
                let call = &execute;
                let stop = &signal;
                let result = std::thread::Builder::new().spawn_scoped(scope, move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        call(&work, stop)
                    }))
                    .unwrap_or(Err(FAILED));
                    if result.is_err() {
                        stop.cancel();
                    }
                    drop(permit);
                    let _ = sender.send((work.lock, result));
                });
                if result.is_err() {
                    signal.cancel();
                    return Err(FAILED);
                }
                active += 1;
            }
            if active == 0 {
                return Err(FAILED);
            }
            let (lock, result) = rx.recv().map_err(|_| FAILED)?;
            active -= 1;
            let Ok(artifact) = result else {
                signal.cancel();
                return Err(FAILED);
            };
            if artifact.path != lock
                || artifact.content.len() > remaining
                || files.contains_key(&lock)
            {
                signal.cancel();
                return Err(FAILED);
            }
            remaining -= artifact.content.len();
            files.insert(lock, artifact.content);
        }
        Ok(files)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn batch() -> Request {
        let updates=[("npm","web/package.json"),("bundler","api/Gemfile")].map(|(manager,file)|json!({
            "dep":{"name":"widget","manager":manager,"datasource":manager,"file":file,"current":"1.0.0"},
            "next":"1.1.0"
        }));
        let policy = |image: &str| json!({"memory_mib":128,"timeout_secs":5,"image":image});
        serde_json::from_value(json!({"schema":1,"workers":2,"capacity_mib":128,
            "managers":{"npm":policy("node"),"bundler":policy("ruby")},
            "group":{"name":"weekly","updates":updates},
            "files":{"web/package.json":"web","api/Gemfile":"api","web/package-lock.json":"before"}
        }))
        .unwrap()
    }

    #[test]
    fn two_managers_one_budget_and_no_partial_output() {
        let request = batch();
        let mut req = Runtime {
            schema: request.schema,
            capacity_mib: request.capacity_mib,
            workers: request.workers,
            managers: request.managers,
        };
        let files = run(&req, &request.group, &request.files, |w, _| {
            assert_eq!(w.manifest, w.job.workspace);
            match w.job.manager.as_str() {
                "npm" => {
                    assert_eq!(w.policy.image, "node");
                    assert_eq!(w.previous, Some("before"));
                }
                "bundler" => {
                    assert_eq!(w.policy.image, "ruby");
                    assert_eq!(w.previous, None);
                }
                _ => panic!("unexpected manager"),
            }
            Ok(Artifact {
                path: w.lock.clone(),
                content: "proposal".into(),
            })
        })
        .unwrap();
        assert_eq!(files.len(), 2);
        assert!(
            run(&req, &request.group, &request.files, |_, _| Ok(Artifact {
                path: "elsewhere".into(),
                content: String::new()
            }))
            .is_err()
        );
        req.capacity_mib = NonZeroU64::new(64).unwrap();
        assert!(
            run(&req, &request.group, &request.files, |_, _| panic!(
                "over budget"
            ))
            .is_err()
        );
    }

    #[test]
    fn failed_resolution_cancels_an_active_peer_before_return() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};
        let request = batch();
        let runtime = Runtime {
            schema: 1,
            capacity_mib: NonZeroU64::new(256).unwrap(),
            workers: 2,
            managers: request.managers,
        };
        let observed = AtomicBool::new(false);
        let barrier = std::sync::Barrier::new(2);
        let result = run(&runtime, &request.group, &request.files, |work, signal| {
            barrier.wait();
            if work.job.manager == "npm" {
                let deadline = Instant::now() + Duration::from_secs(10);
                while !signal.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                observed.store(signal.is_cancelled(), Ordering::Release);
            }
            Err(FAILED)
        });
        assert!(result.is_err());
        assert!(observed.load(Ordering::Acquire));
    }
}
