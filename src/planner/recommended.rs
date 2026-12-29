//! Read-only assignment of already classified updates. A projection is
//! never an executable configuration or proof of update eligibility.
use super::{Config, Dependency, config, validate_source};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Read};

const INVALID: &str = "invalid recommended group inspection";
const LIMIT: u64 = 1024 * 1024;

#[derive(Deserialize)]
enum Preset {
    #[serde(rename = "config:recommended")]
    Recommended,
    #[serde(rename = "config:best-practices")]
    BestPractices,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    manager: String,
    datasource: String,
    name: String,
    update_type: String,
    source_url: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: u8,
    preset: Preset,
    catalog: String,
    updates: Vec<Sample>,
}

#[derive(Serialize, Debug)]
pub struct Assignment {
    pub index: usize,
    pub group_name: Option<String>,
    pub group_slug: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub scope: &'static str,
    pub full_config_supported: bool,
    pub group_rules: usize,
    pub omitted_package_rules: usize,
    pub omitted_root_options: &'static [&'static str],
    pub distinct_groups: usize,
    pub ungrouped: usize,
    pub assignments: Vec<Assignment>,
}

fn assign(cfg: &Config, sample: Sample, index: usize) -> Result<Assignment, &'static str> {
    let Sample {
        manager,
        datasource,
        name,
        update_type,
        source_url,
    } = sample;
    if [&manager, &datasource, &name]
        .iter()
        .any(|s| s.trim().is_empty() || s.len() > 512 || s.chars().any(char::is_control))
        || !matches!(
            update_type.as_str(),
            "major" | "minor" | "patch" | "digest" | "pinDigest"
        )
    {
        return Err(INVALID);
    }
    let source = match &source_url {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) => {
            validate_source(s)?;
            Some(s.as_str())
        }
        _ => return Err(INVALID),
    };
    // The pinned group selectors require no file or current version.
    let dep = Dependency {
        manager,
        datasource,
        name,
        file: String::new(),
        current: String::new(),
    };
    let policy = cfg.policy(&dep, &update_type, None, source, None);
    Ok(Assignment {
        index,
        group_name: policy
            .group
            .map(|group| group.render(&dep, &update_type))
            .transpose()
            .map_err(|_| INVALID)?,
        group_slug: policy
            .slug
            .map(|slug| slug.render(&dep, &update_type))
            .transpose()
            .map_err(|_| INVALID)?,
    })
}

fn report(cfg: &Config, preset: Preset, updates: Vec<Sample>) -> Result<Report, &'static str> {
    let (total, omitted_root_options): (usize, &'static [&'static str]) = match preset {
        Preset::Recommended => (
            778,
            &[
                "customManagers",
                "dependencyDashboard",
                "ignorePaths",
                "nuget",
            ],
        ),
        Preset::BestPractices => (
            791,
            &[
                "configMigration",
                "customManagers",
                "dependencyDashboard",
                "ignorePaths",
                "lockFileMaintenance",
                "npm",
                "nuget",
            ],
        ),
    };
    let assignments = updates
        .into_iter()
        .enumerate()
        .map(|(i, sample)| assign(cfg, sample, i))
        .collect::<Result<Vec<_>, _>>()?;
    let distinct_groups = assignments
        .iter()
        .filter_map(|a| {
            a.group_name
                .as_deref()
                .map(|name| (name, a.group_slug.as_deref()))
        })
        .collect::<BTreeSet<_>>()
        .len();
    Ok(Report {
        scope: "group_assignment_only",
        full_config_supported: false,
        group_rules: cfg.package_rules.len(),
        omitted_package_rules: total.checked_sub(cfg.package_rules.len()).ok_or(INVALID)?,
        omitted_root_options,
        distinct_groups,
        ungrouped: assignments
            .iter()
            .filter(|a| a.group_name.is_none())
            .count(),
        assignments,
    })
}

/// Inspect at most 1,024 classified updates using a digest-verified pinned
/// catalog. Return labels and indices but no manifest, source or target data.
pub fn inspect(input: impl Read) -> Result<Report, &'static str> {
    let mut bytes = Vec::new();
    input
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > LIMIT {
        return Err(INVALID);
    }
    let request: Input = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    if request.schema != 1 || !(1..=1024).contains(&request.updates.len()) {
        return Err(INVALID);
    }
    let cfg = config::recommended_groups(request.catalog).map_err(|_| INVALID)?;
    report(&cfg, request.preset, request.updates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str, kind: &str, source: serde_json::Value) -> Sample {
        Sample {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: name.into(),
            update_type: kind.into(),
            source_url: source,
        }
    }

    #[test]
    fn counts_distinct_labels_and_leaves_unassigned_samples_unnamed() -> Result<(), String> {
        let cfg = config::read(
            &["{extends:['renovo:recommendedGroups']}"],
            &Default::default(),
        )?;
        let rows = vec![
            sample("@glimmer/component", "minor", serde_json::Value::Null),
            sample("@glimmer/tracking", "patch", serde_json::Value::Null),
            sample(
                "ts-jest",
                "minor",
                "https://github.com/kulshekhar/ts-jest".into(),
            ),
            sample(
                "ts-jest",
                "major",
                "https://github.com/kulshekhar/ts-jest".into(),
            ),
        ];
        let report = report(&cfg, Preset::Recommended, rows)?;
        assert_eq!(report.distinct_groups, 2);
        assert_eq!(report.ungrouped, 1);
        assert_eq!(report.assignments[0].group_slug.as_deref(), Some("glimmer"));
        assert_eq!(report.assignments[2].group_name, None);
        assert_eq!(report.assignments[3].index, 3);
        assert!(!report.full_config_supported);
        Ok(())
    }

    #[test]
    fn refuses_unknown_update_types_and_untrusted_source_forms() {
        let cfg = Config::default();
        for item in [
            sample("foo", "replacement", serde_json::Value::Null),
            sample("foo", "minor", "https://user@example.org/lib".into()),
            sample("foo", "patch", "https://example.org/widget?q=1".into()),
            sample("foo", "minor", true.into()),
            sample("", "major", serde_json::Value::Null),
        ] {
            assert!(assign(&cfg, item, 0).is_err());
        }
    }
}
