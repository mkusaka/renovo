//! Read-only recovery observations for a trusted supervisor's private launch log.
//! Names, image digests and optional prior IDs must not come from workers.
use super::{Cancellation, Limits, SandboxError, check_host, podman, spec, supervisor};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
mod ledger;
#[cfg(target_os = "linux")]
pub use ledger::{Batch, Ledger};

const ROW_LIMIT: usize = 256;
const DEADLINE: Duration = Duration::from_secs(10);
const FORMAT: &str = "{{.ID}} {{.ImageID}} {{.Names}} {{.State}}";

#[derive(Clone, Copy)]
pub struct Tracked<'a> {
    pub name: &'a str,
    pub image: &'a str,
    pub id: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Paused,
    Exited,
    OtherPresent,
}

#[derive(PartialEq, Eq)]
pub enum Observation {
    Absent,
    Present { id: String, state: State },
}

/// Like [super::run_offline_cancellable], with a synchronous prelaunch
/// callback. Persist the generated name and pinned image before returning
/// success. The runtime has not yet assigned a container ID at that point.
pub fn run_tracked_offline(
    image: &str,
    argv: &[&str],
    limits: Limits,
    cancellation: &Cancellation,
    record: impl FnOnce(Tracked<'_>) -> Result<(), SandboxError>,
) -> Result<(), SandboxError> {
    let flags = spec(image, argv, limits)?;
    supervisor::run_recorded(flags, limits, cancellation, None, 0, |name| {
        record(Tracked {
            name,
            image,
            id: None,
        })
    })
    .map(drop)
}

/// Use the normal offline artifact recipe, recording only the ephemeral
/// container name and pinned image on the trusted side before launch.
pub fn generate_tracked_artifact(
    image: &str,
    job: &crate::isolation::Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
    cancellation: &Cancellation,
    record: impl FnOnce(Tracked<'_>) -> Result<(), SandboxError>,
) -> Result<super::Artifact, SandboxError> {
    generate_recorded::<false>(
        image,
        job,
        manifest,
        previous_lock,
        limits,
        cancellation,
        record,
    )
}

/// Record a normal offline launch and validate its returned direct versions.
/// With `PINNED` set, require the exact requested release even if an edited
/// requirement permits a range. This function cannot authorize a release or
/// access credentials. Private callers must perform metadata admission first.
pub fn generate_recorded<const PINNED: bool>(
    image: &str,
    job: &crate::isolation::Job,
    manifest: &str,
    previous_lock: Option<&str>,
    limits: Limits,
    cancellation: &Cancellation,
    record: impl FnOnce(Tracked<'_>) -> Result<(), SandboxError>,
) -> Result<super::Artifact, SandboxError> {
    super::artifact::generate_with::<PINNED>(
        image,
        job,
        manifest,
        previous_lock,
        limits,
        cancellation,
        |flags, input, limit| {
            supervisor::run_recorded(flags, limits, cancellation, Some(input), limit, |name| {
                record(Tracked {
                    name,
                    image,
                    id: None,
                })
            })
        },
    )
}

fn full_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn filters(entries: &[Tracked<'_>]) -> Result<Vec<String>, SandboxError> {
    if !(1..=128).contains(&entries.len()) {
        return Err(SandboxError::Limits);
    }
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut args = vec![
        "ps".into(),
        "--all".into(),
        "--no-trunc".into(),
        "--format".into(),
        FORMAT.into(),
    ];
    for entry in entries {
        if !entry.image.strip_prefix("sha256:").is_some_and(full_digest) {
            return Err(SandboxError::Image);
        }
        if !entry
            .name
            .strip_prefix("renovo-")
            .is_some_and(|s| s.len() == 24 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            || !names.insert(entry.name)
            || entry
                .id
                .is_some_and(|id| !full_digest(id) || !ids.insert(id))
        {
            return Err(SandboxError::Command);
        }
        // Podman treats repeated filters on the same key as alternatives.
        // No operator-supplied regular expressions or unfiltered listing.
        args.push(format!("--filter=name=^{}$", entry.name));
    }
    Ok(args)
}

fn parse(entries: &[Tracked<'_>], bytes: &[u8]) -> Result<Vec<Observation>, SandboxError> {
    const INVALID: SandboxError = SandboxError::Failed;
    let positions: BTreeMap<_, _> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.name, i))
        .collect();
    let mut observations: Vec<_> = entries.iter().map(|_| Observation::Absent).collect();
    let mut seen = BTreeSet::new();
    let text = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
    for line in text.lines() {
        let mut fields = line.split_ascii_whitespace();
        let id = fields.next().ok_or(INVALID)?;
        let image = fields.next().ok_or(INVALID)?;
        let name = fields.next().ok_or(INVALID)?;
        let state = match fields.next().ok_or(INVALID)? {
            "running" => State::Running,
            "paused" => State::Paused,
            "exited" | "stopped" => State::Exited,
            "created" | "configured" | "removing" | "stopping" | "unknown" => State::OtherPresent,
            _ => return Err(INVALID),
        };
        let index = *positions.get(name).ok_or(INVALID)?;
        let entry = entries[index];
        if fields.next().is_some()
            || !full_digest(id)
            || !seen.insert(id)
            || observations[index] != Observation::Absent
            || entry.image.strip_prefix("sha256:")
                != Some(image.strip_prefix("sha256:").unwrap_or(image))
            || entry.id.is_some_and(|expected| expected != id)
            || entries.iter().any(|e| e.id == Some(id) && e.name != name)
        {
            return Err(INVALID);
        }
        observations[index] = Observation::Present {
            id: id.to_owned(),
            state,
        };
    }
    Ok(observations)
}

/// One batched listing after rootless-v2 preflight. Results follow the
/// supplied order. Presence alone cannot establish that a job is abandoned.
pub fn inspect_registered(entries: &[Tracked<'_>]) -> Result<Vec<Observation>, SandboxError> {
    let deadline = Instant::now() + DEADLINE;
    let args = filters(entries)?;
    let cancel = Cancellation::default();
    let mut info = podman();
    info.args(["info", "--format", "json"]);
    check_host(&supervisor::supervise(
        info,
        deadline,
        &cancel,
        None,
        1024 * 1024,
    )?)?;
    let mut list = podman();
    list.args(args);
    let bytes = supervisor::supervise(list, deadline, &cancel, None, entries.len() * ROW_LIMIT)?;
    parse(entries, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "renovo-aabbccddeeff001122334455";
    const B: &str = "renovo-BBccddeeff00112233445566";

    #[test]
    fn exact_filters_only_and_no_unscoped_inventory() {
        let image = format!("sha256:{}", "a".repeat(64));
        let known = "b".repeat(64);
        let entry = Tracked {
            name: A,
            image: &image,
            id: Some(&known),
        };
        let other = Tracked {
            name: B,
            id: None,
            ..entry
        };
        let query = filters(&[entry, other]).unwrap();
        assert_eq!(
            query[0..5],
            ["ps", "--all", "--no-trunc", "--format", FORMAT]
        );
        assert_eq!(
            query[5..],
            [
                format!("--filter=name=^{A}$"),
                format!("--filter=name=^{B}$")
            ]
        );
        assert!(filters(&[]).is_err());
        assert!(matches!(filters(&[entry; 129]), Err(SandboxError::Limits)));
        assert!(filters(&[entry, entry]).is_err());
        assert!(
            filters(&[
                entry,
                Tracked {
                    id: entry.id,
                    ..other
                }
            ])
            .is_err()
        );
        for name in [
            "renovo-.*",
            "--all",
            "other",
            "renovo-aabbccddeeff00112233445$",
        ] {
            assert!(filters(&[Tracked { name, ..entry }]).is_err());
        }
        assert!(
            filters(&[Tracked {
                image: "latest",
                ..entry
            }])
            .is_err()
        );
        assert!(
            filters(&[Tracked {
                id: Some("abc"),
                ..entry
            }])
            .is_err()
        );
    }

    #[test]
    fn responses_follow_ledger_order_even_when_id_was_not_recorded() {
        let digest = "1".repeat(64);
        let image = format!("sha256:{digest}");
        let known = "a".repeat(64);
        let observed = "b".repeat(64);
        let entries = [
            Tracked {
                name: A,
                image: &image,
                id: Some(&known),
            },
            Tracked {
                name: B,
                image: &image,
                id: None,
            },
        ];
        assert!(
            parse(&entries, b"")
                .unwrap()
                .iter()
                .all(|v| *v == Observation::Absent)
        );
        for (label, state) in [
            ("running", State::Running),
            ("paused", State::Paused),
            ("exited", State::Exited),
            ("configured", State::OtherPresent),
        ] {
            let rows = format!("{observed} {digest} {B} {label}\n{known} {image} {A} running\n");
            let results = parse(&entries, rows.as_bytes()).unwrap();
            assert!(
                results
                    == [
                        Observation::Present {
                            id: known.clone(),
                            state: State::Running
                        },
                        Observation::Present {
                            id: observed.clone(),
                            state
                        }
                    ]
            );
        }
        let row = format!("{observed} {image} {B} exited\n");
        let results = parse(&entries, row.as_bytes()).unwrap();
        assert!(results[0] == Observation::Absent);
        assert!(matches!(
            results[1],
            Observation::Present {
                state: State::Exited,
                ..
            }
        ));
    }

    #[test]
    fn ambiguous_or_changed_identity_invalidates_the_whole_result() {
        let image = format!("sha256:{}", "1".repeat(64));
        let known = "a".repeat(64);
        let other = "b".repeat(64);
        let entries = [
            Tracked {
                name: A,
                image: &image,
                id: Some(&known),
            },
            Tracked {
                name: B,
                image: &image,
                id: None,
            },
        ];
        let row = format!("{known} {image} {A} running\n");
        for bad in [
            row.repeat(2),
            row.replace(A, B),
            row.replace(A, "untracked"),
            row.replace(&known, &other),
            row.replace(&known, "short"),
            row.replace(&image, &other),
            row.replace("running", ""),
            row.replace("running", "invalid"),
            row.replace("running", "running extra"),
            format!("{row}\n"),
            format!("{row}{known} {image} {B} paused\n"),
        ] {
            assert!(parse(&entries, bad.as_bytes()).is_err());
        }
        assert!(parse(&entries, b"\xff").is_err());
    }

    #[test]
    fn cancelled_launch_does_not_invoke_the_recorder() {
        let cancel = Cancellation::default();
        cancel.cancel();
        let image = format!("sha256:{}", "1".repeat(64));
        let result = run_tracked_offline(
            &image,
            &["/bin/true"],
            Limits {
                memory_mib: 128,
                timeout_secs: 15,
            },
            &cancel,
            |_| panic!("unexpected registration"),
        );
        assert_eq!(result, Err(SandboxError::Cancelled));
    }
}
