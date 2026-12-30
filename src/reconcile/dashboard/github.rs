//! Join authenticated GitHub App issue edits with a fresh issue read.
//! The supervisor authenticates the delivery, binds it to the trusted revision
//! pair and reads the issue from the configured repository before calling.
use super::{
    Approval, Dashboard, TrustedIssue, VerifiedEdit,
    store::{Error, Store},
};
use crate::unique_json::Unique;
use serde_json::Value;

/// Independently pinned numeric identities. The issue database ID is distinct
/// from the repository-local issue number on TrustedIssue.
pub struct Binding {
    pub installation_id: u64,
    pub issue_id: u64,
}

fn parse(raw: &[u8]) -> Result<Value, Error> {
    if raw.len() > 1024 * 1024 {
        return Err(Error::Rejected);
    }
    let Unique(value) =
        serde_json::from_slice::<Unique<false>>(raw).map_err(|_| Error::Rejected)?;
    Ok(value)
}

impl Binding {
    /// Revalidate the installation, fresh repository and issue reads before
    /// reconstructing a pending approval. The supervisor obtains the installation
    /// ID from its current App authorization and refreshes actor permissions.
    pub fn recover_edit(
        &self,
        store: &Store,
        dashboard: &Dashboard,
        issue: &TrustedIssue<'_>,
        current_installation: u64,
        fresh_repository: &[u8],
        fresh_issue: &[u8],
    ) -> Result<Vec<Approval>, Error> {
        let repo = parse(fresh_repository)?;
        if self.installation_id == 0
            || self.installation_id != current_installation
            || self.issue_id == 0
            || repo["id"].as_u64() != Some(issue.repository_id)
            || repo["archived"] != false
        {
            return Err(Error::Rejected);
        }
        let row = parse(fresh_issue)?;
        store.recover(dashboard, issue, self.body(&row, issue)?)
    }

    fn body<'a>(&self, row: &'a Value, issue: &TrustedIssue<'_>) -> Result<&'a str, Error> {
        if row["id"].as_u64() != Some(self.issue_id)
            || row["number"].as_u64() != Some(issue.issue_number)
            || row["user"]["id"].as_u64() != Some(issue.bot_id)
            || row["state"] != "open"
            || row.get("pull_request").is_some()
        {
            return Err(Error::Rejected);
        }
        row["body"].as_str().ok_or(Error::Rejected)
    }

    /// Only call for a verified issues delivery. Never use a timestamp as a
    /// revision or obtain the read URL or actor allowlist from the payload.
    /// A matched delivery still passes every normal Store::consume check.
    pub fn consume_edit(
        &self,
        store: &Store,
        dashboard: &Dashboard,
        issue: &TrustedIssue<'_>,
        authenticated_event: &[u8],
        fresh_issue: &[u8],
    ) -> Result<Vec<Approval>, Error> {
        let event = parse(authenticated_event)?;
        if self.installation_id == 0
            || self.issue_id == 0
            || event["action"] != "edited"
            || event["installation"]["id"].as_u64() != Some(self.installation_id)
            || event["repository"]["id"].as_u64() != Some(issue.repository_id)
            || event["repository"]["archived"] != false
            || event["sender"]["type"] != "User"
            || event["changes"].as_object().map(|o| o.len()) != Some(1)
        {
            return Err(Error::Rejected);
        }
        let after = self.body(&event["issue"], issue)?;
        if after != self.body(&parse(fresh_issue)?, issue)? {
            return Err(Error::Rejected);
        }
        store.consume(
            dashboard,
            issue,
            &VerifiedEdit {
                repository_id: issue.repository_id,
                issue_number: issue.issue_number,
                previous_revision: issue.previous_revision,
                revision: issue.latest_revision,
                actor_id: event["sender"]["id"].as_u64().ok_or(Error::Rejected)?,
                before: event["changes"]["body"]["from"]
                    .as_str()
                    .ok_or(Error::Rejected)?,
                after,
            },
        )
    }
}
