//! Single-host Linux approval inbox. Directory locking keeps the lock inode
//! stable across atomic replacements of the state file. The trusted supervisor
//! must control the directory and all ancestors for the store's lifetime.
use super::{Approval, Dashboard, MAX_BODY, TrustedIssue, VerifiedEdit, issue_revision, revision};
use crate::{Group, reconcile::key};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error as _, SeqAccess, Visitor},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const FILE: &str = "dashboard-v1.json";
const LIMIT: u64 = 4 * 1024 * 1024;
const MAX_REVISIONS: usize = 4096;

// A set on disk represents one observation per value. Reject repeated
// entries before collection can silently collapse the stored history.
fn distinct<'de, T: Deserialize<'de> + Ord, D: Deserializer<'de>, const N: usize>(
    reader: D,
) -> Result<BTreeSet<T>, D::Error> {
    struct Entries<T, const N: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de> + Ord, const N: usize> Visitor<'de> for Entries<T, N> {
        type Value = BTreeSet<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a bounded set of unique observations")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut set = BTreeSet::new();
            while let Some(value) = seq.next_element()? {
                if set.len() == N || !set.insert(value) {
                    return Err(A::Error::custom("invalid dashboard set"));
                }
            }
            Ok(set)
        }
    }
    reader.deserialize_seq(Entries::<T, N>(std::marker::PhantomData))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Storage,
    InvalidState,
    Conflict,
    Rejected,
    Full,
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Storage
    }
}

/// Each directory must belong to one platform installation and base branch.
pub struct Store {
    directory: PathBuf,
    owner: u32,
    repository_id: u64,
    issue_number: u64,
}

/// Independently rechecked by the supervisor for this issue and installation.
/// The ledger can only remove these claims, never construct them.
pub struct VerifiedApproval<'a> {
    pub actor_id: u64,
    pub revision: &'a str,
    pub approval: &'a Approval,
}

pub(super) type Fingerprint = [u8; 32];

// Same update ordering as lifecycle comparison. Field boundaries and row count
// are explicit even if a future manager allows a separator in a package name.
pub(super) fn fingerprint<'a>(
    name: &'a str,
    rows: impl Iterator<Item = [&'a str; 6]>,
) -> Fingerprint {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_unstable();
    let mut hash = Sha256::new();
    hash.update(b"renovo/dashboard/group/v1");
    hash.update((rows.len() as u64).to_be_bytes());
    for value in std::iter::once(name).chain(rows.into_iter().flatten()) {
        hash.update((value.len() as u64).to_be_bytes());
        hash.update(value.as_bytes());
    }
    hash.finalize().into()
}

fn identity(group: &Group) -> Fingerprint {
    fingerprint(&group.name, group.updates.iter().map(key))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grant {
    group: Fingerprint,
    actor: u64,
    revision: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    #[serde(deserialize_with = "distinct::<_, _, 256>")]
    editable: BTreeSet<Fingerprint>,
    active: Vec<Grant>,
}

impl Scope {
    fn refresh(&mut self, dashboard: &Dashboard) {
        self.editable = dashboard.boxes.iter().map(|(_, g)| identity(g)).collect();
        self.active.retain(|grant| {
            dashboard.displayed.contains(&grant.group) && !self.editable.contains(&grant.group)
        });
    }

    fn valid(&self, seen: &BTreeSet<String>) -> bool {
        let mut groups = BTreeSet::new();
        self.editable.len() + self.active.len() <= 256
            && self.active.iter().all(|g| {
                g.actor != 0
                    && seen.contains(&g.revision)
                    && !self.editable.contains(&g.group)
                    && groups.insert(g.group)
            })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    previous: String,
    actor_id: u64,
    after: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    schema: u8,
    repository_id: u64,
    issue_number: u64,
    base: String,
    canonical: String,
    current: String,
    #[serde(deserialize_with = "distinct::<_, _, MAX_REVISIONS>")]
    seen: BTreeSet<String>,
    pending: Option<Pending>,
    // Older inboxes have no trusted grant history. Require a bot refresh.
    scope: Option<Scope>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub base: String,
    pub revision: String,
    pub pending_previous_revision: Option<String>,
}

impl State {
    fn next(&mut self, expected: &str, next: &str) -> Result<(), Error> {
        if expected != self.current || !issue_revision(next) || self.seen.contains(next) {
            return Err(Error::Conflict);
        }
        if self.seen.len() >= MAX_REVISIONS {
            return Err(Error::Full);
        }
        self.seen.insert(next.to_owned());
        self.current = next.to_owned();
        Ok(())
    }
}

impl Store {
    /// This operation never initializes a ledger or creates the directory.
    pub fn open(directory: &Path, repository_id: u64, issue_number: u64) -> Result<Self, Error> {
        if repository_id == 0
            || issue_number == 0
            || !directory.is_absolute()
            || directory.canonicalize()? != directory
        {
            return Err(Error::InvalidState);
        }
        let owner = fs::metadata("/proc/self")?.uid();
        let store = Self {
            directory: directory.to_owned(),
            owner,
            repository_id,
            issue_number,
        };
        store.lock()?;
        Ok(store)
    }

    fn lock(&self) -> Result<File, Error> {
        let meta = fs::symlink_metadata(&self.directory)?;
        if !meta.is_dir() || meta.uid() != self.owner || meta.mode() & 0o7777 != 0o700 {
            return Err(Error::InvalidState);
        }
        let directory = File::open(&self.directory)?;
        directory.lock()?;
        let actual = directory.metadata()?;
        if actual.dev() != meta.dev() || actual.ino() != meta.ino() {
            return Err(Error::InvalidState);
        }
        Ok(directory)
    }

    // Only read under a fresh directory lock. A missing or corrupt ledger
    // never degrades into an empty approval history.
    fn read(&self) -> Result<State, Error> {
        let path = self.directory.join(FILE);
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file()
            || meta.uid() != self.owner
            || meta.mode() & 0o7777 != 0o600
            || meta.nlink() != 1
            || meta.len() > LIMIT
        {
            return Err(Error::InvalidState);
        }
        let mut bytes = Vec::new();
        File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(Error::InvalidState);
        }
        let state: State =
            crate::unique_json::from_object(&bytes).map_err(|_| Error::InvalidState)?;
        if state.schema != 1
            || state.repository_id != self.repository_id
            || state.issue_number != self.issue_number
            || !revision(&state.base)
            || state.canonical.len() > MAX_BODY
            || state.canonical.is_empty()
            || state.seen.len() > MAX_REVISIONS
            || !state.seen.contains(&state.current)
            || state.seen.iter().any(|r| !issue_revision(r))
            || state
                .scope
                .as_ref()
                .is_some_and(|scope| !scope.valid(&state.seen))
            || state.pending.as_ref().is_some_and(|p| {
                p.actor_id == 0
                    || p.previous == state.current
                    || !state.seen.contains(&p.previous)
                    || p.after.len() != state.canonical.len()
            })
        {
            return Err(Error::InvalidState);
        }
        Ok(state)
    }

    fn commit(&self, lock: &File, state: &State) -> Result<(), Error> {
        let bytes = serde_json::to_vec(state).map_err(|_| Error::InvalidState)?;
        if bytes.len() as u64 > LIMIT {
            return Err(Error::Full);
        }
        let mut temp = NamedTempFile::new_in(&self.directory)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(self.directory.join(FILE))
            .map_err(|_| Error::Storage)?;
        // If this fails the replacement may already be visible. Re-open and
        // inspect the checkpoint rather than guessing whether to retry.
        lock.sync_all()?;
        Ok(())
    }

    /// Record the initial bot-authored revision exactly once.
    pub fn initialize(&self, posted: &str, dashboard: &Dashboard) -> Result<(), Error> {
        let lock = self.lock()?;
        match fs::symlink_metadata(self.directory.join(FILE)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) => return Err(Error::Conflict),
        }
        if !issue_revision(posted) {
            return Err(Error::Rejected);
        }
        let mut scope = Scope::default();
        scope.refresh(dashboard);
        self.commit(
            &lock,
            &State {
                schema: 1,
                repository_id: self.repository_id,
                issue_number: self.issue_number,
                base: dashboard.base.clone(),
                canonical: dashboard.body.clone(),
                current: posted.into(),
                seen: BTreeSet::from([posted.into()]),
                pending: None,
                scope: Some(scope),
            },
        )
    }

    pub fn checkpoint(&self) -> Result<Checkpoint, Error> {
        let _lock = self.lock()?;
        let state = self.read()?;
        Ok(Checkpoint {
            base: state.base,
            revision: state.current,
            pending_previous_revision: state.pending.map(|p| p.previous),
        })
    }

    fn matches(&self, state: &State, dashboard: &Dashboard, issue: &TrustedIssue<'_>) -> bool {
        self.repository_id == issue.repository_id
            && self.issue_number == issue.issue_number
            && state.base == dashboard.base
            && state.canonical == dashboard.body
    }

    /// Commit the checked edit and its actor before returning approval records.
    pub fn consume(
        &self,
        dashboard: &Dashboard,
        issue: &TrustedIssue<'_>,
        event: &VerifiedEdit<'_>,
    ) -> Result<Vec<Approval>, Error> {
        let lock = self.lock()?;
        let mut state = self.read()?;
        if state.pending.is_some() || !self.matches(&state, dashboard, issue) {
            return Err(Error::Conflict);
        }
        let approvals = dashboard
            .approvals(issue, event)
            .map_err(|_| Error::Rejected)?;
        state.next(event.previous_revision, event.revision)?;
        let scope = state.scope.as_mut().ok_or(Error::Conflict)?;
        for approval in &approvals {
            let group = identity(&approval.group);
            if !scope.editable.remove(&group) {
                return Err(Error::Conflict);
            }
            scope.active.push(Grant {
                group,
                actor: event.actor_id,
                revision: event.revision.into(),
            });
        }
        if !scope.valid(&state.seen) {
            return Err(Error::InvalidState);
        }
        state.pending = Some(Pending {
            previous: event.previous_revision.into(),
            actor_id: event.actor_id,
            after: event.after.into(),
        });
        self.commit(&lock, &state)?;
        Ok(approvals)
    }

    /// Re-derive the same pending batch after a restart. The caller must
    /// re-fetch the latest body and authorization before replaying local work.
    pub fn recover(
        &self,
        dashboard: &Dashboard,
        issue: &TrustedIssue<'_>,
        latest_body: &str,
    ) -> Result<Vec<Approval>, Error> {
        let _lock = self.lock()?;
        let state = self.read()?;
        let pending = state.pending.as_ref().ok_or(Error::Conflict)?;
        if !self.matches(&state, dashboard, issue) || pending.after != latest_body {
            return Err(Error::Conflict);
        }
        let event = VerifiedEdit {
            repository_id: self.repository_id,
            issue_number: self.issue_number,
            actor_id: pending.actor_id,
            previous_revision: &pending.previous,
            revision: &state.current,
            before: &state.canonical,
            after: &pending.after,
        };
        let scope = state.scope.as_ref().ok_or(Error::Conflict)?;
        let mut approvals = dashboard
            .approvals(issue, &event)
            .map_err(|_| Error::Rejected)?;
        approvals.retain(|a| {
            let group = identity(&a.group);
            scope.active.iter().any(|g| {
                g.revision == state.current && g.actor == pending.actor_id && g.group == group
            })
        });
        Ok(approvals)
    }

    /// Supply all independently verified approvals for a complete plan. A
    /// missing claim is retired. None means incomplete: no grants, no mutation.
    /// Serialize observations in the supervisor, including plans at the same
    /// issue revision. A later plan cannot restore a retired claim.
    pub fn retain_for_plan(
        &self,
        issue: &TrustedIssue<'_>,
        desired: Option<&[Group]>,
        verified: &[VerifiedApproval<'_>],
    ) -> Result<Vec<Approval>, Error> {
        let lock = self.lock()?;
        let mut state = self.read()?;
        if self.repository_id != issue.repository_id
            || self.issue_number != issue.issue_number
            || state.current != issue.latest_revision
        {
            return Err(Error::Conflict);
        }
        let Some(desired) = desired else {
            return Ok(Vec::new());
        };
        let base = issue.base;
        if issue.bot_id == 0 || !revision(base) || desired.len() > 256 || verified.len() > 256 {
            return Err(Error::Rejected);
        }
        let mut names = BTreeSet::new();
        let mut groups = BTreeSet::new();
        let mut remaining = 1024;
        for group in desired {
            if group.name.trim().is_empty()
                || !names.insert(&group.name)
                || group.updates.is_empty()
                || group.updates.len() > remaining
            {
                return Err(Error::Rejected);
            }
            remaining -= group.updates.len();
            if state.base == base {
                groups.insert(identity(group));
            }
        }
        let scope = state.scope.as_mut().ok_or(Error::Conflict)?;
        let old = (scope.editable.len(), scope.active.len());
        scope.editable.retain(|id| groups.contains(id));
        let mut kept = Vec::new();
        let mut valid = BTreeSet::new();
        for item in verified {
            let approval = item.approval;
            if !issue.allows(item.actor_id)
                || approval.base != base
                || approval.group.updates.len() > 1024
            {
                continue;
            }
            let group = identity(&approval.group);
            if groups.contains(&group)
                && scope.active.iter().any(|g| {
                    g.actor == item.actor_id && g.revision == item.revision && g.group == group
                })
                && valid.insert(group)
            {
                kept.push(approval.clone());
            }
        }
        scope.active.retain(|g| valid.contains(&g.group));
        if old != (scope.editable.len(), scope.active.len()) {
            self.commit(&lock, &state)?;
        }
        Ok(kept)
    }

    /// After recording the batch and confirming a bot-authored canonical
    /// replacement, atomically acknowledge it and enable the next edit.
    pub fn advance(
        &self,
        expected: &str,
        posted: &str,
        dashboard: &Dashboard,
    ) -> Result<(), Error> {
        let lock = self.lock()?;
        let mut state = self.read()?;
        state.next(expected, posted)?;
        state.pending = None;
        let scope = state.scope.get_or_insert_with(Scope::default);
        if state.base != dashboard.base {
            scope.active.clear();
        }
        scope.refresh(dashboard);
        state.base.clone_from(&dashboard.base);
        state.canonical.clone_from(&dashboard.body);
        self.commit(&lock, &state)
    }
}
