//! Deterministic, offline planning for the supported Renovate configuration subset.
//! No I/O, credentials, or ambient clock. A missing lookup is distinct from an empty one.
use crate::{Dependency, Group, Update, providers::package_manager};
mod action_tags;
mod categories;
mod config;
mod crate_sparse;
mod current_age;
pub mod digest;
pub mod docker_order;
mod dotnet_sdk_index;
mod fvm_linux;
mod galaxy_role;
mod github_release;
mod helm_index;
mod hex_public;
mod jenkins_plugins;
mod maven_literal;
mod node_index;
mod npm_packument;
mod nuget_v3_registration;
mod packagist_p2;
mod puppet_forge;
mod pypi_project;
mod release_owners;
mod ruby_version_index;
mod rubygems_literal;
#[doc(hidden)]
pub use node_index::{ObservedNodeEdits, SuppliedNodeIndex};
mod group;
use group::{GroupKey, GroupName, GroupSlug, Setting, Variant};
mod document;
pub mod inspect;
mod internal;
pub use internal::WorkspacePlan;
mod jsonata;
pub mod maintenance;
mod matching;
pub mod npm_lock;
pub mod operations;
mod ranges;
pub mod recommended;
mod rule_index;
mod unlocked_scopes;
use ranges::{Projection, RangeStrategy};
mod literal_scopes;
pub mod migrate;
mod time;
mod versioning;
mod winners;
pub(crate) use matching::Patterns;
use matching::{Constraint, Current, PathFilter};
use semver::Version;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
pub use time::TimeContext;
use time::{Age, Schedule};
use versioning::{Versioning, format_pin, rounded_image_cmp};
pub(crate) use versioning::{
    cpan_perl_pin, docker_month, gitlab_coerced_tag, image_rank, image_tag, observed_image_tag,
};
pub use versioning::{docker_pin, numeric_pin};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Config {
    // Set by the builtin resolver only. Never accept a serialized switch.
    #[serde(skip)]
    projected_groups: bool,
    group_single_updates: Option<bool>,
    update_internal_deps: bool,
    #[serde(rename = "description")]
    _description: Vec<String>,
    #[serde(rename = "$schema")]
    _schema: Option<String>,
    custom_managers: crate::custom::CustomManagers,
    timezone: Option<time::Zone>,
    versioning: Versioning,
    #[serde(skip)]
    root_versioning_explicit: bool,
    range_strategy: Option<RangeStrategy>,
    ignore_deps: Vec<String>,
    ignore_paths: Option<PathFilter<true>>,
    #[serde(skip)]
    managers: BTreeMap<&'static str, ManagerOptions>,
    include_paths: Option<PathFilter<false>>,
    major: Kind,
    minor: Kind,
    patch: Kind,
    digest: Kind,
    pin_digest: Kind,
    enabled_managers: Option<Vec<String>>,
    package_rules: Vec<Rule>,
    enabled: Option<bool>,
    minimum_group_size: Option<usize>,
    group_name: Option<GroupName>,
    group_slug: Option<GroupSlug>,
    separate_major_minor: Option<bool>,
    separate_multiple_major: Option<bool>,
    separate_multiple_minor: Option<bool>,
    separate_minor_patch: Option<bool>,
    allowed_versions: Option<Constraint>,
    ignore_unstable: Option<bool>,
    schedule: Option<Schedule>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age: Option<Age>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age_buffer: Option<Age>,
    #[serde(rename = "minimumReleaseAgeBehaviour")]
    _minimum_release_age_behaviour: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct ManagerOptions {
    schedule: Option<Schedule>,
    timezone: Option<time::Zone>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age: Option<Age>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age_buffer: Option<Age>,
    group_single_updates: Option<bool>,
    enabled: Option<bool>,
    update_internal_deps: Option<bool>,
    ignore_deps: Vec<String>,
    range_strategy: Option<RangeStrategy>,
    ignore_paths: Option<PathFilter<true>>,
    include_paths: Option<PathFilter<false>>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Kind {
    schedule: Option<Schedule>,
    minimum_group_size: Option<usize>,
    group_single_updates: Option<bool>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age: Option<Age>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age_buffer: Option<Age>,
    #[serde(rename = "minimumReleaseAgeBehaviour")]
    _minimum_release_age_behaviour: Option<String>,
    enabled: Option<bool>,
    group_name: Setting<GroupName>,
    group_slug: Setting<GroupSlug>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Rule {
    group_single_updates: Option<bool>,
    #[serde(rename = "description")]
    _description: Vec<String>,
    ignore_deps: Option<Vec<String>>,
    match_categories: Option<Patterns>,
    match_jsonata: Option<jsonata::Expressions>,
    match_source_urls: Option<matching::Selector>,
    match_dep_names: matching::Selector,
    match_dep_types: Option<Patterns>,
    match_current_version: Option<Constraint>,
    match_current_age: Option<current_age::CurrentAge>,
    match_current_value: Option<Current>,
    match_managers: Patterns,
    match_datasources: Patterns,
    match_package_names: matching::Selector,
    match_file_names: matching::Selector,
    match_update_types: Option<Patterns>,
    versioning: Option<Versioning>,
    range_strategy: Option<RangeStrategy>,
    enabled: Option<bool>,
    minimum_group_size: Option<usize>,
    group_name: Setting<GroupName>,
    group_slug: Setting<GroupSlug>,
    separate_major_minor: Option<bool>,
    separate_multiple_major: Option<bool>,
    separate_multiple_minor: Option<bool>,
    separate_minor_patch: Option<bool>,
    allowed_versions: Option<Constraint>,
    ignore_unstable: Option<bool>,
    schedule: Option<Schedule>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age: Option<Age>,
    #[serde(default, deserialize_with = "time::age_override")]
    minimum_release_age_buffer: Option<Age>,
    #[serde(rename = "minimumReleaseAgeBehaviour")]
    _minimum_release_age_behaviour: Option<String>,
}

struct Policy<'a> {
    group_single_updates: bool,
    enabled: bool,
    ignore_unstable: bool,
    schedule: Option<&'a Schedule>,
    age: Age,
    // Absent and explicitly cleared have different meanings for supplied
    // metadata. Resolve the default only after choosing the actual source.
    buffer: Option<Age>,
    group: Option<&'a GroupName>,
    slug: Option<&'a GroupSlug>,
    projected_title: Option<&'a str>,
    minimum: usize,
    major: bool,
    multi_major: bool,
    multi_minor: bool,
    patch: bool,
    allowed: Option<&'a Constraint>,
    range_strategy: Option<RangeStrategy>,
}

impl Rule {
    fn has_current_range(&self) -> bool {
        matches!(self.match_current_version, Some(Constraint::Ranges(_)))
    }

    fn uses_source(&self) -> bool {
        self.match_source_urls.is_some()
            || self
                .match_jsonata
                .as_ref()
                .is_some_and(jsonata::Expressions::uses_source)
    }

    fn accepts_type(&self, dep_type: Option<&str>) -> bool {
        self.match_dep_types
            .as_ref()
            .is_none_or(|set| dep_type.is_some_and(|name| set.matches(name)))
    }

    fn matches(
        &self,
        dep: &Dependency,
        source: Option<&str>,
        name: &str,
        kind: Option<&str>,
    ) -> bool {
        self.accepts_type(kind)
            && self.named_targets(dep, source, name)
            && self
                .match_jsonata
                .as_ref()
                .is_none_or(|e| e.evaluate(dep, name, kind, source) == jsonata::Outcome::Match)
    }

    fn needs_type(&self, dep: &Dependency, source: Option<&str>, name: &str) -> bool {
        if (self.match_dep_types.is_none() && self.match_jsonata.is_none())
            || !self.named_targets(dep, source, name)
        {
            return false;
        }
        match self
            .match_jsonata
            .as_ref()
            .map(|e| e.evaluate(dep, name, None, source))
        {
            Some(jsonata::Outcome::Miss) => false,
            Some(jsonata::Outcome::NeedType) => true,
            _ => self.match_dep_types.is_some(),
        }
    }

    fn named_targets(&self, dep: &Dependency, source: Option<&str>, dep_name: &str) -> bool {
        self.match_managers.matches(&dep.manager)
            && self
                .match_source_urls
                .as_ref()
                .is_none_or(|set| source.is_some_and(|url| set.matches(url)))
            && self.match_categories.as_ref().is_none_or(|set| {
                categories::categories(&dep.manager)
                    .iter()
                    .any(|cat| set.matches(cat))
            })
            && self.match_datasources.matches(&dep.datasource)
            && self.match_package_names.matches(&dep.name)
            && self.match_dep_names.matches(dep_name)
            && self
                .match_current_value
                .as_ref()
                .is_none_or(|v| v.matches(&dep.current))
            && self.match_file_names.matches(&dep.file)
    }
}

// Match **/node_modules/** and **/bower_components/** without compiling
// patterns for every default plan. Only directory components qualify.
fn default_ignored_path(file: &str) -> bool {
    file.rsplit_once('/').is_some_and(|(parent, _)| {
        parent
            .split('/')
            .any(|part| matches!(part, "node_modules" | "bower_components"))
    })
}

impl Config {
    fn manager_range(&self, manager: &str) -> Option<RangeStrategy> {
        self.managers
            .get(manager)
            .and_then(|opts| opts.range_strategy)
    }

    fn manager_zone(&self, manager: &str) -> Option<time::Zone> {
        self.managers.get(manager).and_then(|opts| opts.timezone)
    }

    // Return the manager-local exclusions only for eligible manifests.
    // No layer can clear a root ignoreDeps list.
    fn file_scope(&self, dep: &Dependency) -> Option<&[String]> {
        let options = self.managers.get(dep.manager.as_str());
        if options.is_some_and(|opts| opts.enabled == Some(false)) {
            return None;
        }
        let ignore_paths = options
            .and_then(|opts| opts.ignore_paths.as_ref())
            .or(self.ignore_paths.as_ref());
        let include_paths = options
            .and_then(|opts| opts.include_paths.as_ref())
            .or(self.include_paths.as_ref());
        let excluded = ignore_paths.map_or_else(
            || default_ignored_path(&dep.file),
            |paths| paths.matches(&dep.file),
        );
        if excluded || include_paths.is_some_and(|p| !p.matches(&dep.file)) {
            return None;
        }
        Some(options.map_or(&[], |opts| opts.ignore_deps.as_slice()))
    }

    fn scoped_display(&self) -> bool {
        [&self.major, &self.minor, &self.patch]
            .iter()
            .any(|kind| kind.group_single_updates.is_some())
            || self
                .managers
                .values()
                .any(|opts| opts.group_single_updates.is_some())
            || self
                .package_rules
                .iter()
                .any(|rule| rule.group_single_updates.is_some())
    }

    fn uses_dep_name(&self) -> bool {
        let template = |name: &Setting<GroupName>, slug: &Setting<GroupSlug>| {
            name.resolve(None).is_some_and(GroupName::uses_dep_name)
                || slug.resolve(None).is_some_and(GroupSlug::uses_dep_name)
        };
        !self.ignore_deps.is_empty()
            || self.scoped_display()
            || self.group_single_updates == Some(false)
            || self.group_single_updates.is_some() && self.projected_groups
            || self
                .group_name
                .as_ref()
                .is_some_and(GroupName::uses_dep_name)
            || self
                .group_slug
                .as_ref()
                .is_some_and(GroupSlug::uses_dep_name)
            || [&self.major, &self.minor, &self.patch]
                .iter()
                .any(|kind| template(&kind.group_name, &kind.group_slug))
            || self.package_rules.iter().any(|rule| {
                rule.match_dep_names.configured()
                    || rule
                        .match_jsonata
                        .as_ref()
                        .is_some_and(jsonata::Expressions::uses_dep_name)
                    || rule
                        .ignore_deps
                        .as_ref()
                        .is_some_and(|names| !names.is_empty())
                    || template(&rule.group_name, &rule.group_slug)
            })
    }

    fn versioning(
        &self,
        dep: &Dependency,
        source: Option<&str>,
        dep_type: Option<&str>,
    ) -> Versioning {
        self.package_rules
            .iter()
            .rev()
            .find_map(|r| {
                r.versioning
                    .filter(|_| r.matches(dep, source, &dep.name, dep_type))
            })
            .unwrap_or(self.versioning)
    }
    fn policy(
        &self,
        dep: &Dependency,
        kind: &str,
        current: Option<&Version>,
        source: Option<&str>,
        dep_type: Option<&str>,
    ) -> Policy<'_> {
        let rules = self
            .package_rules
            .iter()
            .filter(|rule| rule.matches(dep, source, &dep.name, dep_type));
        self.policy_for_rules(dep, &dep.name, kind, current, None, rules)
    }

    fn update_policies<'a>(
        &'a self,
        dep: &Dependency,
        dep_name: &str,
        current: Option<&Version>,
        tag: Option<&str>,
        rules: &[&'a Rule],
    ) -> [Policy<'a>; 3] {
        let mut policies = KINDS.map(|kind| {
            self.policy_for_rules(dep, dep_name, kind, current, tag, rules.iter().copied())
        });
        let grouped_slugs = policies
            .each_ref()
            .map(|policy| policy.group.and(policy.slug));
        for policy in &mut policies {
            policy.discard_unused_slug(grouped_slugs.into_iter().flatten());
        }
        policies
    }

    fn policy_for_rules<'a>(
        &'a self,
        dep: &Dependency,
        dep_name: &str,
        kind: &str,
        current: Option<&Version>,
        tag: Option<&str>,
        rules: impl Iterator<Item = &'a Rule>,
    ) -> Policy<'a> {
        let options = match kind {
            "major" => &self.major,
            "minor" => &self.minor,
            "digest" => &self.digest,
            "pinDigest" => &self.pin_digest,
            _ => &self.patch,
        };
        let manager = self.managers.get(dep.manager.as_str());
        let mut p = Policy {
            group_single_updates: options
                .group_single_updates
                .or_else(|| manager.and_then(|opts| opts.group_single_updates))
                .or(self.group_single_updates)
                .unwrap_or(false),
            enabled: options.enabled.unwrap_or(true),
            ignore_unstable: self.ignore_unstable.unwrap_or(true),
            schedule: options
                .schedule
                .as_ref()
                .or_else(|| manager.and_then(|opts| opts.schedule.as_ref()))
                .or(self.schedule.as_ref()),
            age: options
                .minimum_release_age
                .or_else(|| manager.and_then(|opts| opts.minimum_release_age))
                .or(self.minimum_release_age)
                .unwrap_or_default(),
            buffer: options
                .minimum_release_age_buffer
                .or_else(|| manager.and_then(|opts| opts.minimum_release_age_buffer))
                .or(self.minimum_release_age_buffer),
            group: options.group_name.resolve(self.group_name.as_ref()),
            projected_title: None,
            slug: options.group_slug.resolve(
                self.group_slug
                    .as_ref()
                    .filter(|_| matches!(options.group_name, Setting::Inherit)),
            ),
            minimum: options
                .minimum_group_size
                .or(self.minimum_group_size)
                .unwrap_or(1),
            major: self.separate_major_minor.unwrap_or(true),
            multi_major: self.separate_multiple_major.unwrap_or(false),
            multi_minor: self.separate_multiple_minor.unwrap_or(false),
            patch: self.separate_minor_patch.unwrap_or(false),
            allowed: self.allowed_versions.as_ref(),
            range_strategy: self.manager_range(&dep.manager).or(self.range_strategy),
        };
        for rule in rules {
            if rule
                .match_current_version
                .as_ref()
                .is_none_or(|v| current.is_some_and(|c| v.matches_observed(c, tag)))
                && rule
                    .match_update_types
                    .as_ref()
                    .is_none_or(|set| set.matches(kind))
            {
                // ignoreDeps accumulates across matching pre-lookup rules.
                // A later enabled:true cannot remove an exact ignored name.
                if rule
                    .ignore_deps
                    .as_ref()
                    .is_some_and(|names| names.iter().any(|name| name == dep_name))
                {
                    p.enabled = false;
                    break;
                }
                p.enabled = rule.enabled.unwrap_or(p.enabled);
                p.range_strategy = rule.range_strategy.or(p.range_strategy);
                p.schedule = rule.schedule.as_ref().or(p.schedule);
                p.age = rule.minimum_release_age.unwrap_or(p.age);
                p.buffer = rule.minimum_release_age_buffer.or(p.buffer);
                p.ignore_unstable = rule.ignore_unstable.unwrap_or(p.ignore_unstable);
                if let Setting::Explicit(name) = &rule.group_name {
                    p.projected_title = if self.projected_groups
                        && (p.slug.is_some() || p.projected_title.is_some())
                        && !matches!(rule.group_slug, Setting::Explicit(Some(_)))
                    {
                        name.as_ref().and_then(GroupName::raw_slug)
                    } else {
                        None
                    };
                    p.slug = None;
                } else if matches!(rule.group_slug, Setting::Explicit(_)) {
                    p.projected_title = None;
                }
                p.slug = rule.group_slug.resolve(p.slug);
                p.group = rule.group_name.resolve(p.group);
                p.minimum = rule.minimum_group_size.unwrap_or(p.minimum);
                p.group_single_updates =
                    rule.group_single_updates.unwrap_or(p.group_single_updates);
                p.major = rule.separate_major_minor.unwrap_or(p.major);
                p.multi_major = rule.separate_multiple_major.unwrap_or(p.multi_major);
                p.multi_minor = rule.separate_multiple_minor.unwrap_or(p.multi_minor);
                p.patch = rule.separate_minor_patch.unwrap_or(p.patch);
                p.allowed = rule.allowed_versions.as_ref().or(p.allowed);
            }
        }
        p
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Series {
    Combined,
    Major(u64),
    Minor(u64, u64),
}

impl Series {
    fn label(self, base: String) -> String {
        match self {
            Self::Combined => base,
            Self::Major(major) => format!("{base} {major}.x"),
            Self::Minor(major, minor) => format!("{base} {major}.{minor}.x"),
        }
    }
}

impl<'a> Policy<'a> {
    fn uses_dep_type(&self) -> bool {
        self.group.is_some_and(GroupName::uses_dep_type)
            || self.slug.is_some_and(GroupSlug::uses_dep_type)
    }

    fn discard_unused_slug(&mut self, grouped_slugs: impl IntoIterator<Item = &'a GroupSlug>) {
        // An update-type rule may supply a name for only some uses of the
        // same slug setting. The unnamed update types remain ungrouped.
        if self.group.is_none()
            && self.slug.is_some_and(|slug| {
                grouped_slugs
                    .into_iter()
                    .any(|grouped| std::ptr::eq(slug, grouped))
            })
        {
            self.slug = None;
        }
    }

    fn series(&self, kind: &str, next: &Version) -> Series {
        match kind {
            "major" if self.major && self.multi_major => Series::Major(next.major),
            "minor" if self.multi_minor => Series::Minor(next.major, next.minor),
            _ => Series::Combined,
        }
    }

    fn key(&self, dep: &Dependency, kind: &str) -> Result<GroupKey, String> {
        let mut key = self.named_key(dep, kind, &dep.name, None)?;
        if self.slug.is_some_and(|slug| slug.short_label) {
            key.slug = None;
        }
        Ok(key)
    }

    fn named_key(
        &self,
        dep: &Dependency,
        kind: &str,
        dep_name: &str,
        dep_type: Option<&str>,
    ) -> Result<GroupKey, String> {
        let title = self
            .group
            .map(|name| name.render_named(dep, kind, dep_name, dep_type))
            .transpose()?
            .unwrap_or_else(|| format!("{}:{}", dep.datasource, dep.name));
        let title = self.projected_title.map(str::to_owned).unwrap_or(title);
        let slug = self
            .slug
            .map(|s| s.render_named(dep, kind, dep_name, dep_type))
            .transpose()?;
        if slug.is_some() && (self.group.is_none() || title.trim().is_empty()) {
            return Err("groupSlug requires a nonempty groupName".into());
        }
        let variant = match kind {
            "major" if self.major => Variant::Major,
            "patch" if self.patch => Variant::Patch,
            _ => Variant::Combined,
        };
        Ok(GroupKey {
            title,
            slug,
            variant,
        })
    }
}

fn validate_source(text: &str) -> Result<(), &'static str> {
    if text.len() > 2048 {
        return Err("invalid source URL");
    }
    let url = url::Url::parse(text).map_err(|_| "invalid source URL")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_some()
        || url.as_str() != text
    {
        return Err("invalid source URL");
    }
    Ok(())
}

fn split_version(dep: &Dependency) -> (&str, &str) {
    let s = dep.current.as_str();
    if matches!(dep.manager.as_str(), "npm" | "bun")
        && s.contains(" || ")
        && let Some(floor) = crate::providers::peer_floor(s)
    {
        return floor;
    }
    if matches!(dep.manager.as_str(), "mix" | "rebar")
        && dep.datasource == "hex"
        && let Some(raw) = s.strip_prefix("== ")
    {
        return ("== ", raw);
    }
    if s.starts_with("~>") || (dep.manager == "bundler" && s.starts_with(">=")) {
        let raw = s[2..].trim_start_matches([' ', '\t']);
        return (&s[..s.len() - raw.len()], raw);
    }
    for prefix in ["^", "~", "=", "v"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return (prefix, rest);
        }
    }
    ("", s)
}

/// Validated, snapshot-local policy. No global cache or reusable authorization.
pub struct PreparedPlan {
    cfg: Config,
    optional_npm_timestamp: bool,
    projected_defaults: bool,
    node_pin_read_only: bool,
    github_prereleases: BTreeMap<String, BTreeSet<String>>,
    npm_shared: BTreeMap<String, npm_packument::SharedCatalog>,
    node_non_lts: Option<BTreeSet<String>>,
    docker_template: crate::custom::DockerTemplates,
}

/// Resolve the same layers once for manager extraction and policy evaluation.
/// The caller keeps the filtered managers for byte-exact patch reconstruction.
pub fn prepare(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
) -> Result<(PreparedPlan, crate::custom::CustomManagers), String> {
    let cfg = config::read(layers, presets)?;
    validate_node_pin(&cfg, false)?;
    Ok(prepared_policy(cfg, false))
}

// The staged Node locked-pin selection is deliberately only a reviewed read-only policy
// pair. A general pin strategy, a root/manager Node default or a Node
// rule without pin may never enter patch/evidence/publication paths.
fn validate_node_pin(cfg: &Config, read_only: bool) -> Result<(), String> {
    if matches!(cfg.versioning, Versioning::Node)
        || matches!(cfg.range_strategy, Some(RangeStrategy::Pin))
        || cfg
            .managers
            .values()
            .any(|manager| matches!(manager.range_strategy, Some(RangeStrategy::Pin)))
    {
        return Err("node pin requires an explicit reviewed package rule".into());
    }
    for rule in &cfg.package_rules {
        let node = matches!(rule.versioning, Some(Versioning::Node));
        let pin = matches!(rule.range_strategy, Some(RangeStrategy::Pin));
        if (node || pin) && (!read_only || node != pin) {
            return Err(
                "node pin requires a reviewed read-only versioning and strategy pair".into(),
            );
        }
    }
    Ok(())
}

fn prepared_policy(
    mut cfg: Config,
    optional_npm_timestamp: bool,
) -> (PreparedPlan, crate::custom::CustomManagers) {
    let mut custom = std::mem::take(&mut cfg.custom_managers);
    if cfg.enabled == Some(false) {
        custom = crate::custom::CustomManagers::default();
    } else if let Some(names) = &cfg.enabled_managers {
        custom.retain_enabled(names);
    }
    let prepared = PreparedPlan {
        cfg,
        optional_npm_timestamp,
        projected_defaults: false,
        node_pin_read_only: false,
        github_prereleases: BTreeMap::new(),
        npm_shared: BTreeMap::new(),
        node_non_lts: None,
        docker_template: custom.docker(),
    };
    (prepared, custom)
}

/// Prepare ordinary read-only planning with bounded policy exceptions.
#[doc(hidden)]
pub fn prepare_read_only_plan(
    config: &str,
    presets: &BTreeMap<String, String>,
) -> Result<(PreparedPlan, crate::custom::CustomManagers), String> {
    const BEHAVIOUR: &str = "minimumReleaseAgeBehaviour";
    let mut optional = false;
    let cfg = config::read_with(&[config], presets, |layer| {
        if let Some(root) = layer.as_object_mut()
            && root.get("automerge").and_then(serde_json::Value::as_bool) == Some(false)
        {
            // The direct root already opts out. Leave active, inherited and
            // scoped options to the regular unsupported-config checks.
            root.remove("automerge");
            if root
                .get("platformAutomerge")
                .and_then(serde_json::Value::as_bool)
                == Some(false)
            {
                root.remove("platformAutomerge");
            }
        }
        if let Some(value) = layer.get_mut(BEHAVIOUR)
            && value.as_str() == Some("timestamp-optional")
        {
            *value = serde_json::json!("timestamp-required");
            optional = true;
        }
    })?;
    if optional
        && ([
            &cfg.major,
            &cfg.minor,
            &cfg.patch,
            &cfg.digest,
            &cfg.pin_digest,
        ]
        .iter()
        .any(|kind| kind._minimum_release_age_behaviour.is_some())
            || cfg
                .package_rules
                .iter()
                .any(|rule| rule._minimum_release_age_behaviour.is_some()))
    {
        return Err("unsupported scoped timestamp policy".into());
    }
    validate_node_pin(&cfg, true)?;
    let (mut prepared, custom) = prepared_policy(cfg, optional);
    prepared.node_pin_read_only = true;
    Ok((prepared, custom))
}

/// Read-only projection of independently validated Renovate defaults.
/// It is deliberately separate from the legacy planner and from publication
/// commands, and never alters the supplied repository configuration.
pub fn prepare_renovate_defaults(
    config: &str,
    presets: &BTreeMap<String, String>,
) -> Result<(PreparedPlan, crate::custom::CustomManagers), String> {
    let (mut prepared, custom) = prepare_read_only_plan(config, presets)?;
    prepared.projected_defaults = true;
    // An explicit null buffer decodes as Some(Age(0)), not an omitted field.
    // Manager, update-kind and ordered rule overrides still apply afterwards.
    prepared
        .cfg
        .minimum_release_age_buffer
        .get_or_insert(Age(1800));
    Ok((prepared, custom))
}

pub(crate) fn custom_managers(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
) -> Result<crate::custom::CustomManagers, String> {
    prepare(layers, presets).map(|(_, custom)| custom)
}

const KINDS: [&str; 3] = ["major", "minor", "patch"];

fn update_index(current: &Version, next: &Version) -> usize {
    if next.major != current.major {
        0
    } else if next.minor != current.minor {
        1
    } else {
        2
    }
}

// With stable pins and no candidate filters, only the largest stable SemVer of
// each kind can win. Classification depends on current major and minor only.
// The ordinary loop still applies precedence, grouping and per-file policies.
struct ReleaseMaxima<'a> {
    winners: [Option<&'a String>; 3],
    usable: bool,
}

fn stable_maxima<'a>(versions: &'a [String], current: &Version) -> ReleaseMaxima<'a> {
    let mut winners: [Option<(Version, &String)>; 3] = [None, None, None];
    let mut usable = false;
    for raw in versions {
        let Some(v) = Versioning::Semver.candidate(raw, "", 3) else {
            continue;
        };
        usable = true;
        if !v.pre.is_empty() {
            continue;
        }
        let slot = &mut winners[update_index(current, &v)];
        if slot.as_ref().is_none_or(|(winner, _)| v > *winner) {
            *slot = Some((v, raw));
        }
    }
    ReleaseMaxima {
        winners: winners.map(|slot| slot.map(|(_, raw)| raw)),
        usable,
    }
}

fn can_reuse_maxima(manager: &str, current: &Version, policies: &[Policy<'_>; 3]) -> bool {
    current.pre.is_empty()
        && !matches!(manager, "gomod" | "ocb")
        && policies.iter().all(|p| {
            p.age.0 == 0
                && p.allowed.is_none()
                && p.ignore_unstable
                && !p.multi_major
                && !p.multi_minor
        })
}

/// Use the diagnostic variant when deciding whether a scan is complete.
pub fn plan(
    config: &str,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<Group>, String> {
    plan_with_diagnostics(config, deps, releases).map(|(groups, _)| groups)
}

/// Missing lookups and unsupported current constraints suppress only their possible groups.
/// Never infer deletions from a plan with warnings.
pub fn plan_with_diagnostics(
    config: &str,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
) -> Result<(Vec<Group>, Vec<String>), String> {
    plan_layers(&[config], &BTreeMap::new(), deps, releases)
}

/// Apply layers from lowest to highest precedence, resolving only supplied snapshots
/// and built-in presets. No arbitrary remote preset references are fetched.
pub fn plan_layers(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
) -> Result<(Vec<Group>, Vec<String>), String> {
    plan_at(layers, presets, deps, releases, None)
}

/// Run with a trusted clock and publication metadata. Missing release timestamps
/// withhold affected groups when an age requirement is active.
pub fn plan_at(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
    time: Option<&TimeContext>,
) -> Result<(Vec<Group>, Vec<String>), String> {
    plan_with_sources(layers, presets, deps, releases, time, None)
}

/// Captured package source URLs are matching metadata only. No URL is fetched.
/// A missing lookup is distinct from an explicit record of no source URL.
pub fn plan_with_sources(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
    time: Option<&TimeContext>,
    sources: Option<&BTreeMap<String, Option<String>>>,
) -> Result<(Vec<Group>, Vec<String>), String> {
    plan_with_files(layers, presets, deps, releases, time, sources, None)
}

/// Plan against the exact in-memory manifests that produced the dependencies.
/// Dependency types are derived only for applicable rules. The planner never
/// opens the named files or accepts a caller-supplied section label.
pub fn plan_with_files(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
    time: Option<&TimeContext>,
    sources: Option<&BTreeMap<String, Option<String>>>,
    files: Option<&BTreeMap<String, String>>,
) -> Result<(Vec<Group>, Vec<String>), String> {
    let report = plan_report_with_files(layers, presets, deps, releases, time, sources, files)?;
    Ok((report.groups, report.warnings))
}

/// Optional UI labels are independent of stable group IDs used by the publisher.
/// When the map is present, an absent ID means no group label should be shown.
#[derive(Debug, Default)]
pub struct PlanReport {
    pub groups: Vec<Group>,
    pub warnings: Vec<String>,
    pub display_names: Option<BTreeMap<String, String>>,
}

/// Completeness signals from this planning pass. The caller supplies
/// independent SCM, artifact and other lifecycle completeness evidence.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct PlanCompleteness {
    pub complete: bool,
    pub schedule_filtered: bool,
    pub unusable_catalog: bool,
}

struct EvaluatedPlan {
    report: PlanReport,
    schedule_filtered: bool,
    unusable_catalog: bool,
}

// Keep candidates tied to the input until the full group is accepted.
// Held, duplicate and below-minimum candidates never need owned dependencies.
struct Candidate<'a> {
    group_single_updates: bool,
    dep: &'a Dependency,
    next: String,
}

#[derive(Default)]
struct Bucket<'a> {
    minimum: usize,
    updates: Vec<Candidate<'a>>,
    ungrouped: bool,
    explicit_slug: bool,
    // Only the opt-in projection combines different rendered titles.
    // Renovate chooses the first upgrade after sorting by dependency name.
    first_title: Option<(&'a Dependency, String)>,
}

impl<'a> Bucket<'a> {
    fn consider(&mut self, candidate: (&'a Dependency, String), sections: &ranges::Sections<'_>) {
        if self.first_title.as_ref().is_none_or(|old| {
            (sections.dep_name(candidate.0), &candidate.1) < (sections.dep_name(old.0), &old.1)
        }) {
            self.first_title = Some(candidate);
        }
    }
}

/// Return the same executable groups as plan_with_files plus opt-in labels.
pub fn plan_report_with_files(
    layers: &[&str],
    presets: &BTreeMap<String, String>,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
    time: Option<&TimeContext>,
    sources: Option<&BTreeMap<String, Option<String>>>,
    files: Option<&BTreeMap<String, String>>,
) -> Result<PlanReport, String> {
    let (prepared, _) = prepare(layers, presets)?;
    plan_prepared(prepared, deps, releases, time, sources, files)
}

/// Consume one validated policy after extracting dependencies from its snapshot.
pub fn plan_prepared(
    prepared: PreparedPlan,
    deps: &[Dependency],
    releases: &BTreeMap<String, Vec<String>>,
    time: Option<&TimeContext>,
    sources: Option<&BTreeMap<String, Option<String>>>,
    files: Option<&BTreeMap<String, String>>,
) -> Result<PlanReport, String> {
    let skipped = if let Some(files) = files
        && prepared.filter_internal()
        && deps.iter().any(internal::npm)
        && files
            .keys()
            .filter(|p| p.rsplit('/').next() == Some("package.json"))
            .nth(1)
            .is_some()
    {
        internal::discover(files, deps)?.1
    } else {
        Vec::new()
    };
    plan_eligible(
        &prepared,
        deps,
        Resolution::Catalog(releases),
        time,
        sources,
        files,
        &skipped,
    )
    .map(|evaluation| evaluation.report)
}

enum Resolution<'a> {
    Catalog(&'a BTreeMap<String, Vec<String>>),
    Preflight(&'a mut [bool]),
}

fn go_indirect_enabled(
    dep: &Dependency,
    rules: &[&Rule],
    types: &crate::providers::declaration_index::Index<'_>,
) -> bool {
    rules
        .iter()
        .rev()
        .find_map(|rule| {
            if rule.match_update_types.is_none() && rule.match_current_version.is_none() {
                rule.enabled
            } else {
                None
            }
        })
        .unwrap_or_else(|| types.promoted(dep))
}

// Extraction skips unsupported specifiers. Check the decoded manifests
// before allowing a missing timestamp to affect even a sibling update.
fn exact_npm_manifests(files: &BTreeMap<String, String>) -> bool {
    files.iter().all(|(path, text)| {
        if path.rsplit('/').next() != Some("package.json") {
            return true;
        }
        let Some(serde_json::Value::Object(package)) = document::parse_json(text) else {
            return false;
        };
        [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ]
        .iter()
        .all(|&section| {
            package.get(section).is_none_or(|value| {
                value.as_object().is_some_and(|entries| {
                    entries.values().all(|entry| {
                        matches!(section, "dependencies" | "devDependencies")
                            && entry.as_str().is_some_and(|raw| {
                                Version::parse(raw)
                                    .is_ok_and(|v| v.pre.is_empty() && v.build.is_empty())
                            })
                    })
                })
            })
        })
    })
}

fn plan_eligible(
    prepared: &PreparedPlan,
    deps: &[Dependency],
    resolution: Resolution<'_>,
    time: Option<&TimeContext>,
    sources: Option<&BTreeMap<String, Option<String>>>,
    files: Option<&BTreeMap<String, String>>,
    skipped: &[bool],
) -> Result<EvaluatedPlan, String> {
    let cfg = &prepared.cfg;
    let docker_template = prepared.docker_template;
    let empty = BTreeMap::new();
    let (releases, mut preflight) = match resolution {
        Resolution::Catalog(releases) => (releases, None),
        Resolution::Preflight(rows) => (&empty, Some(rows)),
    };
    let mut sections = ranges::Sections::default();
    if prepared.optional_npm_timestamp {
        if deps.is_empty() || preflight.is_some() || !files.is_some_and(exact_npm_manifests) {
            return Err("invalid or unsupported config".into());
        }
        for dep in deps {
            if dep.manager != "npm"
                || dep.datasource != "npm"
                || !Version::parse(&dep.current)
                    .is_ok_and(|version| version.pre.is_empty() && version.build.is_empty())
                || !matches!(
                    sections.declaration(dep, files)?,
                    crate::providers::NpmDeclaration {
                        alias: None,
                        section: "dependencies" | "devDependencies",
                        ..
                    }
                )
            {
                return Err("optional timestamps require exact npm dependencies".into());
            }
        }
    }
    // Digest-only types are looked up after ordinary declaration labels
    // may already borrow the main index.
    let mut digest_types = crate::providers::declaration_index::Index::default();
    let mut current_ages = current_age::Index::default();
    let mut literal_index = literal_scopes::Index::default();
    // Only source-aware snapshots can distinguish the local declaration name
    // from the registry package. Scan each manifest at most once here.
    let mut alias_files = BTreeSet::new();
    let all_names = cfg.uses_dep_name();
    let needs_names = |name: &str| {
        all_names
            || cfg
                .managers
                .get(name)
                .is_some_and(|opts| !opts.ignore_deps.is_empty())
    };
    let npm = needs_names("npm") || needs_names("bun");
    let cargo = needs_names("cargo");
    let terraform = needs_names("terraform");
    if let Some(files) = files
        && (npm || cargo || terraform)
    {
        for (path, manifest) in files {
            if terraform
                && (path.ends_with(".tf") || path.ends_with(".tofu"))
                && manifest.contains("required_providers")
                || npm
                    && path.rsplit('/').next() == Some("package.json")
                    && manifest.contains("npm:")
                || cargo
                    && path.rsplit('/').next() == Some("Cargo.toml")
                    && (manifest.contains('\\')
                        || manifest.split("package").skip(1).any(|tail| {
                            tail.trim_start_matches(['\'', '"'])
                                .trim_start()
                                .starts_with('=')
                        }))
            {
                alias_files.insert(path.as_str());
            }
        }
    }
    let source_rules = cfg.package_rules.iter().any(Rule::uses_source);
    if source_rules && sources.is_none() {
        return Err("source URL rules require explicit metadata".into());
    }
    let root_clock = time
        .map(|t| cfg.timezone.unwrap_or_default().clock(t.now))
        .transpose()?;
    let mut manager_clocks = BTreeMap::new();
    let mut display_names =
        (cfg.group_single_updates.is_some() || cfg.scoped_display()).then(BTreeMap::new);
    if cfg.enabled == Some(false) {
        return Ok(EvaluatedPlan {
            report: PlanReport {
                display_names,
                ..Default::default()
            },
            schedule_filtered: false,
            unusable_catalog: false,
        });
    }
    let rule_index = rule_index::RuleIndex::new(&cfg.package_rules, deps.len());
    let mut applicable = Vec::new();
    let mut groups = BTreeMap::<(GroupKey, Series), Bucket>::new();
    // Borrow the lookup identity and winning labels only within this snapshot.
    let mut maxima = BTreeMap::new();
    let mut blocked = BTreeSet::new();
    let mut warnings = BTreeSet::new();
    let mut schedule_filtered = false;
    let mut unusable_catalog = false;
    let mut unlocked = unlocked_scopes::Memo::new(files);
    for (i, dep) in deps.iter().enumerate() {
        if skipped.get(i) == Some(&true) {
            continue;
        }
        if cfg
            .enabled_managers
            .as_ref()
            .is_some_and(|list| !list.contains(&dep.manager))
        {
            continue;
        }
        let Some(ignored) = cfg.file_scope(dep) else {
            continue;
        };
        let named_declaration = matches!(
            (dep.manager.as_str(), dep.datasource.as_str()),
            ("cargo", "crate") | ("terraform", "terraform-provider")
        ) && alias_files.contains(dep.file.as_str())
            || (all_names || !ignored.is_empty())
                && dep.manager == "elm"
                && dep.datasource == "github-tags"
                && dep.name == "elm/compiler";
        let local_alias =
            (all_names || !ignored.is_empty()) && alias_files.contains(dep.file.as_str());
        let needs_alias = matches!(dep.manager.as_str(), "npm" | "bun")
            && dep.datasource == "npm"
            && (local_alias || files.is_some() && package_manager::registry_name(&dep.name));
        // Resolve the local declaration before the root ignore check. Release
        // and source metadata always remain keyed by the registry identity.
        let alias_type = if named_declaration {
            Some(sections.typed.lookup(dep, files)?)
        } else if needs_alias && (local_alias || dep.name == package_manager::MODERN_YARN) {
            Some(sections.declaration(dep, files)?.section)
        } else {
            None
        };
        let image_alias = (all_names || !ignored.is_empty()) && sections.index_image(dep);
        let alias = needs_alias || named_declaration || image_alias;
        if !cfg.ignore_deps.is_empty() || !ignored.is_empty() {
            let local = if alias_type.is_some() || image_alias {
                sections.dep_name(dep)
            } else {
                &dep.name
            };
            if cfg
                .ignore_deps
                .iter()
                .chain(ignored)
                .any(|name| name == local)
            {
                continue;
            }
        }
        let lookup = format!("{}:{}", dep.datasource, dep.name);
        let source = if source_rules {
            let value = sources
                .and_then(|map| map.get(&lookup))
                .ok_or("incomplete source URL metadata")?;
            if let Some(text) = value {
                validate_source(text)?;
            }
            value.as_deref()
        } else {
            None
        };
        rule_index.select(&dep.name, &mut applicable);
        let rule_name = if image_alias {
            sections.dep_name(dep)
        } else {
            &dep.name
        };
        let typed = alias_type.is_none()
            && applicable
                .iter()
                .any(|rule| rule.needs_type(dep, source, rule_name));
        let dep_type = if alias_type.is_some() {
            alias_type
        } else if typed && crate::providers::declaration_index::supports(dep) {
            Some(sections.typed.lookup(dep, files)?)
        } else if needs_alias || typed {
            Some(sections.declaration(dep, files)?.section)
        } else {
            None
        };
        let action_tool = crate::providers::actions_inputs::Tool::dependency(dep);
        let tool_pin = action_tool.is_some() || dep_type.is_some_and(package_manager::section);
        let dep_name = if alias {
            sections.dep_name(dep)
        } else {
            &dep.name
        };
        let (prefix, raw) = split_version(dep);
        // The local alias and declaration type are now known. Reuse these
        // matches across version selection and all three update kinds.
        applicable.retain(|r| r.matches(dep, source, dep_name, dep_type));
        let default_mode = if docker_template.matches(dep) {
            Versioning::Docker
        } else if prepared.projected_defaults && !cfg.root_versioning_explicit {
            match (dep.manager.as_str(), dep.datasource.as_str()) {
                ("helmv3", "helm") => Versioning::Helm,
                ("terraform", "terraform-provider") => Versioning::Hashicorp,
                ("nuget", "nuget") => Versioning::Nuget,
                ("cargo", "crate") => Versioning::Cargo,
                ("bundler", "rubygems") => Versioning::Ruby,
                ("pip_requirements", "pypi") => Versioning::Pep440,
                ("maven", "maven") => Versioning::Maven,
                ("gradle", "maven") => Versioning::Gradle,
                ("github-actions", "github-tags") => Versioning::GithubActions,
                ("composer", "packagist") => Versioning::Composer,
                ("bazel-module", "bazel") => Versioning::BazelModule,
                ("devbox", "devbox") => Versioning::Devbox,
                ("elm", "elm-package" | "github-tags") => Versioning::Elm,
                ("mix" | "rebar", "hex") => Versioning::Hex,
                // The pinned ordinary Go datasource defaults to SemVer.
                // The distinct gomod profile requires an explicit choice.
                _ => cfg.versioning,
            }
        } else {
            cfg.versioning
        };
        let mode = applicable
            .iter()
            .rev()
            .find_map(|r| r.versioning)
            .unwrap_or(default_mode);
        let github_prereleases = prepared.github_prereleases.get(&lookup);
        if github_prereleases.is_some() && !matches!(mode, Versioning::Semver) {
            return Err("unsupported observed GitHub versioning".into());
        }
        let node_non_lts = match lookup.as_str() {
            node_index::KEY => prepared.node_non_lts.as_ref(),
            // For setup-node the upstream node comparator combines the
            // same UTC schedule with GitHub's release stability flag.
            "github-releases:actions/node-versions" => github_prereleases,
            _ => None,
        };
        if node_non_lts.is_some() && !matches!(mode, Versioning::Semver) {
            return Err("unsupported observed Node versioning".into());
        }
        let node_mode = matches!(mode, Versioning::Node);
        let locked_node = if node_mode {
            if !prepared.node_pin_read_only
                || dep.manager != "npm"
                || dep.datasource != "npm"
                || dep.name != "@types/node"
                || alias
                || dep_name != dep.name
                || !matches!(prefix, "^" | "~")
                || dep_type != Some("devDependencies")
                || mode.current(raw).is_none()
                || time.is_none()
                || applicable.iter().any(|rule| {
                    rule.match_current_version.is_some() || rule.match_current_age.is_some()
                })
            {
                return Err(
                    "node pin requires a reviewed direct @types/node dev range and trusted time"
                        .into(),
                );
            }
            let locked = current_ages
                .npm_label(dep, files)
                .and_then(|label| mode.current(label))
                .ok_or("node pin requires a verified direct npm lock version")?;
            Some(locked)
        } else {
            None
        };
        let exact = matches!(mode, Versioning::Exact);
        if exact
            && applicable.iter().any(|rule| {
                rule.match_current_version.is_some() || rule.match_current_age.is_some()
            })
        {
            return Err("exact versioning cannot evaluate current version or age selectors".into());
        }
        let same_major = matches!(mode, Versioning::SameMajor);
        if same_major
            && (dep.datasource != "npm"
                || dep.manager != "npm"
                || tool_pin
                || !matches!(prefix, "" | "v")
                || mode.current(raw).is_none())
        {
            return Err("same-major requires a canonical stable literal npm dependency".into());
        }
        if same_major
            && applicable.iter().any(|rule| {
                rule.match_current_version.is_some() || rule.match_current_age.is_some()
            })
        {
            return Err("same-major cannot evaluate current version or age selectors".into());
        }
        let literal_ecosystem = mode.literal_ecosystem();
        if literal_ecosystem.is_some_and(|(manager, datasource)| {
            let compiler = matches!(mode, Versioning::Elm)
                && dep.manager == "elm"
                && dep.datasource == "github-tags"
                && dep.name == "elm/compiler";
            let hex = matches!(mode, Versioning::Hex) && dep.manager == "rebar";
            (dep.manager != manager && !hex)
                || (dep.datasource != datasource && !compiler)
                || !mode.literal_prefix(prefix)
                || mode.current(raw).is_none()
        }) {
            return Err(
                "ecosystem versioning requires its canonical stable literal dependency".into(),
            );
        }
        if literal_ecosystem.is_some()
            && applicable.iter().any(|rule| {
                rule.match_current_version.is_some() || rule.match_current_age.is_some()
            })
        {
            return Err("unsupported literal ecosystem current-version selector".into());
        }
        let github_action_literal = matches!(mode, Versioning::GithubActions);
        let maven_literal = matches!(mode, Versioning::Maven);
        let gradle_literal = matches!(mode, Versioning::Gradle);
        let gitlab_coerced = matches!(mode, Versioning::SemverCoerced);
        let gitlab_quoted = if gitlab_coerced {
            let content = files
                .and_then(|files| files.get(&dep.file))
                .ok_or("coerced GitLab tags require the original include")?;
            crate::providers::gitlab_coerced_scope(dep, content)?
        } else {
            false
        };
        let perl_literal = matches!(mode, Versioning::Perl);
        if perl_literal {
            let content = files
                .and_then(|files| files.get(&dep.file))
                .ok_or("Perl module versioning requires the original declaration")?;
            crate::providers::cpan_perl_scope(dep, content)?;
        }
        let numeric_coordinate = maven_literal || gradle_literal || gitlab_coerced || perl_literal;
        let floating_action = github_action_literal
            && mode
                .current(raw)
                .is_some_and(|(_, precision)| precision < 3);
        let composer_literal = matches!(mode, Versioning::Composer);
        let composer_caret = composer_literal && prefix == "^";
        if composer_literal {
            literal_index.composer(files, dep)?;
        }
        if matches!(mode, Versioning::BazelModule) {
            literal_index.bazel(files, dep)?;
        }
        if matches!(mode, Versioning::Devbox) && !literal_scopes::devbox_generic(&dep.name) {
            return Err("Devbox tool-specific versioning requires an independent profile".into());
        }
        let hex_literal = matches!(mode, Versioning::Hex);
        if hex_literal {
            literal_index.hex(files, dep)?;
        }
        let cargo_literal = matches!(mode, Versioning::Cargo);
        if cargo_literal {
            unlocked.cargo(&dep.file)?;
        }
        let nuget_default = matches!(mode, Versioning::Nuget);
        if nuget_default {
            unlocked.nuget(&dep.file)?;
        }
        let npm = matches!(mode, Versioning::Npm);
        if npm && (dep.datasource != "npm" || !matches!(dep.manager.as_str(), "npm" | "bun")) {
            return Err("npm versioning requires an npm or Bun manifest".into());
        }
        let calendar = matches!(mode, Versioning::DockerCalendar);
        if calendar && dep.datasource != "docker" {
            return Err("docker-calendar requires a Docker datasource".into());
        }
        let docker =
            !calendar && (dep.datasource == "docker" || matches!(mode, Versioning::Docker));
        let rounded = matches!(mode, Versioning::DockerRounded);
        if rounded && dep.datasource != "docker" {
            return Err("docker-rounded requires a Docker datasource".into());
        }
        let extended =
            dep.datasource == "docker" && (rounded || matches!(mode, Versioning::Docker));
        let mut numbers = versioning::ImageNumbers::default();
        // Hosted actions runners use provider-defined calendar labels, including
        // the leading zero in Ubuntu release months. Never pad a registry tag.
        let runner = dep.manager == "github-actions" && dep.datasource == "github-runners";
        let cargo_requirement = dep.manager == "cargo"
            && dep.datasource == "crate"
            && prefix.is_empty()
            && matches!(mode, Versioning::Semver)
            && raw.matches('.').count() < 2;
        let ruby_range = dep.manager == "bundler"
            && dep.datasource == "rubygems"
            && (prefix.starts_with("~>") || prefix.starts_with(">="));
        let (current, flavor) = if let Some(locked) = locked_node {
            (Some(locked), "")
        } else if exact {
            // Literal exact strings have no numeric ordering. Do not let a
            // manager's numeric fallback turn them into ordinary updates.
            (None, "")
        } else if calendar {
            (mode.current(&dep.current), "")
        } else if cargo_requirement || ruby_range || action_tool.is_some() {
            (numeric_pin(raw), "")
        } else if runner {
            (
                crate::providers::runner_version(&dep.name, &dep.current),
                "",
            )
        } else if docker {
            let tag = if extended {
                observed_image_tag(&dep.current)
            } else {
                image_tag(raw, false)
            };
            match tag {
                Some(tag)
                    if dep.current.len() <= 128
                        && (tag.precision == 3 || !matches!(mode, Versioning::Semver)) =>
                {
                    numbers = tag.numbers;
                    (Some((tag.version, tag.precision)), tag.suffix)
                }
                _ => (None, ""),
            }
        } else {
            (mode.current(raw), "")
        };
        let go_path = (dep.manager == "gomod" && dep.datasource == "go")
            .then(|| crate::lockfile::go_sums::PathMajor::parse(&dep.name));
        let go_commit = go_path
            .filter(|_| matches!(mode, Versioning::Semver))
            .and_then(|_| versioning::go_pseudo_commit(&dep.current));
        let current =
            current.filter(|(version, _)| go_path.is_none_or(|path| path.accepts(version)));
        let installed = current.as_ref().map(|(v, _)| v);
        let current_tag = extended.then_some(dep.current.as_str());
        if extended
            && installed.is_some_and(|v| v.pre.as_str().contains('-'))
            && applicable.iter().any(|rule| rule.has_current_range())
        {
            return Err("Docker underscore markers cannot use SemVer constraints".into());
        }
        if numbers.wide && applicable.iter().any(|rule| rule.has_current_range()) {
            return Err("wide Docker tags cannot use SemVer constraints".into());
        }
        let mut policies = cfg.update_policies(dep, dep_name, installed, current_tag, &applicable);
        let mut digest_policy = go_commit.as_ref().map(|_| {
            cfg.policy_for_rules(
                dep,
                dep_name,
                "digest",
                installed,
                current_tag,
                applicable.iter().copied(),
            )
        });
        let needs_age = applicable
            .iter()
            .any(|rule| rule.match_current_age.is_some());
        // A typed Go declaration carries the manager's pre-lookup default.
        // A rule that needs the candidate version or update kind cannot opt
        // it in before lookup. Keep untyped plans on their existing path.
        let dep_type = if dep.manager == "gomod"
            && dep_type.is_none()
            && (needs_age || policies.iter().any(Policy::uses_dep_type))
        {
            Some(sections.typed.lookup(dep, files)?)
        } else {
            dep_type
        };
        if dep.manager == "gomod"
            && dep_type == Some("indirect")
            && !go_indirect_enabled(dep, &applicable, &sections.typed)
        {
            continue;
        }
        if needs_age {
            // Age rules can label a group but cannot enable a dependency.
            // Skip lock inspection for ignored and fully disabled declarations.
            if !policies.iter().any(|policy| policy.enabled) {
                continue;
            }
            let elapsed = current_ages.elapsed(dep, &lookup, time, releases, files)?;
            let count = applicable.len();
            applicable.retain(|rule| {
                rule.match_current_age
                    .as_ref()
                    .is_none_or(|age| elapsed.is_some_and(|seconds| age.matches(seconds)))
            });
            if count != applicable.len() {
                let dep_name = if alias {
                    sections.dep_name(dep)
                } else {
                    &dep.name
                };
                policies = cfg.update_policies(dep, dep_name, installed, current_tag, &applicable);
                digest_policy = go_commit.as_ref().map(|_| {
                    cfg.policy_for_rules(
                        dep,
                        dep_name,
                        "digest",
                        installed,
                        current_tag,
                        applicable.iter().copied(),
                    )
                });
            }
        }
        if let Some(policy) = &mut digest_policy {
            policy.discard_unused_slug(policies.iter().filter_map(|p| p.group.and(p.slug)));
        }
        let mut permits = |schedule: &Schedule| -> Result<bool, String> {
            if schedule.unrestricted() {
                return Ok(true);
            }
            let Some(zone) = cfg.manager_zone(&dep.manager) else {
                return schedule.permits(root_clock);
            };
            let Some(time) = time else {
                return schedule.permits(None);
            };
            let clock = match manager_clocks.entry(dep.manager.as_str()) {
                Entry::Occupied(entry) => *entry.get(),
                Entry::Vacant(entry) => *entry.insert(zone.clock(time.now)?),
            };
            schedule.permits(Some(clock))
        };
        for policy in &mut policies {
            if policy.enabled
                && let Some(schedule) = policy.schedule
            {
                policy.enabled = permits(schedule)?;
                // This window may suppress a desired update before lookup.
                // That absence alone cannot establish that an open PR is stale.
                schedule_filtered |= !policy.enabled;
            }
            if policy.enabled && policy.age.0 > 0 {
                // A runtime and its action tag share a manager but not
                // release metadata. Never assign the page's default to
                // the tag, other label inputs, or an explicit zero.
                let default_buffer = if github_prereleases.is_some() {
                    Age(30 * 60)
                } else {
                    Age::default()
                };
                policy.age.0 = policy
                    .age
                    .0
                    .checked_add(policy.buffer.unwrap_or(default_buffer).0)
                    .ok_or("minimumReleaseAge plus buffer exceeds supported duration")?;
                if time.is_none() {
                    return Err("minimumReleaseAge requires a trusted time context".into());
                }
            }
        }
        if !policies.iter().any(|p| p.enabled) {
            continue;
        }
        if (numbers.wide || matches!(current, Some((_, 4..))))
            && (policies
                .iter()
                .any(|p| matches!(p.allowed, Some(Constraint::Ranges(_))))
                || applicable.iter().any(|rule| rule.has_current_range()))
        {
            return Err("extended Docker tags cannot use SemVer constraints".into());
        }
        // Config validation forbids update-type selectors on rangeStrategy.
        // The effective strategy is therefore identical across all kinds.
        if same_major
            && policies
                .iter()
                .any(|policy| policy.range_strategy.is_some() || policy.allowed.is_some())
        {
            return Err("same-major cannot evaluate numeric constraints or range strategy".into());
        }
        if literal_ecosystem.is_some()
            && policies.iter().any(|policy| {
                (policy.range_strategy.is_some()
                    && !((gitlab_coerced || perl_literal)
                        && matches!(policy.range_strategy, Some(RangeStrategy::Replace))))
                    || policy.allowed.is_some()
                    || ((nuget_default || floating_action) && policy.age.0 > 0)
            })
        {
            return Err("unsupported literal ecosystem constraints or release-age policy".into());
        }
        let projection = if node_mode {
            if policies.iter().any(|policy| {
                !matches!(policy.range_strategy, Some(RangeStrategy::Pin))
                    || policy.allowed.is_some()
                    || policy.ignore_unstable != policies[0].ignore_unstable
            }) {
                return Err("unsupported reviewed Node range or candidate constraint".into());
            }
            None
        } else if exact {
            if policies
                .iter()
                .any(|policy| policy.range_strategy.is_some() || policy.allowed.is_some())
            {
                return Err(
                    "exact versioning cannot evaluate numeric constraints or range strategy".into(),
                );
            }
            None
        } else if gitlab_coerced || perl_literal {
            // Exact observed labels, not a range projection.
            None
        } else {
            policies[0]
                .range_strategy
                .or_else(|| npm.then_some(RangeStrategy::Auto))
                .or_else(|| {
                    (prepared.projected_defaults
                        && dep.manager == "npm"
                        && dep.datasource == "npm"
                        && matches!(mode, Versioning::Semver))
                    .then_some(RangeStrategy::Auto)
                })
                .or_else(|| ruby_range.then_some(RangeStrategy::Replace))
                .map(|strategy| {
                    let section = if matches!(strategy, RangeStrategy::Auto) {
                        Some(sections.declaration(dep, files)?.section)
                    } else {
                        None
                    };
                    Projection::resolve(strategy, dep, mode, prefix, raw, section)
                })
                .transpose()?
        };
        if !node_mode
            && policies
                .iter()
                .any(|policy| matches!(policy.range_strategy, Some(RangeStrategy::Pin)))
        {
            return Err("pin requires a reviewed Node plan".into());
        }
        if !exact
            && matches!(dep.manager.as_str(), "npm" | "bun")
            && dep.current.contains(" || ")
            && !projection.is_some_and(Projection::widens_peer)
        {
            return Err("peer disjunction requires automatic widening".into());
        }
        // Resolve only effective template fields. Unmatched or overridden
        // rules should not require a source manifest for unrelated jobs.
        let dep_type = if dep_type.is_none() && policies.iter().any(Policy::uses_dep_type) {
            Some(if crate::providers::declaration_index::supports(dep) {
                sections.typed.lookup(dep, files)?
            } else {
                sections.declaration(dep, files)?.section
            })
        } else {
            dep_type
        };
        // Auto range policy may have initialized the declaration index.
        let dep_name = if alias {
            sections.dep_name(dep)
        } else {
            &dep.name
        };
        if exact {
            if dep.current.is_empty() || dep.current.chars().any(char::is_control) {
                return Err("invalid exact version".into());
            }
            // Exact versioning never orders or advances a release. A nonempty
            // catalog is still required so an absent lookup cannot authorize
            // pruning an otherwise desired group.
            if let Some(rows) = &mut preflight {
                for (kind, policy) in KINDS.iter().zip(&policies) {
                    policy.named_key(dep, kind, dep_name, dep_type)?;
                }
                rows[i] = true;
                continue;
            }
            let missing = !releases.get(&lookup).is_some_and(|versions| {
                versions
                    .iter()
                    .any(|version| !version.is_empty() && !version.chars().any(char::is_control))
            });
            if missing {
                unusable_catalog = true;
                warnings.insert(format!("{lookup}: missing releases"));
            }
            for (kind, policy) in KINDS.iter().zip(&policies) {
                let key = policy.named_key(dep, kind, dep_name, dep_type)?;
                if missing && policy.enabled {
                    blocked.insert(key);
                }
            }
            continue;
        }
        // Public scope selection stops at the same point as an offline
        // release read, after the effective rules and schedules are known.
        if let Some(rows) = &mut preflight {
            if current.is_none() {
                return Err("unsupported current version for public lookup".into());
            }
            for (kind, policy) in KINDS.iter().zip(&policies) {
                policy.named_key(dep, kind, dep_name, dep_type)?;
            }
            if let Some(policy) = &digest_policy
                && (dep_type.is_some() || !policy.uses_dep_type())
            {
                policy.named_key(dep, "digest", dep_name, dep_type)?;
            }
            rows[i] = true;
            continue;
        }
        let versions = releases.get_key_value(&lookup);
        let (Some((current, precision)), Some((identity, versions))) = (&current, versions) else {
            let reason = if current.is_none() {
                "unsupported current version"
            } else {
                "missing releases"
            };
            warnings.insert(format!("{lookup}: {reason}"));
            for (kind, policy) in KINDS.iter().zip(&policies) {
                if policy.enabled {
                    blocked.insert(policy.named_key(dep, kind, dep_name, dep_type)?);
                }
            }
            if let Some(policy) = &digest_policy
                && policy.enabled
            {
                let mut digest_type = dep_type;
                if digest_type.is_none() && policy.uses_dep_type() && files.is_some() {
                    digest_type = Some(digest_types.lookup(dep, files)?);
                }
                if digest_type.is_some() || !policy.uses_dep_type() {
                    blocked.insert(policy.named_key(dep, "digest", dep_name, digest_type)?);
                }
            }
            continue;
        };
        let keys = [
            policies[0].named_key(dep, KINDS[0], dep_name, dep_type)?,
            policies[1].named_key(dep, KINDS[1], dep_name, dep_type)?,
            policies[2].named_key(dep, KINDS[2], dep_name, dep_type)?,
        ];
        if (same_major || node_mode || literal_ecosystem.is_some()) && versions.is_empty() {
            unusable_catalog = true;
            warnings.insert(format!("{lookup}: missing releases"));
            for (key, policy) in keys.into_iter().zip(&policies) {
                if policy.enabled {
                    blocked.insert(key);
                }
            }
            continue;
        }
        // A subset of the upstream coercion grammar is explicitly supported.
        // Never silently discard a potentially higher valid upstream release.
        if node_mode
            && versions
                .iter()
                .any(|raw| mode.candidate(raw, prefix, *precision).is_none())
        {
            return Err("node pin requires a canonical npm release catalog".into());
        }
        if (same_major || literal_ecosystem.is_some())
            && versions
                .iter()
                .any(|raw| mode.candidate(raw, prefix, *precision).is_none())
        {
            return Err("restricted versioning requires a canonical stable release catalog".into());
        }
        if gitlab_coerced {
            if !versions.iter().any(|label| label == &dep.current) {
                return Err("coerced GitLab tags require the exact observed current label".into());
            }
            let mut ranks = BTreeMap::new();
            for label in versions {
                let (rank, precision) =
                    gitlab_coerced_tag(label).ok_or("unsupported coerced GitLab tag")?;
                if (!gitlab_quoted && precision < 3 && !label.starts_with('v'))
                    || ranks.insert(rank, label).is_some_and(|old| old != label)
                {
                    return Err("ambiguous coerced GitLab tag or unquoted numeric scalar".into());
                }
            }
        }
        if perl_literal {
            if !versions.iter().any(|label| label == &dep.current) {
                return Err(
                    "Perl module versioning requires the exact observed current label".into(),
                );
            }
            let mut ranks = BTreeMap::new();
            for label in versions {
                let (rank, _) = cpan_perl_pin(label).ok_or("unsupported Perl module version")?;
                if ranks.insert(rank, label).is_some_and(|old| old != label) {
                    return Err("ambiguous Perl module numeric rank".into());
                }
            }
        }
        // The pinned Gradle comparator orders an added numeric zero above
        // a shorter label, but lookup does not reliably yield an update kind
        // when the numeric major/minor/patch tuple is unchanged. Hold such a
        // catalog instead of hanging or manufacturing an update kind.
        if gradle_literal
            && versions.iter().any(|label| {
                numeric_pin(label).is_some_and(|(v, width)| v == *current && width > *precision)
            })
        {
            return Err(
                "Gradle equal numeric tuple requires precision-specific update review".into(),
            );
        }
        // Without a currently satisfying Composer release, the pinned range
        // lookup can report invalid-value. Do not guess that current using a
        // later outside-range release or an unobserved lower bound.
        if composer_caret
            && !versions.iter().any(|label| {
                mode.candidate(label, prefix, *precision)
                    .is_some_and(|candidate| literal_scopes::caret_contains(current, &candidate))
            })
        {
            return Err("Composer caret requires a satisfying observed current release".into());
        }
        // Reuse decoding that selection already performs. A parsed release
        // need not advance the version to establish catalog coverage.
        let mut usable = false;
        let catalog_base;
        let current = if dep.manager == "npm"
            && matches!(policies[0].range_strategy, Some(RangeStrategy::Bump))
            && matches!(projection, Some(Projection::Exact))
        {
            use ranges::CatalogBase;
            catalog_base = ranges::npm_bump_base(dep, files, versions, current, mode);
            match &catalog_base {
                CatalogBase::Published(version) => {
                    usable = true;
                    version
                }
                CatalogBase::Declared => current,
                CatalogBase::Unsatisfied => continue,
                CatalogBase::Unusable => {
                    unusable_catalog = true;
                    continue;
                }
                CatalogBase::Empty => {
                    unusable_catalog = true;
                    warnings.insert(format!("{lookup}: missing releases"));
                    for (key, policy) in keys.into_iter().zip(&policies) {
                        if policy.enabled {
                            blocked.insert(key);
                        }
                    }
                    continue;
                }
            }
        } else {
            current
        };
        // Renovate's getBucket returns "latest" before checking any finer
        // split flags. Keep one winner per declaration when every effective
        // policy requests that mode, even if their rendered names differ.
        let node_context = if node_mode || node_non_lts.is_some() {
            let clock = time.ok_or("node pin requires trusted time")?;
            let current_label = current.to_string();
            Some((
                clock.now,
                versions.iter().any(|label| label == &current_label),
                !current.pre.is_empty()
                    || node_non_lts.is_some_and(|flags| flags.contains(&current_label)),
            ))
        } else {
            None
        };
        let latest_only = policies.iter().all(|policy| !policy.major);
        // Values outside SemVer cannot be used in ranges or in a
        // numeric branch series. Skip such releases before selection.
        let allow_wide = extended
            && !applicable.iter().any(|rule| rule.has_current_range())
            && !policies.iter().any(|p| {
                p.multi_major || p.multi_minor || matches!(p.allowed, Some(Constraint::Ranges(_)))
            });
        let kind_index = |next: &Version, candidate: versioning::ImageNumbers<'_>| {
            if numbers.wide || candidate.wide {
                numbers.changed(&candidate).min(2)
            } else {
                update_index(current, next)
            }
        };
        let mut best = winners::Winners::new();
        let npm_shared = prepared.npm_shared.get(identity);
        let cache_key = (identity.as_str(), current.major, current.minor);
        let mut full = versions.as_slice();
        let mut reduced = &[][..];
        if versions.len() >= 32
            // Name-only maxima cannot see source flags or an owner-specific
            // npm latest cap. Do not truncate a shared catalog before filtering.
            && npm_shared.is_none()
            && github_prereleases.is_none()
            && node_non_lts.is_none()
            && projection.is_none()
            && !cargo_requirement
            && !runner
            && !tool_pin
            && !docker
            && matches!(mode, Versioning::Semver)
            && can_reuse_maxima(&dep.manager, current, &policies)
            && (maxima.len() < 64 || maxima.contains_key(&cache_key))
        {
            full = &[];
            let summary = maxima
                .entry(cache_key)
                .or_insert_with(|| stable_maxima(versions, current));
            reduced = summary.winners.as_slice();
            usable = summary.usable;
        }
        for raw in full.iter().chain(reduced.iter().flatten().copied()) {
            let mut candidate_numbers = versioning::ImageNumbers::default();
            let candidate = if let Some(tool) = action_tool {
                tool.candidate(raw, current, *precision)
            } else if tool_pin {
                if npm && mode.candidate(raw, prefix, *precision).is_none() {
                    continue;
                }
                package_manager::candidate(&dep.name, raw)
            } else if ruby_range {
                numeric_pin(raw).map(|(v, _)| v)
            } else if cargo_requirement {
                let parsed = Version::parse(raw).ok();
                usable |= parsed.is_some();
                parsed.filter(|v| {
                    // A bare Cargo requirement is a caret range. Compatible
                    // releases can change a lock, but never this manifest.
                    v.pre.is_empty()
                        && (v.major != current.major
                            || (*precision == 2 && current.major == 0 && v.minor != current.minor))
                })
            } else if runner {
                crate::providers::runner_version(&dep.name, raw).map(|(version, _)| version)
            } else if docker {
                if raw.len() > 128 || !extended && raw.starts_with('v') != (prefix == "v") {
                    continue;
                }
                let tag = if extended {
                    observed_image_tag(raw)
                } else {
                    image_tag(raw.strip_prefix('v').unwrap_or(raw), false)
                };
                usable |= tag.is_some();
                tag.filter(|tag| {
                    tag.suffix == flavor
                        && tag.precision == *precision
                        && (allow_wide || !tag.numbers.wide)
                })
                .map(|tag| {
                    candidate_numbers = tag.numbers;
                    tag.version
                })
            } else {
                mode.candidate(raw, prefix, *precision)
            };
            let Some(next) = candidate else {
                continue;
            };
            usable = true;
            if npm_shared.is_some_and(|catalog| !catalog.admits(current, &next)) {
                continue;
            }
            if projection.is_some_and(|range| !range.changes(raw, current, &next)) {
                continue;
            }
            let advances = if nuget_default {
                // The fixture-backed bare NuGet default can match newer
                // resolved versions without advancing the manifest minimum.
                false
            } else if floating_action {
                // Do not move within the currently floating major/minor
                // line. A new candidate must represent a different line.
                action_tags::advances(
                    *precision,
                    current.major,
                    current.minor,
                    next.major,
                    next.minor,
                )
            } else if composer_caret {
                next > *current && !literal_scopes::caret_contains(current, &next)
            } else if cargo_literal && prefix.is_empty() {
                // A canonical bare Cargo declaration is an implicit caret.
                // In-range releases can update a lock but not this manifest.
                next > *current
                    && if current.major != 0 {
                        next.major > current.major
                    } else if current.minor != 0 {
                        next.major != 0 || next.minor > current.minor
                    } else {
                        true
                    }
            } else if same_major {
                // The pinned comparator treats major zero as lacking a
                // strictly greater version, and otherwise advances only a
                // release whose major exceeds the declared major. All valid
                // same-major releases are still catalog coverage.
                current.major != 0 && next.major > current.major
            } else if extended {
                // A rounded tie may hide an update. Conversely, a later
                // component must never turn an exact downgrade into an update.
                image_rank(&next, candidate_numbers) > image_rank(current, numbers)
                    && (!rounded
                        || rounded_image_cmp(&next, candidate_numbers, current, numbers).is_gt())
            } else {
                next.cmp_precedence(current).is_gt()
            };
            if !advances
                || go_path.is_some_and(|path| !path.accepts(&next))
                || (matches!(dep.manager.as_str(), "gomod" | "ocb")
                    && next.major != current.major
                    && next.major >= 2)
            {
                continue;
            }
            let index = kind_index(&next, candidate_numbers);
            let policy = &policies[index];
            let candidate_tag = extended.then_some(raw.as_str());
            if !policy.enabled
                || policy
                    .allowed
                    .is_some_and(|r| !r.matches_observed(&next, candidate_tag))
                || (policy.ignore_unstable
                    && node_non_lts.is_none()
                    && github_prereleases.is_some_and(|names| names.contains(raw)))
                || (!node_mode
                    && policy.ignore_unstable
                    && !next.pre.is_empty()
                    && (current.pre.is_empty()
                        || if extended {
                            numbers.changed(&candidate_numbers) < 3
                        } else {
                            (next.major, next.minor, next.patch)
                                != (current.major, current.minor, current.patch)
                        }))
            {
                continue;
            }
            if let Some((now, current_present, current_unstable)) = node_context
                && !crate::node_lts::candidate_allowed(
                    current.major,
                    current_present,
                    current_unstable,
                    next.major,
                    !next.pre.is_empty() || node_non_lts.is_some_and(|flags| flags.contains(raw)),
                    policy.ignore_unstable,
                    now,
                )
            {
                continue;
            }
            if policy.ignore_unstable
                && let Some(tool) = action_tool
                && let Some(clock) = time
                && !tool.allows_major(current.major, next.major, clock.now)
            {
                continue;
            }
            if policy.age.0 > 0 {
                let ctx = time.ok_or("missing time context")?;
                if let Some(published) = ctx.published.get(&lookup).and_then(|all| all.get(raw)) {
                    if ctx.now.saturating_sub(*published) < policy.age.0 {
                        continue;
                    }
                } else if !prepared.optional_npm_timestamp {
                    warnings.insert(format!("{lookup}: missing release timestamp"));
                    blocked.insert(keys[index].clone());
                    continue;
                }
            }
            let key = (!latest_only).then(|| (&keys[index], policy.series(KINDS[index], &next)));
            let observed =
                if extended || go_commit.is_some() || github_action_literal || numeric_coordinate {
                    raw.as_str()
                } else {
                    ""
                };
            best.consider(
                key,
                (next, candidate_numbers, observed),
                |(candidate, digits, label), (previous, old_digits, previous_label)| {
                    if rounded {
                        !rounded_image_cmp(candidate, *digits, previous, *old_digits).is_lt()
                    } else if extended {
                        // Renovate uses the last element of a stable sort.
                        // Equal spellings of the current pin were excluded above.
                        image_rank(candidate, *digits) >= image_rank(previous, *old_digits)
                    } else if maven_literal {
                        // Maven considers trailing zeroes equal; fixed
                        // lookup uses the last input spelling on a tie.
                        candidate >= previous
                    } else if gradle_literal || github_action_literal {
                        // Numeric Gradle compares the longer token sequence
                        // above its equivalent shorter one.
                        // For canonically spelled equivalent labels the
                        // longer observed numeric tag is the stable tie-break.
                        action_tags::prefers(
                            candidate.cmp(previous),
                            label.len(),
                            previous_label.len(),
                        )
                    } else {
                        candidate > previous
                    }
                },
            );
        }
        unusable_catalog |= !usable;
        for (selected, (next, candidate_numbers, observed)) in best.ordered() {
            // Release selection precedes branch naming. Only the winning
            // candidate supplies the title, series and minimum group size.
            let index = kind_index(&next, candidate_numbers);
            // A changed Go pseudo-version commit becomes a digest update
            // after ordinary version checks. Do not reopen candidate selection.
            let promoted = digest_policy.as_ref().filter(|_| {
                go_commit
                    .as_ref()
                    .is_some_and(|old| old.changed_to(observed))
            });
            let mut emitted_type = dep_type;
            let (policy, kind, name) = if let Some(policy) = promoted {
                if !policy.enabled || policy.allowed.is_some_and(|r| !r.matches(&next)) {
                    continue;
                }
                if emitted_type.is_none() && policy.uses_dep_type() {
                    emitted_type = Some(digest_types.lookup(dep, files)?);
                    if emitted_type == Some("indirect")
                        && !go_indirect_enabled(dep, &applicable, &digest_types)
                    {
                        continue;
                    }
                }
                if let Some(schedule) = policy.schedule
                    && !permits(schedule)?
                {
                    schedule_filtered = true;
                    continue;
                }
                let key = policy.named_key(dep, "digest", dep_name, emitted_type)?;
                if policy.age.0 > 0 {
                    let age = policy
                        .age
                        .0
                        .checked_add(policy.buffer.unwrap_or_default().0)
                        .ok_or("minimumReleaseAge plus buffer exceeds supported duration")?;
                    let ctx = time.ok_or("minimumReleaseAge requires a trusted time context")?;
                    let Some(published) =
                        ctx.published.get(&lookup).and_then(|all| all.get(observed))
                    else {
                        warnings.insert(format!("{lookup}: missing release timestamp"));
                        blocked.insert(key);
                        continue;
                    };
                    if ctx.now.saturating_sub(*published) < age {
                        continue;
                    }
                }
                (policy, "digest", (key, Series::Combined))
            } else {
                let kind = KINDS[index];
                let policy = &policies[index];
                let (base, series) =
                    selected.unwrap_or_else(|| (&keys[index], policy.series(kind, &next)));
                (policy, kind, (base.to_owned(), series))
            };
            let bucket = groups.entry(name).or_default();
            bucket.minimum = bucket.minimum.max(policy.minimum);
            bucket.explicit_slug |= policy.slug.is_some_and(|slug| !slug.short_label);
            if display_names.is_some() {
                bucket.ungrouped |= policy.group.is_none();
                if cfg.projected_groups
                    && let Some(group) = policy.group
                {
                    bucket.consider(
                        (dep, group.render_named(dep, kind, dep_name, emitted_type)?),
                        &sections,
                    );
                }
            }
            bucket.updates.push(Candidate {
                group_single_updates: policy.group_single_updates,
                dep,
                next: if node_mode || node_non_lts.is_some() {
                    // The staged lock preview and observed exact Node pins
                    // both emit the normalized value, without a v prefix.
                    // The former remains separate from a raw range edit.
                    next.to_string()
                } else if let Some(range) = projection {
                    if range.needs_companion(&next) {
                        return Err("Ruby bump requires a compound requirement".into());
                    }
                    if range.widens_peer() {
                        let widened =
                            format!("{} || {prefix}{}", dep.current, range.lower_bound(&next));
                        crate::providers::peer_floor(&widened)
                            .ok_or("unsupported peer widening")?;
                        widened
                    } else {
                        format_pin(prefix, &range.lower_bound(&next), *precision, "")
                    }
                } else if hex_literal {
                    format!("== {next}")
                } else if composer_caret {
                    format!("^{}", literal_scopes::caret_replacement(&next))
                } else if cargo_requirement && *precision == 2 && next.major != current.major {
                    // A new non-zero major starts its caret line at M.0.
                    format!("{}.0", next.major)
                } else if runner {
                    crate::providers::runner_label(&dep.name, &next)
                } else if calendar {
                    format!("{}.{:02}", next.major, next.minor)
                } else if github_action_literal {
                    // Only return a label that really occurs in the
                    // reviewed release list. Never reduce the original
                    // precision if only a less-specific tag is observed.
                    action_tags::observed(*precision, |level| {
                        let label = format_pin(prefix, &next, level, "");
                        versions.iter().any(|item| item == &label).then_some(label)
                    })
                    .ok_or("action tag precision reduction requires explicit review")?
                } else if numeric_coordinate || extended || promoted.is_some() {
                    observed.to_owned()
                } else {
                    format_pin(prefix, &next, *precision, flavor)
                },
            });
        }
    }

    let mut titles = BTreeMap::new();
    for key in groups.keys().map(|(key, _)| key).chain(&blocked) {
        if let Some(slug) = key.slug.as_deref()
            && titles
                .insert(slug, key.title.as_str())
                .is_some_and(|old| old != key.title)
        {
            return Err("conflicting titles for group slug".into());
        }
    }
    let has_slugs = !titles.is_empty();
    if cfg.projected_groups && has_slugs {
        // Join an inferred title only to an explicitly claimed slug in the
        // same update variant. Preserve the explicit display label. Merge
        // blocked identities and minimums before any filtering.
        let mut explicit = BTreeMap::<Variant, BTreeMap<String, String>>::new();
        for key in groups.keys().map(|(key, _)| key).chain(&blocked) {
            if let Some(slug) = &key.slug {
                explicit
                    .entry(key.variant)
                    .or_default()
                    .entry(slug.clone())
                    .or_insert_with(|| key.title.clone());
            }
        }
        let normalize = |mut key: GroupKey| {
            if key.slug.is_none()
                && let Some(claims) = explicit.get(&key.variant)
                && let Some(slug) = group::simple_slug(&key.title)
                && let Some(title) = claims.get(&slug)
            {
                key.title.clone_from(title);
                key.slug = Some(slug);
            }
            key
        };
        blocked = blocked.into_iter().map(&normalize).collect();
        for ((base, series), mut bucket) in std::mem::take(&mut groups) {
            groups
                .entry((normalize(base), series))
                .and_modify(|other| {
                    other.minimum = other.minimum.max(bucket.minimum);
                    other.ungrouped |= bucket.ungrouped;
                    other.explicit_slug |= bucket.explicit_slug;
                    if let Some(candidate) = bucket.first_title.take() {
                        other.consider(candidate, &sections);
                    }
                    other.updates.append(&mut bucket.updates);
                })
                .or_insert(bucket);
        }
    }
    // A same-title rule that dropped the inherited slug is a distinct
    // proposal. Qualify the preset label only where the short form clashes.
    let mut qualify = BTreeSet::new();
    if has_slugs {
        for (key @ (base, series), bucket) in &groups {
            if !bucket.explicit_slug && base.slug.is_some() {
                let plain = GroupKey {
                    title: base.title.clone(),
                    slug: None,
                    variant: base.variant,
                };
                if groups.contains_key(&(plain, *series)) {
                    qualify.insert(key.clone());
                }
            }
        }
    }
    let mut result = Vec::new();
    for (key, bucket) in groups {
        let show_slug = bucket.explicit_slug || qualify.contains(&key);
        let (mut base, series) = key;
        let Bucket {
            minimum,
            mut updates,
            ungrouped,
            first_title,
            ..
        } = bucket;
        // A deduplication can only shrink the group. Projected groups must
        // still be checked for conflicting targets even below the minimum.
        if blocked.contains(&base) || (!cfg.projected_groups && updates.len() < minimum) {
            continue;
        }
        updates.sort_by(|a, b| order_key(a).cmp(&order_key(b)));
        // Display settings are never part of an operational identity.
        updates.dedup_by(|a, b| a.dep == b.dep && a.next == b.next);
        if cfg.projected_groups && updates.windows(2).any(|rows| rows[0].dep == rows[1].dep) {
            return Err("conflicting targets in projected group".into());
        }
        if updates.len() >= minimum {
            // For exact manifest pins, repeated declarations of the same
            // dependency and target are still a single upstream update.
            // Use the first declaration in canonical file order when the
            // same dependency and target occur under different rules.
            let display = (display_names.is_some()
                && !ungrouped
                && updates.first().is_some_and(|first| {
                    first.group_single_updates
                        || updates.iter().skip(1).any(|u| {
                            sections.dep_name(u.dep) != sections.dep_name(first.dep)
                                || u.next != first.next
                        })
                }))
            .then(|| first_title.map_or_else(|| base.title.clone(), |(_, title)| title));
            if !show_slug {
                base.slug = None;
            }
            let name = series.label(base.label());
            if let (Some(map), Some(label)) = (&mut display_names, display) {
                map.insert(name.clone(), label);
            }
            let updates = updates
                .into_iter()
                .map(|candidate| Update {
                    dep: candidate.dep.clone(),
                    next: candidate.next,
                })
                .collect();
            result.push(Group { name, updates });
        }
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    if result.windows(2).any(|pair| pair[0].name == pair[1].name) {
        return Err("ambiguous group labels".into());
    }
    Ok(EvaluatedPlan {
        report: PlanReport {
            groups: result,
            warnings: warnings.into_iter().collect(),
            display_names,
        },
        schedule_filtered,
        unusable_catalog,
    })
}

fn order_key<'a>(u: &'a Candidate<'_>) -> (&'a str, &'a str, &'a str, &'a str, &'a str, &'a str) {
    (
        &u.dep.file,
        &u.dep.manager,
        &u.dep.datasource,
        &u.dep.name,
        &u.dep.current,
        &u.next,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOGHTTP: &str = "github.com/motemen/go-loghttp";
    const GO_CURRENT: &str = "v0.0.0-20231107055348-29ae44b293f4";
    const GO_CANDIDATE: &str = "v0.0.0-20231108055348-62759503f434";
    const GO_OLDER: &str = "v0.0.0-20231107155348-4ab92cf65dd2";
    const GO_LOOKUP: &str = "go:github.com/motemen/go-loghttp";
    const GO_NOW: u64 = 1_704_067_200; // Monday 00:00 UTC

    #[test]
    fn manager_timezone_controls_planning_and_preflight() -> Result<(), String> {
        const CONFIG: &str = "{schedule:'* 9 * * MON',npm:{timezone:'Asia/Tokyo'}}";
        let files = BTreeMap::<String, String>::from([
            (
                "package.json".into(),
                r#"{"dependencies":{"tool":"1.0.0"}}"#.into(),
            ),
            (
                "Cargo.toml".into(),
                "[package]\nname = 'demo'\nversion = '0.1.0'\n[dependencies]\nserde = '=1.0.0'\n"
                    .into(),
            ),
        ]);
        let mut deps = crate::providers::extract("package.json", &files["package.json"])?;
        deps.extend(crate::providers::extract(
            "Cargo.toml",
            &files["Cargo.toml"],
        )?);
        assert_eq!(deps.len(), 2);
        let releases = BTreeMap::from([
            ("npm:tool".into(), vec!["1.0.1".into()]),
            ("crate:serde".into(), vec!["1.0.1".into()]),
        ]);
        let (prepared, _) = prepare(&[CONFIG], &BTreeMap::new())?;
        for (now, manager, eligible) in [
            (GO_NOW - 1, None, [false, false]),
            (GO_NOW, Some("npm"), [true, false]),
            (GO_NOW + 3599, Some("npm"), [true, false]),
            (GO_NOW + 3600, None, [false, false]),
            (GO_NOW + 9 * 3600, Some("cargo"), [false, true]),
        ] {
            let time = TimeContext {
                now,
                published: BTreeMap::new(),
            };
            let result = plan_eligible(
                &prepared,
                &deps,
                Resolution::Catalog(&releases),
                Some(&time),
                None,
                Some(&files),
                &[],
            )?;
            assert_eq!(result.report.groups.len(), usize::from(manager.is_some()));
            assert_eq!(
                result
                    .report
                    .groups
                    .first()
                    .map(|group| group.updates[0].dep.manager.as_str()),
                manager
            );
            let mut rows = [false, false];
            plan_eligible(
                &prepared,
                &deps,
                Resolution::Preflight(&mut rows),
                Some(&time),
                None,
                Some(&files),
                &[],
            )?;
            assert_eq!(rows, eligible);
        }

        let config = r#"{
            timezone:'UTC', schedule:'* 9 * * MON', npm:{timezone:'Asia/Tokyo'},
            packageRules:[{matchManagers:['npm'],matchUpdateTypes:['patch'],schedule:'* 10 * * MON'}]
        }"#;
        let time = TimeContext {
            now: GO_NOW + 3600,
            published: BTreeMap::new(),
        };
        let (groups, warnings) = plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&time),
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates[0].dep.manager, "npm");
        Ok(())
    }

    #[test]
    fn manager_timezone_is_retained_by_inspection() {
        let valid = "{npm:{timezone:'Asia/Tokyo',schedule:'* 9 * * MON'}}";
        assert_eq!(inspect::inspect(valid), inspect::Report::default());
        for invalid in [
            "{npm:{timezone:'unavailable'}}",
            "{npm:{timezone:null}}",
            "{packageRules:[{timezone:'Asia/Tokyo'}]}",
        ] {
            // Unknown rule fields are reported separately from malformed retained values.
            assert_ne!(inspect::inspect(invalid), inspect::Report::default());
        }
    }

    fn go_pseudo_plan(
        config: &str,
        requirement: &str,
        releases: &[&str],
        time: Option<&TimeContext>,
    ) -> Result<EvaluatedPlan, String> {
        let manifest =
            format!("module github.com/mkusaka/trending\n\nrequire {LOGHTTP} {requirement}\n");
        let deps = crate::providers::extract("go.mod", &manifest)?;
        let files = BTreeMap::from([("go.mod".into(), manifest)]);
        let (prepared, _) = prepare(&[config], &BTreeMap::new())?;
        let releases = BTreeMap::from([(
            GO_LOOKUP.into(),
            releases.iter().map(|raw| (*raw).to_owned()).collect(),
        )]);
        plan_eligible(
            &prepared,
            &deps,
            Resolution::Catalog(&releases),
            time,
            None,
            Some(&files),
            &[],
        )
    }

    #[test]
    fn go_pseudo_digest_checks_the_existing_version_winner() -> Result<(), String> {
        let config =
            "{groupSingleUpdates:true,digest:{groupName:'go-commits',minimumReleaseAge:'3 days'}}";
        let mut time = TimeContext {
            now: GO_NOW,
            published: BTreeMap::from([(
                GO_LOOKUP.into(),
                BTreeMap::from([
                    (GO_CANDIDATE.into(), GO_NOW - 259_199),
                    (GO_OLDER.into(), GO_NOW - 259_201),
                ]),
            )]),
        };
        let candidates = [GO_CANDIDATE, GO_OLDER];
        let pending = go_pseudo_plan(config, GO_CURRENT, &candidates, Some(&time))?;
        assert!(pending.report.groups.is_empty() && pending.report.warnings.is_empty());

        time.published
            .get_mut(GO_LOOKUP)
            .unwrap()
            .insert(GO_CANDIDATE.into(), GO_NOW - 259_200);
        let result = go_pseudo_plan(config, GO_CURRENT, &candidates, Some(&time))?;
        let group = &result.report.groups[0];
        assert_eq!(group.name, "go-commits");
        assert_eq!(group.updates[0].next, GO_CANDIDATE);
        assert!(result.report.warnings.is_empty());

        time.published
            .get_mut(GO_LOOKUP)
            .unwrap()
            .remove(GO_CANDIDATE);
        let missing = go_pseudo_plan(config, GO_CURRENT, &candidates, Some(&time))?;
        assert!(missing.report.groups.is_empty());
        assert_eq!(
            missing.report.warnings,
            [format!("{GO_LOOKUP}: missing release timestamp")]
        );
        assert!(go_pseudo_plan(config, GO_CURRENT, &candidates, None).is_err());
        Ok(())
    }

    #[test]
    fn go_pseudo_digest_schedule_and_version_phase_both_apply() -> Result<(), String> {
        let time = TimeContext {
            now: GO_NOW,
            published: BTreeMap::new(),
        };
        let candidates = [GO_CANDIDATE];
        let scheduled = "{packageRules:[{matchUpdateTypes:['digest'],schedule:['* 1 * * MON']}]}";
        let held = go_pseudo_plan(scheduled, GO_CURRENT, &candidates, Some(&time))?;
        assert!(held.schedule_filtered && held.report.groups.is_empty());
        let time = TimeContext {
            now: GO_NOW + 3600,
            ..time
        };
        let allowed = go_pseudo_plan(scheduled, GO_CURRENT, &candidates, Some(&time))?;
        assert!(!allowed.schedule_filtered);
        assert_eq!(allowed.report.groups[0].updates[0].next, GO_CANDIDATE);

        for config in [
            "{digest:{enabled:false}}",
            "{allowedVersions:'/^v?0[.]0[.]0-OLD/'}",
            "{packageRules:[{matchUpdateTypes:['digest'],allowedVersions:'/^v?0[.]0[.]0-OLD/'}]}",
            "{patch:{minimumReleaseAge:'3 days'}}",
        ] {
            assert!(
                go_pseudo_plan(config, GO_CURRENT, &candidates, Some(&time))?
                    .report
                    .groups
                    .is_empty()
            );
        }
        Ok(())
    }

    #[test]
    fn go_pseudo_digest_schedule_uses_manager_timezone_after_promotion() -> Result<(), String> {
        let config = r#"{
            timezone:'UTC',
            gomod:{timezone:'Asia/Tokyo'},
            groupSingleUpdates:true,
            digest:{groupName:'go-commits'},
            packageRules:[{matchUpdateTypes:['digest'],schedule:'* 9 * * MON'}]
        }"#;
        for (now, open) in [
            (GO_NOW - 1, false),
            (GO_NOW, true),
            (GO_NOW + 3599, true),
            (GO_NOW + 3600, false),
            (GO_NOW + 9 * 3600, false),
        ] {
            let time = TimeContext {
                now,
                published: BTreeMap::new(),
            };
            let plan = go_pseudo_plan(config, GO_CURRENT, &[GO_CANDIDATE], Some(&time))?;
            assert_eq!(plan.schedule_filtered, !open, "{now}");
            assert_eq!(plan.report.groups.len(), usize::from(open), "{now}");
            assert!(plan.report.warnings.is_empty(), "{now}");
            if open {
                assert_eq!(plan.report.groups[0].name, "go-commits");
                assert_eq!(plan.report.groups[0].updates[0].next, GO_CANDIDATE);
            }
        }

        let time = TimeContext {
            now: GO_NOW + 3600,
            published: BTreeMap::new(),
        };
        let stable = go_pseudo_plan(config, GO_CURRENT, &["v0.0.1"], Some(&time))?;
        assert!(!stable.schedule_filtered);
        assert_eq!(stable.report.groups[0].name, GO_LOOKUP);
        assert_eq!(stable.report.groups[0].updates[0].next, "v0.0.1");
        Ok(())
    }

    #[test]
    fn go_pseudo_digest_does_not_reclassify_other_winners() -> Result<(), String> {
        let config =
            "{ignoreUnstable:false,groupSingleUpdates:true,digest:{groupName:'go-commits'}}";
        for (old, candidate) in [
            (GO_CURRENT, "v0.0.0"),
            (GO_CURRENT, "v0.0.0-rc.1"),
            (GO_CURRENT, "v0.0.0-20231108055348-29ae44b293f4"),
            (GO_CURRENT, "v1.0.0-20231108055348-62759503f434"),
            ("v0.0.0-00010101000000-000000000000", GO_CANDIDATE),
        ] {
            let plan = go_pseudo_plan(config, old, &[candidate], None)?;
            assert_eq!(plan.report.groups.len(), 1);
            assert_ne!(plan.report.groups[0].name, "go-commits");
            assert_eq!(plan.report.groups[0].updates[0].next, candidate);
        }
        Ok(())
    }

    #[test]
    fn go_digest_template_resolves_dep_type_only_for_digest_winners() -> Result<(), String> {
        let config = "{groupSingleUpdates:true,digest:{groupName:'Go {{depType}}'}}";
        let indirect = format!("{GO_CURRENT} // indirect");
        let ordinary = go_pseudo_plan(config, &indirect, &["v0.0.1"], None)?;
        assert_eq!(ordinary.report.groups.len(), 1);
        assert_eq!(ordinary.report.groups[0].name, GO_LOOKUP);
        assert_eq!(ordinary.report.groups[0].updates[0].next, "v0.0.1");

        let direct = go_pseudo_plan(config, GO_CURRENT, &[GO_CANDIDATE], None)?;
        assert_eq!(direct.report.groups.len(), 1);
        assert_eq!(direct.report.groups[0].name, "Go require");
        let held = go_pseudo_plan(config, &indirect, &[GO_CANDIDATE], None)?;
        assert!(held.report.groups.is_empty());
        Ok(())
    }

    #[test]
    fn go_after_release_digests_require_indirect_opt_in() -> Result<(), String> {
        let rows = [
            (
                "github.com/go-git/gcfg",
                "v1.5.1-0.20230307220236-3a3c6141e376",
                "v1.5.1-0.20230308220236-62759503f434",
            ),
            (
                "github.com/sergi/go-diff",
                "v1.3.2-0.20230802210424-5b0b94c5c0d3",
                "v1.3.2-0.20230803210424-4ab92cf65dd2",
            ),
        ];
        let manifest = concat!(
            "module github.com/mkusaka/modi\n\nrequire (\n",
            "\tgithub.com/go-git/gcfg v1.5.1-0.20230307220236-3a3c6141e376 // indirect\n",
            "\tgithub.com/sergi/go-diff v1.3.2-0.20230802210424-5b0b94c5c0d3 // indirect\n",
            ")\n",
        );
        let deps = crate::providers::extract("go.mod", manifest)?;
        assert_eq!(deps.len(), rows.len());
        let files = BTreeMap::from([("go.mod".into(), manifest.into())]);
        let releases = rows
            .into_iter()
            .map(|(name, current, target)| {
                (format!("go:{name}"), vec![current.into(), target.into()])
            })
            .collect();
        for count in 0..=rows.len() {
            let keys: Vec<_> = rows.iter().take(count).map(|(name, _, _)| *name).collect();
            let mut rules = vec![serde_json::json!({
                "matchManagers":["gomod"], "matchDepTypes":["indirect"],
                "groupName":"ordinary",
            })];
            if !keys.is_empty() {
                rules.push(serde_json::json!({
                    "matchManagers":["gomod"], "matchDepTypes":["indirect"],
                    "matchPackageNames":keys, "enabled":true,
                }));
            }
            rules.push(serde_json::json!({
                "matchManagers":["gomod"], "matchUpdateTypes":["digest"],
                "groupName":"go-commits",
            }));
            let config = serde_json::json!({"groupSingleUpdates":true,"packageRules":rules});
            let (groups, warnings) = plan_with_files(
                &[&config.to_string()],
                &BTreeMap::new(),
                &deps,
                &releases,
                None,
                None,
                Some(&files),
            )?;
            assert!(warnings.is_empty());
            if count == 0 {
                assert!(groups.is_empty());
            } else {
                assert_eq!(groups.len(), 1);
                assert_eq!(groups[0].name, "go-commits");
                assert_eq!(groups[0].updates.len(), count);
                for (update, (name, current, target)) in groups[0].updates.iter().zip(rows) {
                    assert_eq!(update.dep.name, name);
                    assert_eq!(update.dep.current, current);
                    assert_eq!(update.next, target);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn go_after_release_digest_observes_prerelease_and_allowed_versions() -> Result<(), String> {
        let current = "v1.5.1-0.20230307220236-3a3c6141e376";
        let candidate = "v1.5.1-0.20230308220236-62759503f434";
        let unstable_next_core = "v1.5.2-0.20230309220236-4ab92cf65dd2";
        let config = "{groupSingleUpdates:true,digest:{groupName:'go-commits'}}";
        let plan = go_pseudo_plan(config, current, &[candidate, unstable_next_core], None)?;
        assert_eq!(plan.report.groups.len(), 1);
        assert_eq!(plan.report.groups[0].name, "go-commits");
        assert_eq!(plan.report.groups[0].updates[0].next, candidate);

        for (range, accepted) in [
            (">=1.5.0, <2", false),
            (">=1.5.1-0.20230307220236-3a3c6141e376, <1.5.1", true),
            ("/^v?1[.]5[.]1-0[.]20230308/", true),
            ("!/^v?1[.]5[.]1-0[.]20230308/", false),
        ] {
            let config = serde_json::json!({
                "groupSingleUpdates":true,
                "packageRules":[{
                    "matchUpdateTypes":["digest"], "groupName":"go-commits",
                    "allowedVersions":range,
                }],
            });
            let plan = go_pseudo_plan(&config.to_string(), current, &[candidate], None)?;
            assert_eq!(plan.report.groups.len(), usize::from(accepted), "{range}");
            if accepted {
                assert_eq!(plan.report.groups[0].name, "go-commits");
            }
        }
        Ok(())
    }

    #[test]
    fn go_pseudo_digest_requires_the_same_form() -> Result<(), String> {
        let no_base = "v0.0.0-20231108055348-62759503f434";
        let after_release = "v0.0.0-0.20231107055348-29ae44b293f4";
        let config = "{groupSingleUpdates:true,digest:{groupName:'go-commits'}}";
        let plan = go_pseudo_plan(config, after_release, &[no_base], None)?;
        assert_eq!(plan.report.groups.len(), 1);
        assert_eq!(plan.report.groups[0].name, GO_LOOKUP);
        assert_eq!(plan.report.groups[0].updates[0].next, no_base);
        assert!(
            !versioning::go_pseudo_commit(no_base)
                .unwrap()
                .changed_to(after_release)
        );
        let prerelease = "v0.0.0-rc.0.20231108055348-62759503f434";
        let plan = go_pseudo_plan(config, after_release, &[prerelease], None)?;
        assert_eq!(plan.report.groups.len(), 1);
        assert_eq!(plan.report.groups[0].name, GO_LOOKUP);
        assert_eq!(plan.report.groups[0].updates[0].next, prerelease);
        Ok(())
    }

    fn dep(name: &str, manager: &str) -> Dependency {
        Dependency {
            manager: manager.into(),
            datasource: manager.into(),
            name: name.into(),
            current: "^1.0.0".into(),
            file: format!("{name}.json"),
        }
    }

    #[test]
    fn ordered_rules_and_stable_cross_manager_grouping() -> Result<(), String> {
        let config = r#"{
            packageRules: [
                {matchPackageNames: ["*"], groupName: "tools", enabled: false},
                {matchPackageNames: ["*", "!ignored"], enabled: true},
                {matchUpdateTypes: ["major"], enabled: false},
            ],
        }"#;
        let mut deps = [dep("b", "npm"), dep("a", "docker"), dep("ignored", "npm")];
        let mut releases = BTreeMap::from([
            (
                "npm:b".into(),
                vec!["2.0.0".into(), "1.3.0".into(), "1.9.0-beta".into()],
            ),
            ("docker:a".into(), vec!["1.1.0".into(), "1.2.0".into()]),
        ]);
        let (groups, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "tools");
        assert_eq!(groups[0].updates.len(), 2);
        assert_eq!(groups[0].updates[0].next, "^1.2.0");
        assert_eq!(groups[0].updates[1].next, "^1.3.0");
        deps.reverse();
        for versions in releases.values_mut() {
            versions.reverse();
        }
        assert_eq!(groups, plan(config, &deps, &releases)?);
        Ok(())
    }

    #[test]
    fn missing_lookup_blocks_only_affected_groups() -> Result<(), String> {
        let config = r#"{packageRules:[{matchManagers:["npm"],groupName:"libs"}]}"#;
        let deps = [dep("a", "npm"), dep("b", "npm"), dep("c", "docker")];
        let releases = BTreeMap::from([
            ("npm:a".into(), vec!["1.1.0".into()]),
            ("docker:c".into(), vec!["1.1.0".into()]),
        ]);
        let (groups, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
        assert_eq!(warnings.len(), 1);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates[0].dep.name, "c");
        Ok(())
    }

    #[test]
    fn fail_closed_on_unknown_rules_or_invalid_globs() {
        for config in ["{unknown:true}", "{packageRules:[{matchManagers:['[']}]}"] {
            assert!(plan(config, &[], &BTreeMap::new()).is_err());
        }
    }

    #[test]
    fn limits_major_split_and_repeated_inputs() -> Result<(), String> {
        let deps = [dep("a", "npm"), dep("a", "npm")];
        let releases = BTreeMap::from([("npm:a".into(), vec!["1.1.0".into(), "2.0.0".into()])]);
        assert_eq!(plan("{}", &deps, &releases)?.len(), 2);
        assert_eq!(
            plan("{allowedVersions:'<2.0.0'}", &deps, &releases)?.len(),
            1
        );
        assert!(plan("{minimumGroupSize:2}", &deps, &releases)?.is_empty());
        Ok(())
    }
}
