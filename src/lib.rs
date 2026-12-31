#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Dependency {
    pub current: String,
    pub datasource: String,
    pub file: String,
    pub manager: String,
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Update {
    pub dep: Dependency,
    pub next: String,
}

impl Update {
    // Private metadata admission and the returned direct installation must
    // agree on one release, even if the edit preserves a range operator.
    pub(crate) fn requested_release(&self) -> &str {
        if self.dep.manager == "cargo" {
            self.next.strip_prefix('=').unwrap_or(&self.next)
        } else if self.dep.datasource == "hex"
            && matches!(self.dep.manager.as_str(), "mix" | "rebar")
        {
            self.next.strip_prefix("== ").unwrap_or(&self.next)
        } else {
            &self.next
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub updates: Vec<Update>,
}
pub mod budget;
pub mod custom;
pub mod dispatch;
pub mod git;
pub mod github;
pub mod gitlab;
pub mod isolation;
pub mod lockfile;
pub(crate) mod node_lts;
pub mod planner;
pub mod protocol;
pub mod providers;
pub mod publish;
pub mod reconcile;
pub mod registry;
pub mod sandbox;
pub mod scm;
pub mod snapshot;
mod unique_json;
pub mod workspace;
