//! Render trusted lifecycle state and recognize checkbox-only edits. The SCM
//! adapter is responsible for verifying event provenance and atomically
//! consuming issue revisions. No repository text can supply actor identity.
#[cfg(target_os = "linux")]
pub mod github;
#[cfg(target_os = "linux")]
pub mod store;
use super::lifecycle::{Approval, DashboardHold, Entry, revision};
use crate::{Dependency, Group, Update};
use std::{collections::BTreeSet, fmt::Write};

const MAX_BODY: usize = 60_000;
const INVALID: &str = "invalid dashboard";
const REJECTED: &str = "dashboard approval rejected";

/// Independent state from the trusted adapter, scoped to one SCM installation.
/// Revision IDs are opaque, unique versions of the issue, never timestamps.
pub struct TrustedIssue<'a> {
    pub base: &'a str,
    pub repository_id: u64,
    pub issue_number: u64,
    pub previous_revision: &'a str,
    pub latest_revision: &'a str,
    /// Publisher identity from trusted installation configuration.
    pub bot_id: u64,
    pub authorized_actors: &'a BTreeSet<u64>,
}

impl TrustedIssue<'_> {
    fn allows(&self, actor_id: u64) -> bool {
        self.bot_id != 0
            && actor_id != 0
            && actor_id != self.bot_id
            && self.authorized_actors.contains(&actor_id)
    }
}

/// Data obtained by authenticating an edit event and re-reading the issue.
/// Not deserializable from CLI or repository configuration.
pub struct VerifiedEdit<'a> {
    pub repository_id: u64,
    pub issue_number: u64,
    pub actor_id: u64,
    pub previous_revision: &'a str,
    pub revision: &'a str,
    pub before: &'a str,
    pub after: &'a str,
}

pub struct Dashboard {
    body: String,
    base: String,
    boxes: Vec<(usize, Group)>,
    #[cfg(target_os = "linux")]
    displayed: BTreeSet<store::Fingerprint>,
}

// Each field is a single code span. Escaping backslashes as well as reserved
// characters keeps the representation unambiguous even for literal escapes.
fn field(body: &mut String, text: &str) -> Result<(), String> {
    if text.len() > 4096 || text.is_empty() || text.trim() != text {
        return Err(INVALID.into());
    }
    body.push('`');
    for ch in text.chars() {
        match ch {
            '\\' => body.push_str("\\\\"),
            '`' | '@' | '<' | '>' | '&' => {
                write!(body, "\\x{:02x}", ch as u32).map_err(|_| INVALID)?
            }
            c if c.is_control()
                || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'|'\u{feff}') =>
            {
                return Err(INVALID.into());
            }
            c => body.push(c),
        }
        if body.len() > MAX_BODY {
            return Err(INVALID.into());
        }
    }
    body.push('`');
    Ok(())
}

/// Render the complete entry set for this base. Store the posted revision in
/// trusted state. Re-render on every base change even if update rows are equal.
pub fn render(base: &str, entries: &[Entry]) -> Result<Dashboard, String> {
    if !revision(base) || entries.len() > 256 {
        return Err(INVALID.into());
    }
    let mut body = format!(
        "## Dependency dashboard\n\nBase `{base}`\n\nCheck a box to approve that update group for this base.\n"
    );
    let mut boxes = Vec::new();
    #[cfg(target_os = "linux")]
    let mut displayed = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let mut count = 0usize;
    for entry in entries {
        if !seen.insert(&entry.name)
            || entry.versions.is_empty()
            || entry.versions.len() > 1024 - count
            || (entry.approval_required && entry.waiting_for_quota)
            || (entry.hold.is_some()
                && (entry.approval_required || entry.waiting_for_quota || entry.number.is_none()))
            || entry.number.is_some_and(|n| n == 0 || !numbers.insert(n))
        {
            return Err(INVALID.into());
        }
        count += entry.versions.len();
        body.push_str("\n- ");
        let position = if entry.approval_required {
            body.push('[');
            let p = body.len();
            body.push_str(" ] ");
            Some(p)
        } else {
            None
        };
        field(&mut body, &entry.name)?;
        if let Some(number) = entry.number {
            match entry.hold {
                None => write!(body, " · PR #{number}"),
                Some(DashboardHold::Manual) => {
                    write!(body, " · Held for manual edits on PR #{number}")
                }
                Some(DashboardHold::Foreign) => write!(body, " · Held for foreign PR `#{number}`"),
            }
            .map_err(|_| INVALID)?;
        }
        if entry.waiting_for_quota {
            body.push_str(" · Waiting for quota");
        }
        body.push('\n');
        let mut updates = Vec::new();
        let mut rows = BTreeSet::new();
        for row in &entry.versions {
            if !rows.insert(row) {
                return Err(INVALID.into());
            }
            let [file, manager, datasource, name, current, next] = row;
            body.push_str("  - ");
            field(&mut body, name)?;
            body.push(' ');
            field(&mut body, current)?;
            body.push_str(" → ");
            field(&mut body, next)?;
            body.push_str(" in ");
            field(&mut body, file)?;
            body.push_str(" (");
            field(&mut body, manager)?;
            body.push_str(", ");
            field(&mut body, datasource)?;
            body.push_str(")\n");
            if body.len() > MAX_BODY {
                return Err(INVALID.into());
            }
            if position.is_some() {
                updates.push(Update {
                    dep: Dependency {
                        file: file.clone(),
                        manager: manager.clone(),
                        datasource: datasource.clone(),
                        name: name.clone(),
                        current: current.clone(),
                    },
                    next: next.clone(),
                });
            }
        }
        #[cfg(target_os = "linux")]
        displayed.insert(store::fingerprint(
            &entry.name,
            entry
                .versions
                .iter()
                .map(|row| row.each_ref().map(String::as_str)),
        ));
        if let Some(p) = position {
            boxes.push((
                p,
                Group {
                    name: entry.name.clone(),
                    updates,
                },
            ));
        }
    }
    Ok(Dashboard {
        body,
        base: base.into(),
        boxes,
        #[cfg(target_os = "linux")]
        displayed,
    })
}

fn issue_revision(s: &str) -> bool {
    (1..=256).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}

impl Dashboard {
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Only whitespace-to-x mutations at known checkbox offsets are approved.
    /// Never derive group, actor, revision or repository identity from Markdown.
    pub fn approvals(
        &self,
        issue: &TrustedIssue<'_>,
        event: &VerifiedEdit<'_>,
    ) -> Result<Vec<Approval>, String> {
        if issue.base != self.base
            || issue.repository_id == 0
            || issue.issue_number == 0
            || event.repository_id != issue.repository_id
            || event.issue_number != issue.issue_number
            || !issue.allows(event.actor_id)
            || !issue_revision(issue.previous_revision)
            || !issue_revision(issue.latest_revision)
            || issue.previous_revision == issue.latest_revision
            || event.previous_revision != issue.previous_revision
            || event.revision != issue.latest_revision
            || event.before != self.body
            || event.after.len() != self.body.len()
        {
            return Err(REJECTED.into());
        }
        let mut approved = Vec::new();
        let mut offset = 0;
        for (position, group) in &self.boxes {
            if event.after.as_bytes()[offset..*position] != self.body.as_bytes()[offset..*position]
            {
                return Err(REJECTED.into());
            }
            match event.after.as_bytes()[*position] {
                b' ' => (),
                b'x' | b'X' => approved.push(Approval {
                    base: self.base.clone(),
                    group: group.clone(),
                }),
                _ => return Err(REJECTED.into()),
            }
            offset = position + 1;
        }
        if approved.is_empty() || event.after.as_bytes()[offset..] != self.body.as_bytes()[offset..]
        {
            return Err(REJECTED.into());
        }
        Ok(approved)
    }
}
