//! Resolve a closed list of lifecycle settings from the trusted adapter.
//! Never read a repository configuration or fetch an extends reference.
use super::Policy;
use crate::Group;
use semver::Version;
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enabled {
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Dashboard {
    Legacy(bool),
    Object(Enabled),
}

pub(super) fn dashboard<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Ok(Some(match Dashboard::deserialize(d)? {
        Dashboard::Legacy(enabled) | Dashboard::Object(Enabled { enabled }) => enabled,
    }))
}

// Absence inherits a preset. Reject explicit null to preserve strict policy
// validation and avoid silently dropping an approval or quota.
pub(super) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Default)]
pub(super) struct Settings {
    pub dashboard: bool,
    pub approval: bool,
    pub major: bool,
    pub concurrent: usize,
    pub hourly: usize,
}

impl Policy {
    pub(super) fn settings(&self) -> Result<Settings, String> {
        if self.extends.len() > 128 {
            return Err("too many lifecycle presets".into());
        }
        let mut out = Settings::default();
        let mut display = None;
        for name in &self.extends {
            match name.as_str() {
                ":dependencyDashboard" => display = Some(true),
                ":disableDependencyDashboard" => display = Some(false),
                ":dependencyDashboardApproval" => out.approval = true,
                ":approveMajorUpdates" => out.major = true,
                ":prConcurrentLimit10" => out.concurrent = 10,
                ":prConcurrentLimit20" => out.concurrent = 20,
                ":prConcurrentLimitNone" => out.concurrent = 0,
                ":prHourlyLimit1" => out.hourly = 1,
                ":prHourlyLimit2" => out.hourly = 2,
                ":prHourlyLimit4" => out.hourly = 4,
                ":prHourlyLimitNone" => out.hourly = 0,
                _ => return Err("unsupported lifecycle preset".into()),
            }
        }
        let approval_preset = out.approval;
        out.approval = self.dependency_dashboard_approval.unwrap_or(out.approval);
        out.dashboard = self
            .dependency_dashboard
            .or(display)
            .unwrap_or(out.major || (approval_preset && out.approval));
        out.concurrent = self.pr_concurrent_limit.unwrap_or(out.concurrent);
        out.hourly = self.pr_hourly_limit.unwrap_or(out.hourly);
        if (out.approval || out.major) && !out.dashboard {
            return Err("approval requires dashboard".into());
        }
        Ok(out)
    }
}

impl Settings {
    pub(super) fn requires_approval(&self, group: &Group) -> Result<bool, String> {
        if !self.major {
            return Ok(self.approval);
        }
        // Classify every member, never infer from a branch or group label.
        // Restrict this to exact stable npm versions where the ordinary
        // SemVer major comparison is unambiguous. A pin is not an upgrade.
        let stable = |value: &str| {
            Version::parse(value)
                .ok()
                .filter(|v| v.pre.is_empty() && v.build.is_empty())
                .ok_or("expected stable npm versions")
        };
        let mut required = self.approval;
        for update in &group.updates {
            let dep = &update.dep;
            if dep.manager != "npm"
                || dep.datasource != "npm"
                || dep.file.rsplit('/').next() != Some("package.json")
            {
                return Err("unsupported major approval target".into());
            }
            let current = stable(&dep.current)?;
            let next = stable(&update.next)?;
            if next <= current {
                return Err("expected a forward npm update".into());
            }
            required |= next.major > current.major;
        }
        Ok(required)
    }
}
