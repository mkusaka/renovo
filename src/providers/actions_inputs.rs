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
        // UTC LTS starts derived from the pinned lib/data/node-js-schedule.json.
        // scripts/actions_lts_oracle.py checks both sides of every boundary.
        let start = match next {
            4 => 1_444_608_000,
            6 => 1_476_748_800,
            8 => 1_509_408_000,
            10 => 1_540_857_600,
            12 => 1_571_616_000,
            14 => 1_603_756_800,
            16 => 1_635_206_400,
            18 => 1_666_656_000,
            20 => 1_698_105_600,
            22 => 1_730_160_000,
            24 => 1_761_609_600,
            26 => 1_793_145_600,
            27 => 1_823_990_400,
            _ => return false,
        };
        now > start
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
            // The runtime repositories publish tags such as 20.11.0-1.
            // Only a decimal build number is eligible for removal.
            let base = match raw.split_once('-') {
                None => raw,
                Some((base, build))
                    if !build.is_empty() && build.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    base
                }
                _ => return None,
            };
            let (version, 3) = numeric_pin(base)? else {
                return None;
            };
            version
        };
        match precision {
            1 if version.major == current.major => None,
            2 if (version.major, version.minor) == (current.major, current.minor) => None,
            1..=3 => Some(version),
            _ => None,
        }
    }
}
