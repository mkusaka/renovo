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
pub mod planner;
pub mod protocol;
pub mod providers;
pub mod publish;
pub mod reconcile;
pub mod registry;
pub mod sandbox;
pub mod scm;
pub mod workspace;
