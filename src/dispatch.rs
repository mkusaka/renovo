//! A trusted supervisor selects the image for each manager. Only a single
//! manifest and its existing lock are sent to any given container.
use crate::{
    Group,
    budget::Scheduler,
    isolation::{Job, jobs},
    sandbox::{Artifact, Cancellation, Limits, generate_artifact_cancellable},
};
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{collections::BTreeMap, num::NonZeroU64, sync::mpsc};

// A digest pins bytes, but JSON readers can disagree about repeated keys.
// Decode directly into the final map and reject a second name before reading
// its value. Escaped spellings compare by the same decoded string.
fn unique_map<'de, D, V>(reader: D) -> Result<BTreeMap<String, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: Deserialize<'de>,
{
    use serde::de::{Error, MapAccess, Visitor};
    use std::{collections::btree_map::Entry, fmt, marker::PhantomData};

    struct Unique<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Unique<T> {
        type Value = BTreeMap<String, T>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an object with unique keys")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut entries = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                let Entry::Vacant(slot) = entries.entry(key) else {
                    return Err(M::Error::custom("duplicate artifact input key"));
                };
                slot.insert(map.next_value()?);
            }
            Ok(entries)
        }
    }

    reader.deserialize_map(Unique::<V>(PhantomData))
}

struct Policy {
    image: String,
    memory_mib: u32,
    timeout_secs: u32,
}

impl<'de> Deserialize<'de> for Policy {
    fn deserialize<D: serde::Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            image: String,
            memory_mib: u32,
            timeout_secs: u32,
        }
        let fields: Fields = crate::unique_json::object(reader)?;
        Ok(Self {
            image: fields.image,
            memory_mib: fields.memory_mib,
            timeout_secs: fields.timeout_secs,
        })
    }
}

impl Policy {
    fn limits(&self) -> Limits {
        Limits {
            memory_mib: self.memory_mib,
            timeout_secs: self.timeout_secs,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    capacity_mib: NonZeroU64,
    workers: usize,
    #[serde(deserialize_with = "unique_map")]
    managers: BTreeMap<String, Policy>,
    #[serde(deserialize_with = "crate::unique_json::object")]
    group: Group,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
}

pub struct Runtime {
    schema: u8,
    capacity_mib: NonZeroU64,
    workers: usize,
    managers: BTreeMap<String, Policy>,
}

impl<'de> Deserialize<'de> for Runtime {
    fn deserialize<D: serde::Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            schema: u8,
            capacity_mib: NonZeroU64,
            workers: usize,
            #[serde(deserialize_with = "unique_map")]
            managers: BTreeMap<String, Policy>,
        }
        let fields: Fields = crate::unique_json::object(reader)?;
        Ok(Self {
            schema: fields.schema,
            capacity_mib: fields.capacity_mib,
            workers: fields.workers,
            managers: fields.managers,
        })
    }
}

fn validate_runtime(req: &Runtime) -> Result<(), &'static str> {
    if req.schema != 1 || !(1..=16).contains(&req.workers) {
        return Err(INVALID);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
impl Runtime {
    /// Validate every configured manager before the operator probe launches.
    pub(crate) fn deployment_profiles(&self) -> Result<Vec<(&str, &str, Limits)>, &'static str> {
        validate_runtime(self)?;
        if self.managers.is_empty() {
            return Err(INVALID);
        }
        self.managers
            .iter()
            .map(|(manager, policy)| {
                if !matches!(manager.as_str(), "npm" | "bundler" | "cargo")
                    || u64::from(policy.memory_mib) > self.capacity_mib.get()
                {
                    return Err(INVALID);
                }
                crate::sandbox::validate_policy(&policy.image, policy.limits())
                    .map_err(|_| INVALID)?;
                Ok((manager.as_str(), policy.image.as_str(), policy.limits()))
            })
            .collect()
    }
}

struct Work<'a> {
    job: Job,
    manifest: &'a str,
    previous: Option<&'a str>,
    policy: &'a Policy,
    lock: String,
}

type Files = BTreeMap<String, String>;
const BATCH_INPUT_BYTES: usize = 16 * 1024 * 1024;
const BATCH_OUTPUT_BYTES: usize = 32 * 1024 * 1024;
const INVALID: &str = "invalid artifact batch";
const FAILED: &str = "artifact batch failed";

/// Optional process-local worker reservation ceiling. Share the same value
/// between dispatchers, by reference or via `Arc`. Each group reserves
/// its declared capacity until its final worker joins. Supervisor RSS and
/// other processes require an independent service or host limit.
pub struct SupervisorBudget {
    available: AtomicU64,
}

const BUSY: &str = "supervisor capacity unavailable";

#[must_use]
pub(crate) struct BatchPermit<'a> {
    available: &'a AtomicU64,
    amount: u64,
}

impl Drop for BatchPermit<'_> {
    fn drop(&mut self) {
        // Exactly one refund for a successful checked subtraction.
        self.available.fetch_add(self.amount, Ordering::Release);
    }
}

impl SupervisorBudget {
    pub const fn new(capacity_mib: NonZeroU64) -> Self {
        Self {
            available: AtomicU64::new(capacity_mib.get()),
        }
    }

    /// A momentary observation, never an authorization to start work.
    pub fn available_mib(&self) -> u64 {
        self.available.load(Ordering::Acquire)
    }

    pub(crate) fn reserve(&self, capacity: NonZeroU64) -> Result<BatchPermit<'_>, &'static str> {
        let amount = capacity.get();
        // Unlike the per-batch FIFO there can be several admitting threads.
        self.available
            .try_update(Ordering::AcqRel, Ordering::Acquire, |left| {
                left.checked_sub(amount)
            })
            .map_err(|_| BUSY)?;
        Ok(BatchPermit {
            available: &self.available,
            amount,
        })
    }

    /// Like [generate_with_stats], with immediate refusal if another group
    /// holds too much of the shared capacity. Refused groups have zero counters.
    pub fn generate_with_stats(
        &self,
        runtime: &Runtime,
        group: &Group,
        files: &Files,
        stats: &mut DispatchStats,
    ) -> Result<Files, &'static str> {
        *stats = DispatchStats::default();
        ensure_independent(group, files)?;
        self.run_measured(runtime, group, files, stats, execute)
    }

    fn run_measured(
        &self,
        runtime: &Runtime,
        group: &Group,
        files: &Files,
        stats: &mut DispatchStats,
        execute: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
    ) -> Result<Files, &'static str> {
        let _permit = self.reserve(runtime.capacity_mib)?;
        run_measured(runtime, group, files, stats, execute)
    }

    /// Like [tracked_artifacts], reserving capacity before ledger admission.
    #[cfg(target_os = "linux")]
    pub fn tracked_artifacts(
        &self,
        input: &[u8],
        ledger: &crate::sandbox::inspection::Ledger,
    ) -> Result<Files, &'static str> {
        tracked_with_budget::<false>(
            input,
            ledger,
            &mut DispatchStats::default(),
            Some(self),
            |_, _, _| Ok(()),
        )
    }
}

pub fn artifacts(input: &[u8]) -> Result<Files, &'static str> {
    artifacts_measured(input, &mut DispatchStats::default())
}

/// Supervisor-only batch operation with redacted aggregate counters.
pub fn artifacts_measured(input: &[u8], stats: &mut DispatchStats) -> Result<Files, &'static str> {
    *stats = DispatchStats::default();
    let (runtime, group, files) = parse_request(input)?;
    generate_with_stats(&runtime, &group, &files, stats)
}

/// Run offline resolution for counters only. The cumulative output budget
/// remains charged after the coordinator drops each checked proposal.
pub fn artifact_stats(input: &[u8], stats: &mut DispatchStats) -> Result<(), &'static str> {
    run_diagnostic(input, stats, execute)
}

fn run_diagnostic(
    input: &[u8],
    stats: &mut DispatchStats,
    resolve: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
) -> Result<(), &'static str> {
    *stats = DispatchStats::default();
    let (runtime, group, files) = parse_request(input)?;
    ensure_independent(&group, &files)?;
    collect_admitted(&runtime, &group, &files, stats, |_| Ok(()), resolve, drop)?;
    Ok(())
}

/// A complete diagnostic run. Samples are sorted numerically, with no
/// paths or job identifiers. Peaks on different workers need not coincide.
#[derive(serde::Serialize)]
pub struct MemoryReport {
    pub schema: u8,
    pub stats: DispatchStats,
    pub largest_worker_peak_bytes: u64,
    pub workers: Vec<crate::sandbox::WorkerMemory>,
}

/// Launch normal offline jobs, require a validated cgroup sample from each
/// successful worker, and discard all proposed files before returning.
pub fn artifact_memory(input: &[u8]) -> Result<MemoryReport, &'static str> {
    let mut stats = DispatchStats::default();
    let samples = std::sync::Mutex::new(Vec::new());
    let measure = |work: &Work<'_>, signal: &Cancellation| {
        let (artifact, sample) = crate::sandbox::generate_artifact_memory(
            &work.policy.image,
            &work.job,
            work.manifest,
            work.previous,
            work.policy.limits(),
            signal,
        )
        .map_err(|_| FAILED)?;
        samples.lock().map_err(|_| FAILED)?.push(sample);
        Ok(artifact)
    };
    run_diagnostic(input, &mut stats, measure)?;
    let mut workers = samples.into_inner().map_err(|_| FAILED)?;
    if workers.len() != stats.queued_jobs || stats.accepted_jobs != stats.queued_jobs {
        return Err(FAILED);
    }
    workers.sort_unstable_by_key(|s| (s.peak_bytes, s.maximum_bytes));
    let largest_worker_peak_bytes = workers.last().ok_or(FAILED)?.peak_bytes;
    Ok(MemoryReport {
        schema: 1,
        stats,
        largest_worker_peak_bytes,
        workers,
    })
}

fn parse_request(input: &[u8]) -> Result<(Runtime, Group, Files), &'static str> {
    if input.len() > BATCH_INPUT_BYTES {
        return Err(INVALID);
    }
    let request: Request = crate::unique_json::from_object(input).map_err(|_| INVALID)?;
    let runtime = Runtime {
        schema: request.schema,
        capacity_mib: request.capacity_mib,
        workers: request.workers,
        managers: request.managers,
    };
    Ok((runtime, request.group, request.files))
}

/// Dispatch one batch with a fresh supervisor-owned launch ledger.
#[cfg(target_os = "linux")]
pub fn tracked_artifacts(
    input: &[u8],
    ledger: &crate::sandbox::inspection::Ledger,
) -> Result<Files, &'static str> {
    let mut stats = DispatchStats::default();
    tracked_after::<false>(input, ledger, &mut stats, |_, _, _| Ok(()))
}

#[cfg(target_os = "linux")]
pub(crate) fn tracked_after<const PINNED: bool>(
    input: &[u8],
    ledger: &crate::sandbox::inspection::Ledger,
    stats: &mut DispatchStats,
    authorize: impl FnOnce(&Group, &Files, &Cancellation) -> Result<(), &'static str>,
) -> Result<Files, &'static str> {
    tracked_with_budget::<PINNED>(input, ledger, stats, None, authorize)
}

#[cfg(target_os = "linux")]
fn tracked_with_budget<const PINNED: bool>(
    input: &[u8],
    ledger: &crate::sandbox::inspection::Ledger,
    stats: &mut DispatchStats,
    budget: Option<&SupervisorBudget>,
    authorize: impl FnOnce(&Group, &Files, &Cancellation) -> Result<(), &'static str>,
) -> Result<Files, &'static str> {
    let (runtime, group, files) = parse_request(input)?;
    ensure_independent(&group, &files)?;
    let _permit = budget
        .map(|cap| cap.reserve(runtime.capacity_mib))
        .transpose()?;
    let batch = ledger.reserve_dispatch().map_err(|error| match error {
        crate::sandbox::SandboxError::Command => "launch ledger already used",
        _ => FAILED,
    })?;
    run_admitted(
        &runtime,
        &group,
        &files,
        stats,
        |signal| authorize(&group, &files, signal),
        |w, signal| {
            crate::sandbox::inspection::generate_recorded::<PINNED>(
                &w.policy.image,
                &w.job,
                w.manifest,
                w.previous,
                w.policy.limits(),
                signal,
                |entry| batch.record(entry),
            )
            .map_err(|_| FAILED)
        },
    )
}

/// Aggregate measurements for one dispatch. Reservation weights are the
/// configured worker limits, not measured resident memory. No job identifiers,
/// file contents, image names or environment values are collected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct DispatchStats {
    /// The full queue is admitted before any workers start.
    pub queued_jobs: usize,
    pub queued_mib: u64,
    /// Work left in the FIFO when the supervisor stopped dispatching.
    pub pending_jobs: usize,
    pub pending_mib: u64,
    pub peak_reserved_mib: u64,
    pub peak_outstanding_jobs: usize,
    /// Times the FIFO head did not fit while a worker slot was free.
    pub budget_stalls: usize,
    /// Number of validated outputs before completion or batch failure.
    pub accepted_jobs: usize,
    /// All permits must be returned after the scoped workers join.
    pub reserved_at_exit_mib: u64,
}

fn ensure_independent(group: &Group, files: &Files) -> Result<(), &'static str> {
    crate::workspace::ensure_independent(files, group.updates.iter().map(|u| u.dep.file.as_str()))
        .map_err(|_| INVALID)
}

fn execute(w: &Work<'_>, signal: &Cancellation) -> Result<Artifact, &'static str> {
    generate_artifact_cancellable(
        &w.policy.image,
        &w.job,
        w.manifest,
        w.previous,
        w.policy.limits(),
        signal,
    )
    .map_err(|_| FAILED)
}

pub fn generate(runtime: &Runtime, group: &Group, files: &Files) -> Result<Files, &'static str> {
    ensure_independent(group, files)?;
    run(runtime, group, files, execute)
}

/// Reset the counters, execute the same checks as [generate], then retain
/// aggregate measurements even if an admitted batch fails. Invalid preflight
/// leaves all counters at zero.
pub fn generate_with_stats(
    runtime: &Runtime,
    group: &Group,
    files: &Files,
    stats: &mut DispatchStats,
) -> Result<Files, &'static str> {
    *stats = DispatchStats::default();
    ensure_independent(group, files)?;
    run_measured(runtime, group, files, stats, execute)
}

fn run(
    req: &Runtime,
    group: &Group,
    originals: &Files,
    execute: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
) -> Result<Files, &'static str> {
    run_measured(
        req,
        group,
        originals,
        &mut DispatchStats::default(),
        execute,
    )
}

fn run_measured(
    req: &Runtime,
    group: &Group,
    originals: &Files,
    stats: &mut DispatchStats,
    execute: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
) -> Result<Files, &'static str> {
    run_admitted(req, group, originals, stats, |_| Ok(()), execute)
}

/// Apply the same structural and reservation checks as dispatch without
/// admitting a credential, preparing a launcher or starting a thread.
#[cfg(target_os = "linux")]
pub(crate) fn checked_inputs(input: &[u8]) -> Result<(Group, Files), &'static str> {
    let (runtime, group, files) = parse_request(input)?;
    ensure_independent(&group, &files)?;
    admission_queue(&runtime, &group, &files)?;
    Ok((group, files))
}

fn admission_queue<'a>(
    req: &'a Runtime,
    group: &Group,
    originals: &'a Files,
) -> Result<(Scheduler<Work<'a>>, u64), &'static str> {
    validate_runtime(req)?;
    if group.updates.is_empty() {
        return Err(INVALID);
    }
    let partitions = jobs(group).map_err(|_| INVALID)?;
    if partitions.len() > 128 {
        return Err(INVALID);
    }
    let mut queue = Scheduler::with_pending_capacity(req.capacity_mib, partitions.len());
    let mut queued_mib = 0;
    let mut input_left = BATCH_INPUT_BYTES;
    for job in partitions {
        let policy = req.managers.get(&job.manager).ok_or(INVALID)?;
        let memory = NonZeroU64::new(policy.memory_mib.into()).ok_or(INVALID)?;
        // Check the whole batch before even the first worker can launch.
        // Keep runtime policy errors opaque, as in the single-job launcher.
        crate::sandbox::validate_policy(&policy.image, policy.limits()).map_err(|_| FAILED)?;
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
        // Typed callers can bypass the serialized request limit. Charge
        // each selected manifest and prior lock once, before authorization.
        let bytes = crate::sandbox::worker_input_bytes(manifest, previous).map_err(|_| INVALID)?;
        input_left = input_left.checked_sub(bytes).ok_or(INVALID)?;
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
        queued_mib += memory.get();
    }
    Ok((queue, queued_mib))
}

fn run_admitted(
    req: &Runtime,
    group: &Group,
    originals: &Files,
    stats: &mut DispatchStats,
    authorize: impl FnOnce(&Cancellation) -> Result<(), &'static str>,
    execute: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
) -> Result<Files, &'static str> {
    collect_admitted(
        req,
        group,
        originals,
        stats,
        authorize,
        execute,
        std::convert::identity,
    )
}

// Apply the output policy on the coordinator only after path and budget
// checks. Diagnostics retain just the keys needed for duplicate detection.
fn collect_admitted<T>(
    req: &Runtime,
    group: &Group,
    originals: &Files,
    stats: &mut DispatchStats,
    authorize: impl FnOnce(&Cancellation) -> Result<(), &'static str>,
    execute: impl Fn(&Work<'_>, &Cancellation) -> Result<Artifact, &'static str> + Sync,
    mut retain: impl FnMut(String) -> T,
) -> Result<BTreeMap<String, T>, &'static str> {
    let (mut queue, queued_mib) = admission_queue(req, group, originals)?;
    let signal = Cancellation::with_output_limit(BATCH_OUTPUT_BYTES);
    // Run the optional group-level metadata check after structural and
    // resource validation but before reserving or launching any worker.
    authorize(&signal)?;
    *stats = DispatchStats {
        queued_jobs: queue.pending(),
        pending_jobs: queue.pending(),
        queued_mib,
        pending_mib: queued_mib,
        ..DispatchStats::default()
    };
    let mut files = BTreeMap::new();
    // Also check completed files, even for injected executors that do
    // not stream through the production sandbox supervisor.
    let mut remaining = BATCH_OUTPUT_BYTES;
    let outcome = std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let mut active = 0;
        while active > 0 || queue.pending() > 0 {
            while active < req.workers && !signal.is_cancelled() {
                let Some((work, permit)) = queue.dispatch() else {
                    if queue.pending() > 0 {
                        stats.budget_stalls += 1;
                    }
                    break;
                };
                // Only this supervisor releases completed permits. Sampling
                // after dispatch therefore sees the exact charged weight.
                stats.peak_reserved_mib = stats
                    .peak_reserved_mib
                    .max(req.capacity_mib.get() - queue.available());
                let weight = u64::from(work.policy.memory_mib);
                let sender = tx.clone();
                let call = &execute;
                let stop = &signal;
                let result = std::thread::Builder::new().spawn_scoped(scope, move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        if stop.is_cancelled() {
                            return Err(FAILED);
                        }
                        call(&work, stop)
                    }))
                    .unwrap_or(Err(FAILED));
                    if result.is_err() {
                        stop.cancel();
                    }
                    let _ = sender.send((work.lock, result, permit));
                });
                if result.is_err() {
                    signal.cancel();
                    return Err(FAILED);
                }
                active += 1;
                stats.pending_jobs -= 1;
                stats.pending_mib -= weight;
                stats.peak_outstanding_jobs = stats.peak_outstanding_jobs.max(active);
            }
            if active == 0 {
                return Err(FAILED);
            }
            let (lock, result, permit) = rx.recv().map_err(|_| FAILED)?;
            drop(permit);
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
            files.insert(lock, retain(artifact.content));
            stats.accepted_jobs += 1;
        }
        Ok(files)
    });
    stats.reserved_at_exit_mib = req.capacity_mib.get() - queue.available();
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn image(hex: &str) -> String {
        format!("sha256:{}", hex.repeat(64))
    }

    fn batch() -> Request {
        let updates=[("npm","web/package.json"),("bundler","api/Gemfile")].map(|(manager,file)|json!({
            "dep":{"name":"widget","manager":manager,"datasource":manager,"file":file,"current":"1.0.0"},
            "next":"1.1.0"
        }));
        let policy = |hex: &str| json!({"memory_mib":128,"timeout_secs":5,"image":image(hex)});
        serde_json::from_value(json!({"schema":1,"workers":2,"capacity_mib":128,
            "managers":{"npm":policy("a"),"bundler":policy("b")},
            "group":{"name":"weekly","updates":updates},
            "files":{"web/package.json":"web","api/Gemfile":"api","web/package-lock.json":"before"}
        }))
        .unwrap()
    }

    #[test]
    fn worker_policy_names_must_be_unique_after_json_decoding() {
        let policy = |id: &str| json!({"image":image(id),"memory_mib":128,"timeout_secs":30});
        let valid = json!({
            "schema":1,"workers":1,"capacity_mib":128,"managers":{"npm":policy("a")}
        })
        .to_string();
        assert!(serde_json::from_str::<Runtime>(&valid).is_ok());
        for alias in ["npm", r"n\u0070m"] {
            let extra = format!(r#""{alias}":{},"npm":"#, policy("b"));
            let ambiguous = valid.replace(r#""npm":"#, &extra);
            assert!(serde_json::from_str::<Runtime>(&ambiguous).is_err());
        }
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
                    assert_eq!(w.policy.image, image("a"));
                    assert_eq!(w.previous, Some("before"));
                }
                "bundler" => {
                    assert_eq!(w.policy.image, image("b"));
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

    fn weighted() -> (Runtime, Group, Files) {
        // Sorted partitions are Bundler (128), Cargo (192), npm (64).
        let mut request = batch();
        let mut cargo = request.group.updates[0].clone();
        cargo.dep.file = "tool/Cargo.toml".to_owned();
        cargo.dep.manager = "cargo".to_owned();
        cargo.dep.datasource = "crate".to_owned();
        request.group.updates.push(cargo);
        request
            .files
            .insert("tool/Cargo.toml".to_owned(), "tool".to_owned());
        request.managers.insert(
            "cargo".into(),
            Policy {
                memory_mib: 192,
                timeout_secs: 5,
                image: image("c"),
            },
        );
        request.managers.get_mut("npm").unwrap().memory_mib = 64;
        (
            Runtime {
                schema: 1,
                capacity_mib: NonZeroU64::new(192).unwrap(),
                workers: 3,
                managers: request.managers,
            },
            request.group,
            request.files,
        )
    }

    #[test]
    fn malformed_final_policy_prevents_all_launches_and_reservations() {
        let (mut runtime, group, files) = weighted();
        // Even the largest invalid memory value would fit the scheduler.
        runtime.capacity_mib = NonZeroU64::new(8192).unwrap();
        for (id, memory_mib, timeout_secs) in [
            ("latest".to_owned(), 64, 1),
            (image("F"), 64, 1),
            (image("x"), 64, 1),
            (format!("{}a", image("a")), 64, 1),
            (image("a"), 63, 1),
            (image("a"), 4097, 1),
            (image("a"), 64, 0),
            (image("a"), 64, 601),
        ] {
            runtime.managers.insert(
                "npm".into(),
                Policy {
                    image: id,
                    memory_mib,
                    timeout_secs,
                },
            );
            let mut stats = DispatchStats::default();
            let calls = std::sync::atomic::AtomicUsize::new(0);
            let result = run_admitted(
                &runtime,
                &group,
                &files,
                &mut stats,
                |_| panic!("metadata gate reached before policy validation"),
                |_, _| {
                    calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    Err(FAILED)
                },
            );
            assert_eq!(calls.into_inner(), 0);
            assert_eq!(result, Err(FAILED));
            assert_eq!(stats, DispatchStats::default());
        }
    }

    #[test]
    fn selected_input_budget_is_atomic_across_managers_and_previous_locks() {
        let (runtime, group, mut files) = weighted();
        let max = BATCH_INPUT_BYTES / 2;
        let reject = |files: &Files| {
            let mut stats = DispatchStats::default();
            let result = run_admitted(
                &runtime,
                &group,
                files,
                &mut stats,
                |_| panic!("oversized batch reached authorization"),
                |_, _| panic!("oversized batch launched a worker"),
            );
            assert_eq!(result, Err(INVALID));
            assert_eq!(stats.queued_jobs, 0);
            assert_eq!(stats.peak_reserved_mib, 0);
        };
        for file in ["web/package.json", "web/package-lock.json"] {
            let old = files.insert(file.into(), "x".repeat(max + 1)).unwrap();
            reject(&files);
            files.insert(file.into(), old);
        }
        files.insert("api/Gemfile".into(), "x".repeat(max));
        files.insert("web/package-lock.json".into(), "x".repeat(max - 7));
        files.insert("other/package-lock.json".into(), "unselected".into());
        // The remaining two manifests are "web" and "tool".
        assert!(admission_queue(&runtime, &group, &files).is_ok());
        files.get_mut("web/package-lock.json").unwrap().push('x');
        reject(&files);
    }

    #[test]
    fn serialized_input_budget_includes_the_entire_envelope() {
        let body = br#"{"schema":1,"workers":1,"capacity_mib":64,"managers":{},
            "group":{"name":"test","updates":[]},"files":{}}"#;
        let mut request = body.to_vec();
        request.resize(BATCH_INPUT_BYTES + 1, b' ');
        assert!(parse_request(&request[..BATCH_INPUT_BYTES]).is_ok());
        assert!(matches!(parse_request(&request), Err(INVALID)));
    }

    #[test]
    fn exact_policy_boundaries_are_admitted() {
        let (mut runtime, group, files) = weighted();
        runtime.capacity_mib = NonZeroU64::new(8192).unwrap();
        for (memory_mib, timeout_secs) in [(64, 1), (4096, 600)] {
            let policy = runtime.managers.get_mut("npm").unwrap();
            policy.memory_mib = memory_mib;
            policy.timeout_secs = timeout_secs;
            let result = run(&runtime, &group, &files, |work, _| {
                Ok(Artifact {
                    path: work.lock.clone(),
                    content: "proposal".into(),
                })
            })
            .unwrap();
            assert_eq!(result.len(), 3);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reentrant_dispatch_cannot_authorize_a_second_batch_on_an_empty_ledger() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let ledger = crate::sandbox::inspection::Ledger::open(dir.path()).unwrap();
        let input = serde_json::to_vec(&json!({
            "schema":1,"workers":1,"capacity_mib":128,
            "managers":{"npm":{"image":image("a"),"memory_mib":128,"timeout_secs":5}},
            "group":{"name":"demo","updates":[{"next":"1.1.0","dep":{
                "name":"leaf","current":"1.0.0","manager":"npm","datasource":"npm",
                "file":"package.json"
            }}]},
            "files":{"package.json":r#"{"dependencies":{"leaf":"1.0.0"}}"#}
        }))
        .unwrap();
        let budget = SupervisorBudget::new(NonZeroU64::new(128).unwrap());
        let held = budget.reserve(NonZeroU64::MIN).unwrap();
        let mut denied = DispatchStats::default();
        let result =
            tracked_with_budget::<true>(&input, &ledger, &mut denied, Some(&budget), |_, _, _| {
                panic!("unfunded dispatch entered authorization")
            });
        assert_eq!(result, Err(BUSY));
        assert_eq!(denied, DispatchStats::default());
        assert_eq!(budget.tracked_artifacts(&input, &ledger), Err(BUSY));
        let (runtime, group, files) = parse_request(&input).unwrap();
        denied.accepted_jobs = 1;
        assert_eq!(
            budget.generate_with_stats(&runtime, &group, &files, &mut denied),
            Err(BUSY)
        );
        assert_eq!(denied, DispatchStats::default());
        assert!(ledger.entries().unwrap().is_empty());
        drop(held);
        // No launch occurred, so a fresh admission is possible after
        // the first authorization returns its denial.
        for _ in 0..2 {
            let mut stats = DispatchStats::default();
            let result = tracked_after::<true>(&input, &ledger, &mut stats, |_, _, _| {
                let mut nested = DispatchStats::default();
                let competing = tracked_after::<false>(&input, &ledger, &mut nested, |_, _, _| {
                    panic!("second group entered authorization")
                });
                assert_eq!(competing, Err(FAILED));
                assert_eq!(nested, DispatchStats::default());
                Err("denied")
            });
            assert_eq!(result, Err("denied"));
            assert_eq!(stats, DispatchStats::default());
            assert!(ledger.entries().unwrap().is_empty());
        }
    }

    #[test]
    fn diagnostic_retains_only_counters_and_resets_them_before_parsing() {
        let input = serde_json::to_vec(&json!({
            "schema":1,"workers":1,"capacity_mib":128,
            "managers":{"npm":{"image":image("a"),"memory_mib":128,"timeout_secs":5}},
            "group":{"name":"demo","updates":[{"next":"1.1.0","dep":{
                "name":"leaf","current":"1.0.0","manager":"npm","datasource":"npm",
                "file":"package.json"
            }}]},
            "files":{"package.json":"{}"}
        }))
        .unwrap();
        let mut stats = DispatchStats::default();
        let result = run_diagnostic(&input, &mut stats, |work, _| {
            Ok(Artifact {
                path: work.lock.clone(),
                content: "synthetic".into(),
            })
        });
        assert_eq!(result, Ok(()));
        assert_eq!(stats.accepted_jobs, 1);
        assert_eq!(stats.reserved_at_exit_mib, 0);
        assert_eq!(artifact_stats(b"{}", &mut stats), Err(INVALID));
        assert_eq!(stats, DispatchStats::default());
    }

    #[test]
    fn measurement_releases_each_accepted_payload_before_next_serial_job() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let (runtime, group, files) = weighted();
        let mut stats = DispatchStats::default();
        let released = AtomicUsize::new(0);
        let started = AtomicUsize::new(0);
        let keys = collect_admitted(
            &runtime,
            &group,
            &files,
            &mut stats,
            |_| Ok(()),
            |work, _| {
                let index = started.fetch_add(1, Ordering::SeqCst);
                assert_eq!(released.load(Ordering::SeqCst), index);
                Ok(Artifact {
                    path: work.lock.clone(),
                    content: "payload".repeat(8192),
                })
            },
            |bytes| {
                assert_eq!(bytes.len(), 7 * 8192);
                drop(bytes);
                released.fetch_add(1, Ordering::SeqCst);
            },
        )
        .unwrap();
        assert_eq!(released.into_inner(), 3);
        assert_eq!(stats.accepted_jobs, 3);
        assert_eq!(keys.len(), 3);
    }

    #[test]
    fn heavier_fifo_head_is_not_bypassed_by_a_smaller_job() {
        use std::sync::Mutex;
        let (runtime, group, files) = weighted();
        let order = Mutex::new(Vec::new());
        let mut stats = DispatchStats::default();
        let output = run_measured(&runtime, &group, &files, &mut stats, |work, _| {
            order.lock().unwrap().push(work.job.manager.clone());
            Ok(Artifact {
                path: work.lock.clone(),
                content: "proposal".into(),
            })
        })
        .unwrap();
        assert_eq!(output.len(), 3);
        assert_eq!(*order.lock().unwrap(), ["bundler", "cargo", "npm"]);
        assert_eq!(
            stats,
            DispatchStats {
                queued_jobs: 3,
                queued_mib: 384,
                peak_reserved_mib: 192,
                peak_outstanding_jobs: 1,
                budget_stalls: 2,
                accepted_jobs: 3,
                ..DispatchStats::default()
            }
        );
    }

    #[test]
    fn full_parallel_weight_is_reserved_even_for_immediate_results() {
        let (mut runtime, group, files) = weighted();
        runtime.capacity_mib = NonZeroU64::new(384).unwrap();
        let mut stats = DispatchStats::default();
        run_measured(&runtime, &group, &files, &mut stats, |work, signal| {
            assert_eq!(signal.remaining_output_bytes(), Some(32 * 1024 * 1024));
            Ok(Artifact {
                path: work.lock.clone(),
                content: String::new(),
            })
        })
        .unwrap();
        assert_eq!(stats.peak_reserved_mib, 384);
        assert_eq!(stats.peak_outstanding_jobs, 3);
        assert_eq!(stats.budget_stalls, 0);
        assert_eq!(stats.reserved_at_exit_mib, 0);
        runtime.schema = 0;
        assert_eq!(
            generate_with_stats(&runtime, &group, &files, &mut stats),
            Err(INVALID)
        );
        assert_eq!(stats, DispatchStats::default());
    }

    #[test]
    fn failed_validation_discards_success_and_leaves_tail_unstarted() {
        let (mut runtime, group, files) = weighted();
        runtime.workers = 1;
        let mut stats = DispatchStats::default();
        let output = run_measured(&runtime, &group, &files, &mut stats, |work, _| {
            let path = if work.job.manager == "cargo" {
                "unexpected".to_owned()
            } else {
                work.lock.clone()
            };
            Ok(Artifact {
                path,
                content: String::new(),
            })
        });
        assert_eq!(output, Err(FAILED));
        assert_eq!(stats.accepted_jobs, 1);
        assert_eq!((stats.pending_jobs, stats.pending_mib), (1, 64));
        assert_eq!(stats.reserved_at_exit_mib, 0);
        assert_eq!(stats.budget_stalls, 0);
    }

    #[test]
    fn concurrent_reservations_cannot_wrap_or_overdraw_the_budget() {
        let budget = SupervisorBudget::new(NonZeroU64::MAX);
        let amount = NonZeroU64::new(u64::MAX / 2 + 1).unwrap();
        let attempts = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| budget.reserve(amount)))
                .collect();
            handles
                .into_iter()
                .map(|task| task.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(attempts.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(budget.available_mib(), u64::MAX / 2);
        assert!(matches!(budget.reserve(NonZeroU64::MAX), Err(BUSY)));
        drop(attempts);
        let all = budget.reserve(NonZeroU64::MAX).unwrap();
        assert_eq!(budget.available_mib(), 0);
        drop(all);
        assert_eq!(budget.available_mib(), u64::MAX);
    }

    #[cfg(panic = "unwind")]
    #[test]
    fn coordinator_unwind_returns_its_reservation() {
        let budget = SupervisorBudget::new(NonZeroU64::MIN);
        let result = std::panic::catch_unwind(|| {
            let _held = budget.reserve(NonZeroU64::MIN).unwrap();
            panic!("synthetic interruption");
        });
        assert!(result.is_err());
        assert_eq!(budget.available_mib(), 1);
    }

    #[test]
    fn two_live_groups_hold_capacity_until_their_own_workers_join() {
        use std::sync::{Mutex, atomic::AtomicBool};
        use std::time::Duration;
        let (runtime, group, files) = weighted();
        let budget = SupervisorBudget::new(NonZeroU64::new(384).unwrap());
        let (started, wait) = mpsc::sync_channel(1);
        let (resume, proceed) = mpsc::sync_channel(1);
        let proceed = Mutex::new(proceed);
        let first = AtomicBool::new(true);
        let output = |work: &Work<'_>| {
            Ok(Artifact {
                path: work.lock.clone(),
                content: String::new(),
            })
        };
        std::thread::scope(|scope| {
            let busy = scope.spawn(|| {
                let mut stats = DispatchStats::default();
                budget
                    .run_measured(&runtime, &group, &files, &mut stats, |work, _| {
                        if first.swap(false, Ordering::Relaxed) {
                            started.send(()).unwrap();
                            proceed
                                .lock()
                                .unwrap()
                                .recv_timeout(Duration::from_secs(20))
                                .unwrap();
                        }
                        output(work)
                    })
                    .unwrap();
                stats
            });
            wait.recv_timeout(Duration::from_secs(20)).unwrap();
            assert_eq!(budget.available_mib(), 192);
            let mut stats = DispatchStats::default();
            budget
                .run_measured(&runtime, &group, &files, &mut stats, |work, _| {
                    assert_eq!(budget.available_mib(), 0);
                    assert!(matches!(budget.reserve(NonZeroU64::MIN), Err(BUSY)));
                    output(work)
                })
                .unwrap();
            assert_eq!(budget.available_mib(), 192);
            resume.send(()).unwrap();
            assert_eq!(busy.join().unwrap(), stats);
            assert_eq!(stats.accepted_jobs, 3);
        });
        assert_eq!(budget.available_mib(), 384);
    }

    #[test]
    fn failed_resolution_cancels_an_active_peer_before_return() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};
        let (mut runtime, group, files) = weighted();
        runtime.capacity_mib = NonZeroU64::new(320).unwrap();
        runtime.workers = 2;
        let mut stats = DispatchStats::default();
        let observed = AtomicBool::new(false);
        let (started, ready) = mpsc::sync_channel(1);
        let ready = std::sync::Mutex::new(ready);
        let budget = SupervisorBudget::new(runtime.capacity_mib);
        let result = budget.run_measured(&runtime, &group, &files, &mut stats, |work, signal| {
            if work.job.manager == "cargo" {
                started.send(()).map_err(|_| FAILED)?;
                let deadline = Instant::now() + Duration::from_secs(10);
                while !signal.is_cancelled() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                observed.store(
                    signal.is_cancelled() && budget.available_mib() == 0,
                    Ordering::Release,
                );
            } else {
                ready
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .map_err(|_| FAILED)?;
            }
            Err(FAILED)
        });
        assert!(result.is_err());
        assert_eq!(budget.available_mib(), 320);
        assert!(observed.load(Ordering::Acquire));
        assert_eq!((stats.pending_jobs, stats.pending_mib), (1, 64));
        assert_eq!(stats.peak_outstanding_jobs, 2);
        assert_eq!(stats.peak_reserved_mib, 320);
        assert_eq!(stats.accepted_jobs, 0);
        assert_eq!(stats.reserved_at_exit_mib, 0);
    }
}
