//! Resolve npm workspace identities before registry collection. A member
//! name has meaning only inside its declaring package.json workspace.
use super::{
    PlanReport, PreparedPlan, TimeContext, package_manager, plan_eligible, ranges::Sections,
};
use crate::{
    Dependency,
    workspace::{self, Graph},
};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

pub(super) fn npm(dep: &Dependency) -> bool {
    dep.manager == "npm"
        && dep.datasource == "npm"
        && dep.file.rsplit('/').next() == Some("package.json")
}

pub(super) fn discover(files: &Files, deps: &[Dependency]) -> Result<(Graph, Vec<bool>), String> {
    let mut names = BTreeMap::new();
    let graph = workspace::discover_indexed(files, |index, identities| {
        names.insert(index, identities);
    })?;
    if names.is_empty() {
        return Ok((graph, Vec::new()));
    }
    // Index paths once. An npm alias uses its local declaration key here,
    // while an external lookup still uses the registry package name.
    let mut owners = BTreeMap::new();
    for (&index, identities) in &names {
        let owner = &graph.workspaces[index];
        for path in std::iter::once(&owner.manifest).chain(&owner.members) {
            owners.insert(path.as_str(), (identities, files[path].contains("npm:")));
        }
    }
    let mut sections = Sections::default();
    let mut skipped = vec![false; deps.len()];
    for (skip, dep) in skipped.iter_mut().zip(deps) {
        if !npm(dep) {
            continue;
        }
        let Some(&(identities, aliases)) = owners.get(dep.file.as_str()) else {
            continue;
        };
        if (aliases || package_manager::registry_name(&dep.name))
            && package_manager::section(sections.declaration(dep, Some(files))?.section)
        {
            continue;
        }
        *skip = identities.get(sections.dep_name(dep)) == Some(&true);
    }
    Ok((graph, skipped))
}

/// Holds the exact snapshot used for lookup filtering through lock planning.
pub struct WorkspacePlan<'a> {
    policy: PreparedPlan,
    graph: Graph,
    files: &'a Files,
    deps: Vec<Dependency>,
}

impl PreparedPlan {
    pub(super) fn filter_internal(&self) -> bool {
        !self
            .cfg
            .managers
            .get("npm")
            .and_then(|opts| opts.update_internal_deps)
            .unwrap_or(self.cfg.update_internal_deps)
    }

    pub fn workspace(
        self,
        mut deps: Vec<Dependency>,
        files: &Files,
    ) -> Result<WorkspacePlan<'_>, String> {
        let graph = if self.filter_internal() && deps.iter().any(npm) {
            let (graph, skipped) = discover(files, &deps)?;
            if !skipped.is_empty() {
                let mut flags = skipped.into_iter();
                deps.retain(|_| flags.next() == Some(false));
            }
            graph
        } else {
            workspace::discover(files)?
        };
        Ok(WorkspacePlan {
            policy: self,
            graph,
            files,
            deps,
        })
    }
}

impl WorkspacePlan<'_> {
    /// The public broker must receive permits for exactly these dependencies.
    pub fn dependencies(&self) -> &[Dependency] {
        &self.deps
    }

    pub fn plan(
        self,
        releases: &BTreeMap<String, Vec<String>>,
        time: Option<&TimeContext>,
        sources: Option<&BTreeMap<String, Option<String>>>,
    ) -> Result<(PlanReport, Graph), &'static str> {
        let report = plan_eligible(
            self.policy,
            &self.deps,
            releases,
            time,
            sources,
            Some(self.files),
            &[],
        )
        .map_err(|_| "invalid or unsupported config")?;
        let graph = workspace::attach(self.graph, self.files, &report.groups)
            .map_err(|_| "invalid workspace graph")?;
        Ok((report, graph))
    }
}
