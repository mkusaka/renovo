//! Check literal group assignments for classified direct npm candidates.
//! Group labels are compared locally to supplied observations and never emitted.
use super::{INVALID, candidates, checked_with, groups, ranges};
use crate::{
    Dependency,
    planner::{
        Config, config,
        group::{GroupName, GroupSlug, Setting, simple_slug},
        validate_source,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    config: String,
    manifest: String,
    catalog: String,
    candidates: Vec<Candidate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    dep_type: String,
    dep_name: String,
    target: String,
    source_url: Value,
    expected_group_name: Value,
    expected_group_slug: Value,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    group_rules: usize,
    checked: usize,
    mismatches: Vec<usize>,
}

// The pinned grouping projection consists of literal templates. Restrict
// local names/explicit slugs to the same subset when comparing their raw
// assignment, not a subsequently rendered branch name or PR title.
pub(super) fn capture(root: &Map<String, Value>) -> Option<()> {
    groups::capture(root)?;
    let literal = |scope: &Map<String, Value>| {
        ["groupName", "groupSlug"]
            .iter()
            .all(|key| match scope.get(*key) {
                None | Some(Value::Null) => true,
                Some(Value::String(value)) => !value.contains("{{") && !value.contains("}}"),
                _ => false,
            })
    };
    if !literal(root) {
        return None;
    }
    if let Some(rules) = root.get("packageRules")
        && !rules
            .as_array()?
            .iter()
            .all(|rule| rule.as_object().is_some_and(literal))
    {
        return None;
    }
    Some(())
}

// Repository fields are never interpreted as URLs to fetch. Null is an
// explicit observation of no source, not permission to assume one.
fn source(value: &Value) -> Result<Option<&str>, &'static str> {
    match value {
        Value::Null => Ok(None),
        Value::String(url) => {
            validate_source(url).map_err(|_| INVALID)?;
            Ok(Some(url))
        }
        _ => Err(INVALID),
    }
}

fn expected(value: &Value) -> Result<Option<&str>, &'static str> {
    match value {
        Value::Null => Ok(None),
        Value::String(value) if value.len() <= 4096 && !value.chars().any(char::is_control) => {
            Ok(Some(value))
        }
        _ => Err(INVALID),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Assignment {
    pub(super) name: Option<String>,
    pub(super) slug: Option<String>,
}

pub(super) fn assign(
    base: &Config,
    local: &Config,
    dep: &Dependency,
    dep_name: &str,
    dep_type: &'static str,
    kind: &str,
    source: Option<&str>,
) -> Result<Assignment, String> {
    assign_occurrence(base, local, dep, dep_name, Some(dep_type), kind, source)
}
/// Use source absent depType as absent, not a synthetic empty selector.
pub(super) fn assign_occurrence(
    base: &Config,
    local: &Config,
    dep: &Dependency,
    dep_name: &str,
    dep_type: Option<&str>,
    kind: &str,
    source: Option<&str>,
) -> Result<Assignment, String> {
    let render_name = |name: &GroupName| name.render_named(dep, kind, dep_name, dep_type);
    let render_slug = |slug: &GroupSlug| slug.render_named(dep, kind, dep_name, dep_type);
    let mut assigned = Assignment {
        name: local.group_name.as_ref().map(render_name).transpose()?,
        slug: local.group_slug.as_ref().map(render_slug).transpose()?,
    };
    for rule in base.package_rules.iter().chain(&local.package_rules) {
        if !rule.matches(dep, source, dep_name, dep_type)
            || rule
                .match_update_types
                .as_ref()
                .is_some_and(|set| !set.matches(kind))
        {
            continue;
        }
        let mut inferred = false;
        if let Setting::Explicit(name) = &rule.group_name {
            let next = name.as_ref().map(render_name).transpose()?;
            // Renovate derives a replacement slug only if a previous slug
            // exists and the new rule specifies a nonempty group name
            // without a truthy explicit slug. A never-slugged group stays
            // un-slugged. Restrict slugify to the supported ASCII subset.
            if assigned.slug.is_some()
                && let Some(name) = next.as_deref().filter(|name| !name.is_empty())
                && !matches!(rule.group_slug, Setting::Explicit(Some(_)))
            {
                assigned.slug = Some(simple_slug(name).ok_or(INVALID)?);
                inferred = true;
            }
            assigned.name = next;
        }
        if !inferred && let Setting::Explicit(slug) = &rule.group_slug {
            assigned.slug = slug.as_ref().map(render_slug).transpose()?;
        }
    }
    Ok(assigned)
}

/// Compare exact literal group fields to independently generated observations.
/// Mismatches return zero-based indices only; no supplied values are echoed.
pub fn inspect(request: Request) -> Result<Report, String> {
    if request.schema != 1
        || request.catalog.len() > 1024 * 1024
        || request.candidates.is_empty()
        || request.candidates.len() > 4096
    {
        return Err(INVALID.into());
    }
    let (review, ()) = checked_with(&request.config, capture).ok_or(INVALID)?;
    let base = config::recommended_groups(request.catalog).map_err(|_| INVALID)?;
    let mut wanted = BTreeMap::<(&str, &str), Vec<_>>::new();
    for (index, item) in request.candidates.iter().enumerate() {
        if item.target.len() > 128 || item.dep_name.len() > 214 {
            return Err(INVALID.into());
        }
        let source_url = source(&item.source_url)?;
        let observed_name = expected(&item.expected_group_name)?;
        let observed_slug = expected(&item.expected_group_slug)?;
        wanted
            .entry((&item.dep_type, &item.dep_name))
            .or_default()
            .push((index, item, source_url, observed_name, observed_slug));
    }
    let mut checked = 0;
    let mut mismatches = Vec::new();
    ranges::visit(&request.manifest, |dep_type, dep_name, package, current| {
        let Some(items) = wanted.get(&(dep_type, dep_name)) else {
            return Ok(());
        };
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: package.into(),
            current: current.into(),
            file: "package.json".into(),
        };
        for &(index, item, source, expected_name, expected_slug) in items {
            let kind = candidates::kind(current, &item.target).ok_or(INVALID)?;
            let assignment = assign(
                &base,
                &review.settings,
                &dep,
                dep_name,
                dep_type,
                kind,
                source,
            )?;
            if assignment.name.as_deref() != expected_name
                || assignment.slug.as_deref() != expected_slug
            {
                mismatches.push(index);
            }
            checked += 1;
        }
        Ok(())
    })?;
    if checked != request.candidates.len() {
        return Err(INVALID.into());
    }
    mismatches.sort_unstable();
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        group_rules: base.package_rules.len(),
        checked,
        mismatches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_companion_order_replaces_prior_slug_only_when_present() -> Result<(), String> {
        let base = Config::default();
        let local = config::read(
            &["{extends:['group:allNonMajor','group:definitelyTyped']}"],
            &BTreeMap::new(),
        )?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "@types/estree".into(),
            file: "package.json".into(),
            current: "^1.0.0".into(),
        };
        assert_eq!(
            assign(
                &base,
                &local,
                &dep,
                &dep.name,
                "devDependencies",
                "patch",
                None
            )?,
            Assignment {
                name: Some("definitelyTyped".into()),
                slug: Some("definitelytyped".into())
            }
        );
        assert_eq!(
            assign(
                &base,
                &local,
                &dep,
                &dep.name,
                "devDependencies",
                "major",
                None
            )?,
            Assignment {
                name: Some("definitelyTyped".into()),
                slug: None
            }
        );
        Ok(())
    }

    #[test]
    fn source_rule_and_local_alias_rule_keep_their_distinct_identities() -> Result<(), String> {
        let base = config::read(
            &[
                r#"{packageRules:[{matchSourceUrls:['https://example.org/repo'],
               groupName:'repository group',groupSlug:'repo'}]}"#,
            ],
            &BTreeMap::new(),
        )?;
        let local = config::read(
            &[
                r#"{packageRules:[{matchDepNames:['alias'],matchPackageNames:['real'],
               matchUpdateTypes:['patch'],groupName:'local override'}]}"#,
            ],
            &BTreeMap::new(),
        )?;
        let dep = Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "real".into(),
            file: "package.json".into(),
            current: "1.0.0".into(),
        };
        let expected = |name: &str, slug: Option<&str>| Assignment {
            name: Some(name.into()),
            slug: slug.map(str::to_owned),
        };
        assert_eq!(
            assign(
                &base,
                &local,
                &dep,
                "alias",
                "dependencies",
                "patch",
                Some("https://example.org/repo")
            )?,
            expected("local override", Some("local-override"))
        );
        assert_eq!(
            assign(&base, &local, &dep, "alias", "dependencies", "patch", None)?,
            expected("local override", None)
        );
        assert_eq!(
            assign(
                &base,
                &local,
                &dep,
                "alias",
                "dependencies",
                "major",
                Some("https://example.org/repo")
            )?,
            expected("repository group", Some("repo"))
        );
        Ok(())
    }

    #[test]
    fn malformed_sources_and_dynamic_local_groups_are_not_interpreted() {
        assert!(source(&serde_json::json!("https://user@example.org/repo")).is_err());
        for source in [
            r#"{extends:['config:best-practices'],groupName:'{{depName}}'}"#,
            r#"{extends:['config:best-practices'],packageRules:[{matchManagers:['npm'],groupSlug:'{{manager}}'}]}"#,
        ] {
            assert!(checked_with(source, capture).is_none());
        }
    }
}
