//! Static bindings for version inputs on specific GitHub Actions.
use super::{numeric_pin, package_manager};
use crate::Dependency;
use semver::Version;

pub(crate) struct Tool {
    reference: &'static str,
    pub(super) key: &'static str,
    pub(super) datasource: &'static str,
    pub(super) package: &'static str,
}

const TOOLS: [Tool; 7] = [
    Tool {
        reference: "biomejs/setup-biome",
        key: "version:",
        datasource: "npm",
        package: "@biomejs/biome",
    },
    Tool {
        reference: "cloudflare/wrangler-action",
        key: "wranglerVersion:",
        datasource: "npm",
        package: "wrangler",
    },
    Tool {
        reference: "oven-sh/setup-bun",
        key: "bun-version:",
        datasource: "npm",
        package: "bun",
    },
    Tool {
        reference: "pnpm/action-setup",
        key: "version:",
        datasource: "npm",
        package: "pnpm",
    },
    Tool {
        reference: "actions/setup-node",
        key: "node-version:",
        datasource: "github-releases",
        package: "actions/node-versions",
    },
    Tool {
        reference: "actions/setup-python",
        key: "python-version:",
        datasource: "github-releases",
        package: "actions/python-versions",
    },
    Tool {
        reference: "actions/setup-go",
        key: "go-version:",
        datasource: "github-releases",
        package: "actions/go-versions",
    },
];

/// Share the setup action's decimal-build grammar between the original
/// label inventory and supplied release pages. Keep the normalized text
/// for mapping duplicate release metadata before selection.
pub(crate) fn runtime_version(raw: &str) -> Option<(&str, Version)> {
    let base = match raw.split_once('-') {
        None => raw,
        Some((base, build)) if !build.is_empty() && build.bytes().all(|b| b.is_ascii_digit()) => {
            base
        }
        _ => return None,
    };
    let (version, 3) = numeric_pin(base)? else {
        return None;
    };
    Some((base, version))
}

pub(crate) fn runtime_action(package: &str) -> Option<&'static str> {
    TOOLS
        .iter()
        .find(|tool| tool.datasource == "github-releases" && tool.package == package)
        .map(|tool| tool.reference)
}

impl Tool {
    pub(super) fn reference(reference: &str) -> Option<&'static Self> {
        let reference = super::action_path(reference);
        TOOLS.iter().find(|tool| tool.reference == reference)
    }

    pub(crate) fn dependency(dep: &Dependency) -> Option<&'static Self> {
        if dep.manager != "github-actions" {
            return None;
        }
        TOOLS
            .iter()
            .find(|tool| tool.datasource == dep.datasource && tool.package == dep.name)
    }

    /// The supplied epoch is the only clock. A non-LTS major can still
    /// receive same-line updates, matching the upstream Node version policy.
    pub(crate) fn allows_major(&self, current: u64, next: u64, now: u64) -> bool {
        if self.package != "actions/node-versions" || current == next {
            return true;
        }
        // Shared pinned UTC schedule, also used by the reviewed npm
        // Node versioning projection.
        crate::node_lts::stable_major(next, now)
    }

    pub(crate) fn candidate(
        &self,
        raw: &str,
        current: &Version,
        precision: usize,
    ) -> Option<Version> {
        let version = if self.datasource == "npm" {
            package_manager::candidate(self.package, raw)?
        } else {
            runtime_version(raw)?.1
        };
        match precision {
            1 if version.major == current.major => None,
            2 if (version.major, version.minor) == (current.major, current.minor) => None,
            1..=3 => Some(version),
            _ => None,
        }
    }
}
