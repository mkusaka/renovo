//! Resolve npm workspace identities before registry collection. A member
//! name has meaning only inside its declaring package.json workspace.
use super::{
    PlanReport, PreparedPlan, Resolution, TimeContext, package_manager, plan_eligible,
    ranges::Sections,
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
        if identities.values().any(|&explicit| explicit) {
            names.insert(index, identities);
        }
    })?;
    if names.is_empty() {
        return Ok((graph, Vec::new()));
    }
    // Index paths once. An npm alias uses its local declaration key here,
    // while an external lookup still uses the registry package name.
    let mut owners = BTreeMap::new();
    for (&index, identities) in &names {
        let owner = &graph.workspaces[index];
        // A single sparse workspace may contain thousands of packages
        // without dependency declarations. Probe its sorted member list
        // only for requests, once per distinct matching path for aliases.
        if names.len() == 1 && deps.len() <= owner.members.len() / 4 {
            for dep in deps.iter().filter(|dep| npm(dep)) {
                if dep.file == owner.manifest || owner.members.binary_search(&dep.file).is_ok() {
                    owners
                        .entry(dep.file.as_str())
                        .or_insert_with(|| (identities, files[&dep.file].contains("npm:")));
                }
            }
        } else {
            let paths = std::iter::once(&owner.manifest).chain(&owner.members);
            // A shared dependency repeated in many packages may never be
            // local. Local aliases can still refer to external targets.
            if graph.workspaces.len() == 1
                && !deps.iter().filter(|d| npm(d)).any(|dep| {
                    identities.get(dep.name.as_str()) == Some(&true)
                        || dep.name == package_manager::MODERN_YARN
                            && identities.get("yarn") == Some(&true)
                })
                && !paths.clone().any(|path| files[path].contains("npm:"))
            {
                return Ok((graph, Vec::new()));
            }
            for path in paths {
                owners.insert(path.as_str(), (identities, files[path].contains("npm:")));
            }
        }
    }
    let mut sections = Sections::default();
    let mut skipped = Vec::new();
    for (i, dep) in deps.iter().enumerate() {
        if !npm(dep) {
            continue;
        }
        let Some(&(identities, aliases)) = owners.get(dep.file.as_str()) else {
            continue;
        };
        // Renovate compares the local name for tool pins too. Modern Yarn
        // uses a different registry name without an explicit npm: prefix.
        if aliases || package_manager::registry_name(&dep.name) {
            sections.declaration(dep, Some(files))?;
        }
        if identities.get(sections.dep_name(dep)) == Some(&true) {
            if skipped.is_empty() {
                skipped.resize(deps.len(), false);
            }
            skipped[i] = true;
        }
    }
    Ok((graph, skipped))
}

/// Holds the exact snapshot used for lookup filtering through lock planning.
pub struct WorkspacePlan<'a> {
    bound: BoundPlan<'a>,
    deps: Vec<Dependency>,
}

struct BoundPlan<'a> {
    policy: PreparedPlan,
    graph: Graph,
    files: &'a Files,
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

    fn bind<'a>(
        self,
        deps: &[Dependency],
        files: &'a Files,
    ) -> Result<(BoundPlan<'a>, Vec<bool>), String> {
        let (graph, skipped) = if self.filter_internal() && deps.iter().any(npm) {
            discover(files, deps)?
        } else {
            (workspace::discover(files)?, Vec::new())
        };
        Ok((
            BoundPlan {
                policy: self,
                graph,
                files,
            },
            skipped,
        ))
    }

    pub fn workspace(
        self,
        mut deps: Vec<Dependency>,
        files: &Files,
    ) -> Result<WorkspacePlan<'_>, String> {
        let (bound, skipped) = self.bind(&deps, files)?;
        if !skipped.is_empty() {
            let mut flags = skipped.into_iter();
            deps.retain(|_| flags.next() == Some(false));
        }
        Ok(WorkspacePlan { bound, deps })
    }

    // Provider rehearsal must preserve the original extraction positions
    // when restoring the npm wire identity of Bun-managed dependencies.
    pub(crate) fn rehearse(
        self,
        deps: &[Dependency],
        files: &Files,
        releases: &BTreeMap<String, Vec<String>>,
        time: Option<&TimeContext>,
        sources: Option<&BTreeMap<String, Option<String>>>,
    ) -> Result<(PlanReport, Graph), &'static str> {
        let (bound, skipped) = self
            .bind(deps, files)
            .map_err(|_| "invalid workspace graph")?;
        bound.evaluate(deps, &skipped, releases, time, sources)
    }
}

impl WorkspacePlan<'_> {
    /// Preserve declaration order while removing rows that cannot reach a
    /// release read. Use the same trusted context for the subsequent plan.
    /// This performs no I/O. The broker still requires exact, nonempty grants.
    pub fn public_scope(
        mut self,
        time: Option<&TimeContext>,
        sources: Option<&BTreeMap<String, Option<String>>>,
    ) -> Result<Self, &'static str> {
        let mut selected = vec![false; self.deps.len()];
        plan_eligible(
            &self.bound.policy,
            &self.deps,
            Resolution::Preflight(&mut selected),
            time,
            sources,
            Some(self.bound.files),
            &[],
        )
        .map_err(|_| "invalid or unsupported config")?;
        let mut flags = selected.into_iter();
        self.deps.retain(|_| flags.next() == Some(true));
        Ok(self)
    }

    /// Workspace-filtered declarations. After public_scope, each remaining
    /// declaration needs one exact permit before any registry operation.
    pub fn dependencies(&self) -> &[Dependency] {
        &self.deps
    }

    pub fn plan(
        self,
        releases: &BTreeMap<String, Vec<String>>,
        time: Option<&TimeContext>,
        sources: Option<&BTreeMap<String, Option<String>>>,
    ) -> Result<(PlanReport, Graph), &'static str> {
        self.bound
            .evaluate(&self.deps, &[], releases, time, sources)
    }
}

impl BoundPlan<'_> {
    fn evaluate(
        self,
        deps: &[Dependency],
        skipped: &[bool],
        releases: &BTreeMap<String, Vec<String>>,
        time: Option<&TimeContext>,
        sources: Option<&BTreeMap<String, Option<String>>>,
    ) -> Result<(PlanReport, Graph), &'static str> {
        let report = plan_eligible(
            &self.policy,
            deps,
            Resolution::Catalog(releases),
            time,
            sources,
            Some(self.files),
            skipped,
        )
        .map_err(|_| "invalid or unsupported config")?;
        let graph = workspace::attach(self.graph, self.files, &report.groups)
            .map_err(|_| "invalid workspace graph")?;
        Ok((report, graph))
    }
}
