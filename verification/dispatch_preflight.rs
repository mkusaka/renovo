// Appended only to the isolated copies of dispatch.rs used in the campaign.
#[cfg(test)]
mod preflight {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn batch(count: usize) -> (Runtime, Group, Files) {
        let mut files = Files::new();
        let updates = (0..count)
            .map(|i| {
                let file = format!("project-{i}/package.json");
                files.insert(file.clone(), "{}".to_owned());
                renovo::Update {
                    dep: renovo::Dependency {
                        file,
                        manager: "npm".into(),
                        datasource: "npm".into(),
                        name: "demo".into(),
                        current: "1.0.0".into(),
                    },
                    next: "1.1.0".into(),
                }
            })
            .collect();
        let policy = Policy {
            image: format!("sha256:{}", "a".repeat(64)),
            memory_mib: 128,
            timeout_secs: 10,
        };
        (
            Runtime {
                schema: 1,
                workers: 1,
                capacity_mib: NonZeroU64::new(128).unwrap(),
                managers: BTreeMap::from([("npm".into(), policy)]),
            },
            Group {
                name: "batch".into(),
                updates,
            },
            files,
        )
    }

    fn reject(req: &Runtime, group: &Group, files: &Files) {
        let calls = AtomicUsize::new(0);
        let result = run(req, group, files, |_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(FAILED)
        });
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(result, Err(INVALID));
    }

    #[test]
    fn stalls_are_bounded_by_completions_before_the_last_job() {
        for (count, workers, capacity, expected) in [
            (1, 16, 128, 0),
            (4, 1, 128, 0),
            (4, 4, 512, 0),
            (5, 4, 256, 3),
            (8, 16, 128, 7),
        ] {
            let (mut req, group, files) = batch(count);
            req.workers = workers;
            req.capacity_mib = NonZeroU64::new(capacity).unwrap();
            let mut stats = DispatchStats::default();
            let output = run_measured(&req, &group, &files, &mut stats, |work, _| {
                Ok(Artifact {
                    path: work.lock.clone(),
                    content: String::new(),
                })
            })
            .unwrap();
            assert_eq!(output.len(), count);
            assert_eq!(stats.accepted_jobs, count);
            assert_eq!(stats.budget_stalls, expected);
            assert!(stats.budget_stalls < stats.accepted_jobs);
            assert_eq!(stats.reserved_at_exit_mib, 0);
        }
    }

    #[test]
    fn authorization_requires_complete_preflight_and_precedes_all_workers() {
        for valid in [false, true] {
            let (req, group, mut files) = batch(2);
            if !valid {
                files.remove("project-1/package.json");
            }
            let attempts = AtomicUsize::new(0);
            let calls = AtomicUsize::new(0);
            let mut stats = DispatchStats::default();
            let result = run_admitted(
                &req,
                &group,
                &files,
                &mut stats,
                |_| {
                    attempts.fetch_add(1, Ordering::SeqCst);
                    Err("denied")
                },
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Err(FAILED)
                },
            );
            assert_eq!(attempts.load(Ordering::SeqCst), usize::from(valid));
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert_eq!(stats, DispatchStats::default());
            assert_eq!(result, Err(if valid { "denied" } else { INVALID }));
        }
    }

    #[test]
    fn malformed_envelopes_never_reach_execution() {
        let (mut req, group, files) = batch(1);
        for workers in [0, 17] {
            req.workers = workers;
            reject(&req, &group, &files);
        }
        req.workers = 1;
        req.schema = 2;
        reject(&req, &group, &files);
        let (req, group, files) = batch(0);
        reject(&req, &group, &files);
    }

    #[test]
    fn manager_policy_and_budget_must_cover_every_job() {
        let (mut req, group, files) = batch(2);
        let policy = req.managers.get_mut("npm").unwrap();
        policy.memory_mib = 129;
        reject(&req, &group, &files);
        req.managers.get_mut("npm").unwrap().memory_mib = 0;
        reject(&req, &group, &files);
        req.managers.clear();
        reject(&req, &group, &files);
    }

    #[test]
    fn invalid_late_jobs_abort_before_the_first_call() {
        for file in [
            "project-1/Cargo.toml",
            ".git/package.json",
            "project-1/other",
        ] {
            let (req, mut group, mut files) = batch(2);
            group.updates[1].dep.file = file.into();
            files.insert(file.into(), "{}".into());
            reject(&req, &group, &files);
        }
        let (req, mut group, mut files) = batch(1);
        let mut extra = group.updates[0].clone();
        extra.dep.file = "project-0/other".into();
        group.updates.push(extra);
        reject(&req, &group, &files);
        files.clear();
        reject(&req, &group, &files);
    }

    #[test]
    fn admissible_limits_pass_and_oversized_batches_are_atomic() {
        let (req, group, files) = batch(129);
        reject(&req, &group, &files);
        for (count, workers) in [(128, 1), (1, 16)] {
            let (mut req, group, files) = batch(count);
            req.workers = workers;
            let calls = AtomicUsize::new(0);
            let result = run(&req, &group, &files, |_, _| {
                calls.fetch_add(1, Ordering::SeqCst);
                Err(FAILED)
            });
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            assert_eq!(result, Err(FAILED));
        }
    }

    #[test]
    fn malformed_final_frame_never_consumes_authorization() {
        for (path, value) in [
            ("project-1/package.json", ""),
            ("project-1/package.json", "{}\0"),
            ("project-1/package-lock.json", "lock\0"),
        ] {
            let (req, group, mut files) = batch(2);
            files.insert(path.into(), value.into());
            let mut stats = DispatchStats::default();
            let result = run_admitted(
                &req,
                &group,
                &files,
                &mut stats,
                |_| panic!("malformed frame consumed authorization"),
                |_, _| panic!("malformed frame launched a worker"),
            );
            assert_eq!(result, Err(INVALID));
            assert_eq!(stats, DispatchStats::default());
        }
    }

    #[test]
    fn previous_locks_share_the_full_batch_input_limit() {
        let (req, group, mut files) = batch(3);
        let first = "project-0/package-lock.json";
        let second = "project-1/package-lock.json";
        let half = BATCH_INPUT_BYTES / 2;
        // Three two-byte manifests and two locks fill the budget exactly.
        files.insert(first.into(), "x".repeat(half));
        files.insert(second.into(), "x".repeat(half - 6));
        let bytes = renovo::sandbox::worker_input_bytes("{}", Some(&files[first])).unwrap();
        assert_eq!(bytes, half + 2);
        assert!(admission_queue(&req, &group, &files).is_ok());
        files.get_mut(second).unwrap().push('x');
        let mut stats = DispatchStats::default();
        let result = run_admitted(
            &req,
            &group,
            &files,
            &mut stats,
            |_| panic!("input overflow reached authorization"),
            |_, _| panic!("input overflow launched a worker"),
        );
        assert_eq!(result, Err(INVALID));
        assert_eq!(stats, DispatchStats::default());
    }

    #[test]
    fn cumulative_output_is_atomic_at_the_last_byte() {
        let (req, group, files) = batch(3);
        for overflow in [false, true] {
            let mut stats = DispatchStats::default();
            let calls = AtomicUsize::new(0);
            let result = run_measured(&req, &group, &files, &mut stats, |work, _| {
                let bytes = match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => BATCH_OUTPUT_BYTES - 1,
                    1 => 1,
                    _ => usize::from(overflow),
                };
                Ok(Artifact {
                    path: work.lock.clone(),
                    content: "x".repeat(bytes),
                })
            });
            assert_eq!(calls.load(Ordering::SeqCst), 3);
            assert_eq!(stats.reserved_at_exit_mib, 0);
            if overflow {
                assert_eq!(stats.accepted_jobs, 2);
                assert!(matches!(result, Err(FAILED)));
            } else {
                assert_eq!(stats.accepted_jobs, 3);
                assert_eq!(
                    result.unwrap().values().map(String::len).sum::<usize>(),
                    BATCH_OUTPUT_BYTES
                );
            }
        }
    }

    #[test]
    fn wrong_artifact_path_stops_the_batch() {
        let (req, group, files) = batch(2);
        let mut stats = DispatchStats::default();
        let result = run_measured(&req, &group, &files, &mut stats, |_, _| {
            Ok(Artifact {
                path: "other/package-lock.json".into(),
                content: String::new(),
            })
        });
        assert!(matches!(result, Err(FAILED)));
        assert_eq!(stats.accepted_jobs, 0);
        assert_eq!(stats.pending_jobs, 1);
        assert_eq!(stats.pending_mib, 128);
        assert_eq!(stats.reserved_at_exit_mib, 0);
    }
}
