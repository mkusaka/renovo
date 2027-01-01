//! Separate sealed ordinary connected acyclic single-outgoing graph mode.
//! Shared project targets are admitted; multiple outgoing edges/diamond and
//! general MSBuild remain outside the observed schema-2 source grammar.
use super::{Files, project_chain::checked_shared_target};
const BAD: &str = "invalid NuGet central package shared target graph transaction";

pub(crate) struct Proposal {
    originals: Files,
    changes: Files,
}
impl Proposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}
fn checked(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
    let (originals, changes) = checked_shared_target(input, name, base).map_err(|_| BAD)?;
    Ok(Proposal { originals, changes })
}
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    serde_json::to_value(
        crate::git::create_nuget_cpm_project_fanout_branch(base, &proposal)
            .map_err(|_| "NuGet central package shared target graph branch publication failed")?,
    )
    .map_err(|_| BAD)
}
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    crate::git::check_nuget_cpm_project_fanout_stage(base, tree, commit, &proposal).map_err(
        |_| "NuGet central package shared target graph reviewed local stage check failed",
    )?;
    Ok(
        serde_json::json!({"files":proposal.changes().len(),"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    crate::git::restore_nuget_cpm_project_fanout(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package shared target graph restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}
