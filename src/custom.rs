//! Restricted regex and structural JSON extraction. Edits replace validated spans.
mod biome;
mod json;

use crate::{
    Dependency, Update,
    planner::{self, Patterns},
};
pub(crate) use biome::EXPRESSION as BIOME_EXPRESSION;
use regex::{Captures, Regex, RegexBuilder};
use semver::Version;
use serde::{Deserialize, Deserializer, de::Error};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub const MANAGER: &str = "custom.regex";
pub const JSON_MANAGER: &str = "custom.jsonata";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Spec {
    custom_type: String,
    file_format: Option<String>,
    manager_file_patterns: Patterns,
    match_strings: Vec<String>,
    datasource_template: Option<String>,
    dep_name_template: Option<String>,
    package_name_template: Option<String>,
    versioning_template: Option<String>,
    match_strings_strategy: Option<String>,
    #[serde(rename = "description")]
    _description: Option<String>,
}

impl Spec {
    fn docker(&self) -> bool {
        self.datasource_template.as_deref() == Some("docker")
            && self.versioning_template.as_deref() == Some("docker")
    }

    fn valid_versioning(&self) -> bool {
        self.docker() || matches!(self.versioning_template.as_deref(), None | Some("semver"))
    }

    fn conflicts_with_docker(&self) -> bool {
        let source = self.datasource_template.as_deref();
        !self.docker() && source.is_none_or(|name| name == "docker" || name.contains('{'))
    }
}

struct Manager {
    spec: Spec,
    matcher: Matcher,
}

enum Matcher {
    Patterns(Vec<Regex>),
    Projections(Vec<json::Projection>),
    Biome,
}

#[derive(Default)]
pub struct CustomManagers(Vec<Manager>);

impl<'de> Deserialize<'de> for CustomManagers {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let specs = Vec::<Spec>::deserialize(d)?;
        if specs.len() > 32 {
            return Err(D::Error::custom("too many custom managers"));
        }
        let mut managers = Vec::new();
        let mut remaining = 64usize;
        for spec in specs {
            if !matches!(
                (
                    spec.custom_type.as_str(),
                    spec.file_format.as_deref(),
                    spec.match_strings_strategy.as_deref()
                ),
                (
                    "regex",
                    None,
                    None | Some("any" | "recursive" | "combination")
                ) | ("jsonata", Some("json"), None)
            ) || !spec.valid_versioning()
                || spec.match_strings.is_empty()
                || spec.match_strings.len() > remaining
            {
                return Err(D::Error::custom("unsupported custom manager configuration"));
            }
            remaining -= spec.match_strings.len();
            let recursive = spec.match_strings_strategy.as_deref() == Some("recursive");
            let combination = spec.match_strings_strategy.as_deref() == Some("combination");
            if combination && !(2..=8).contains(&spec.match_strings.len()) {
                return Err(D::Error::custom(
                    "expected two to eight combination patterns",
                ));
            }
            if recursive && !(2..=8).contains(&spec.match_strings.len()) {
                return Err(D::Error::custom("expected two to eight recursive patterns"));
            }
            if biome::recognizes(&spec) {
                managers.push(Manager {
                    spec,
                    matcher: Matcher::Biome,
                });
                continue;
            }
            let mut patterns: Vec<Regex> = Vec::new();
            let mut projections = Vec::new();
            for (index, raw) in spec.match_strings.iter().enumerate() {
                if spec.custom_type == "jsonata" {
                    projections
                        .push(json::Projection::compile(raw, &spec).map_err(D::Error::custom)?);
                    continue;
                }
                let re = RegexBuilder::new(raw)
                    .size_limit(512 * 1024)
                    .build()
                    .map_err(|_| D::Error::custom("invalid custom regular expression"))?;
                if combination {
                    patterns.push(re);
                    continue;
                }
                let earlier = |key: &str| {
                    recursive
                        && patterns
                            .iter()
                            .any(|r| r.capture_names().flatten().any(|name| name == key))
                };
                if recursive && re.capture_names().flatten().any(earlier) {
                    return Err(D::Error::custom("shadowed recursive capture"));
                }
                let has = |key: &str| {
                    earlier(key) || re.capture_names().flatten().any(|name| name == key)
                };
                if recursive && index + 1 < spec.match_strings.len() {
                    if has("currentValue") || has("currentDigest") {
                        return Err(D::Error::custom(
                            "only the final pattern may capture a version",
                        ));
                    }
                    patterns.push(re);
                    continue;
                }
                if !has("currentValue")
                    || (spec.datasource_template.is_none() && !has("datasource"))
                    || (spec.dep_name_template.is_none()
                        && spec.package_name_template.is_none()
                        && !has("depName")
                        && !has("packageName"))
                    || has("currentDigest")
                    || spec.docker() && (has("datasource") || has("versioning"))
                {
                    return Err(D::Error::custom("missing or unsupported custom capture"));
                }
                for template in [
                    &spec.datasource_template,
                    &spec.dep_name_template,
                    &spec.package_name_template,
                ]
                .into_iter()
                .flatten()
                {
                    template_value(template, |key| has(key).then_some("x"))
                        .map_err(D::Error::custom)?;
                }
                patterns.push(re);
            }
            if combination {
                validate_combination(&spec, &patterns).map_err(D::Error::custom)?;
            }
            managers.push(Manager {
                spec,
                matcher: if projections.is_empty() {
                    Matcher::Patterns(patterns)
                } else {
                    Matcher::Projections(projections)
                },
            });
        }
        // Dependencies carry a manager and datasource, but no per-match
        // versioning field. Never assign a Docker template to another route.
        for kind in ["regex", "jsonata"] {
            let same = || managers.iter().filter(|m| m.spec.custom_type == kind);
            if same().any(|m| m.spec.docker()) && same().any(|m| m.spec.conflicts_with_docker()) {
                return Err(D::Error::custom("ambiguous custom Docker versioning"));
            }
        }
        Ok(Self(managers))
    }
}

// Combination is supported only for a single finite declaration with
// independent named metadata fields and one separate version expression.
// Unlike upstream last-wins merge, duplicate definitions stay ambiguous.
fn validate_combination(spec: &Spec, patterns: &[Regex]) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for pattern in patterns {
        let captures: Vec<_> = pattern.capture_names().flatten().collect();
        if captures.is_empty() || captures.contains(&"currentValue") && captures.len() != 1 {
            return Err("expected independent combination captures".into());
        }
        for name in captures {
            if matches!(
                name,
                "currentDigest" | "registryUrl" | "extractVersion" | "versioning"
            ) || !names.insert(name)
            {
                return Err("ambiguous or unsupported combination capture".into());
            }
        }
    }
    let has = |name: &str| names.contains(name);
    if !has("currentValue")
        || spec.datasource_template.is_none() && !has("datasource")
        || spec.dep_name_template.is_none()
            && spec.package_name_template.is_none()
            && !has("depName")
            && !has("packageName")
        || spec.docker() && has("datasource")
    {
        return Err("missing or unsupported combination capture".into());
    }
    for template in [
        &spec.datasource_template,
        &spec.dep_name_template,
        &spec.package_name_template,
    ]
    .into_iter()
    .flatten()
    {
        template_value(template, |key| has(key).then_some("x"))?;
    }
    Ok(())
}

fn template_value<'a>(
    mut text: &str,
    lookup: impl Fn(&str) -> Option<&'a str>,
) -> Result<String, String> {
    let mut out = String::new();
    while let Some((prefix, rest)) = text.split_once("{{") {
        let (body, end) = if let Some(rest) = rest.strip_prefix('{') {
            (rest, "}}}")
        } else {
            (rest, "}}")
        };
        let (key, suffix) = body.split_once(end).ok_or("invalid template")?;
        let value = lookup(key.trim()).ok_or("unknown capture")?;
        if prefix.contains(['{', '}']) || out.len() + prefix.len() + value.len() > 512 {
            return Err("invalid custom template".into());
        }
        out.push_str(prefix);
        out.push_str(value);
        text = suffix;
    }
    if text.contains(['{', '}']) || out.len() + text.len() > 512 {
        return Err("invalid custom template".into());
    }
    out.push_str(text);
    Ok(out)
}

fn field(
    captures: &[Captures<'_>],
    template: &Option<String>,
    name: &str,
) -> Result<Option<String>, String> {
    let lookup = |key: &str| {
        captures
            .iter()
            .rev()
            .find_map(|c| c.name(key).map(|m| m.as_str()))
    };
    match template {
        Some(text) => template_value(text, lookup).map(Some),
        None => Ok(lookup(name).map(str::to_owned)),
    }
}

fn regex_hit(
    spec: &Spec,
    file: &str,
    stack: &[Captures<'_>],
    offset: usize,
    hits: &mut Vec<Hit>,
) -> Result<(), String> {
    // Generic annotations may declare these groups without
    // populating them. Never ignore a matched routing or
    // transformation instruction, even an empty capture.
    for captures in stack {
        if let (Some(open), Some(close)) = (
            captures.name("renovoProperty"),
            captures.name("renovoClosingProperty"),
        ) && open.as_str() != close.as_str()
        {
            return Err("mismatched custom property tags".into());
        }
        if captures.name("registryUrl").is_some()
            || captures.name("extractVersion").is_some()
            || captures
                .name("versioning")
                .is_some_and(|value| value.as_str() != "semver")
        {
            return Err("unsupported custom match metadata".into());
        }
    }
    let version = stack
        .last()
        .ok_or("missing custom capture")?
        .name("currentValue")
        .ok_or("missing version capture")?;
    let name = field(stack, &spec.dep_name_template, "depName")?;
    let package = field(stack, &spec.package_name_template, "packageName")?;
    if matches!((&name,&package),(Some(a),Some(b)) if a!=b) {
        return Err("distinct package and dependency names unsupported".into());
    }
    let name = name.or(package).ok_or("missing package name")?;
    let datasource =
        field(stack, &spec.datasource_template, "datasource")?.ok_or("missing datasource")?;
    if hits.len() >= 4096 {
        return Err("too many custom matches".into());
    }
    hits.push(Hit::new(
        MANAGER,
        file,
        name,
        datasource,
        version.as_str(),
        offset + version.start()..offset + version.end(),
        spec.docker(),
    )?);

    Ok(())
}

fn combination_hits(
    spec: &Spec,
    file: &str,
    patterns: &[Regex],
    content: &str,
    hits: &mut Vec<Hit>,
) -> Result<(), String> {
    let mut stack = Vec::with_capacity(patterns.len());
    let mut spans = Vec::with_capacity(patterns.len());
    for pattern in patterns {
        let mut matches = pattern.captures_iter(content);
        let Some(captures) = matches.next() else {
            continue;
        };
        let whole = captures.get(0).ok_or("missing combination match")?;
        if whole.is_empty() || matches.next().is_some() {
            return Err("ambiguous combination match".into());
        }
        spans.push(whole.start()..whole.end());
        stack.push(captures);
    }
    if stack.is_empty() {
        return Ok(());
    }
    if stack.len() != patterns.len() {
        return Err("incomplete combination match".into());
    }
    spans.sort_by_key(|span| span.start);
    if spans.windows(2).any(|pair| pair[0].end > pair[1].start) {
        return Err("overlapping combination matches".into());
    }
    // Unique definitions make this order-independent. The existing shared
    // literal hit function uses the last capture for its exact version span.
    let index = stack
        .iter()
        .position(|c| c.name("currentValue").is_some())
        .ok_or("missing combination version")?;
    let version_capture = stack.remove(index);
    let version = version_capture
        .name("currentValue")
        .ok_or("missing combination version")?;
    let whole = version_capture.get(0).ok_or("missing combination match")?;
    let literal = version.as_str();
    let first_char = literal.chars().next().ok_or("empty combination version")?;
    let relative = version.start() - whole.start();
    // Even overlapping occurrences of a literal are ambiguous; the source
    // replacement string must identify the captured version exactly once.
    if whole.as_str().find(literal) != Some(relative)
        || whole.as_str()[relative + first_char.len_utf8()..].contains(literal)
    {
        return Err("ambiguous combination version literal".into());
    }
    stack.push(version_capture);
    regex_hit(spec, file, &stack, 0, hits)
}

struct Recursive<'s, 'a> {
    spec: &'s Spec,
    file: &'s str,
    stack: Vec<Captures<'a>>,
    hits: &'s mut Vec<Hit>,
    remaining: usize,
}
impl<'a> Recursive<'_, 'a> {
    fn collect(
        &mut self,
        patterns: &[Regex],
        content: &'a str,
        offset: usize,
    ) -> Result<(), String> {
        let Some((re, rest)) = patterns.split_first() else {
            return Err("missing pattern".into());
        };
        for captures in re.captures_iter(content) {
            self.remaining = self
                .remaining
                .checked_sub(1)
                .ok_or("too many recursive matches")?;
            let matched = captures.get(0).ok_or("missing custom match")?;
            if matched.is_empty() {
                return Err("empty recursive match".into());
            }
            self.stack.push(captures);
            if rest.is_empty() {
                regex_hit(self.spec, self.file, &self.stack, offset, self.hits)?;
            } else {
                self.collect(rest, matched.as_str(), offset + matched.start())?;
            }
            self.stack.pop();
        }
        Ok(())
    }
}

fn parsed(value: &str) -> Result<(&str, Version), String> {
    let raw = value.strip_prefix(['^', '~', 'v', '=']).unwrap_or(value);
    Ok((
        &value[..value.len() - raw.len()],
        Version::parse(raw).map_err(|_| "expected literal semantic version")?,
    ))
}

// Preserve the complete repository spelling as the catalog key. A port
// is legal only on the leading registry host, never a path component.
pub(crate) fn docker_repository(name: &str) -> bool {
    if name.len() > 255 {
        return false;
    }
    let path = if name.contains(':') {
        let Some((authority, path)) = name.split_once('/') else {
            return false;
        };
        let Some((host, port)) = authority.split_once(':') else {
            return false;
        };
        if port.starts_with('0')
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u16>().is_err()
            || host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
        {
            return false;
        }
        path
    } else {
        name
    };
    path.split('/').all(|part| {
        !part.is_empty()
            && !matches!(part, "." | "..")
            && part
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
    })
}

#[derive(PartialEq, Eq)]
struct Hit {
    dep: Dependency,
    span: Range<usize>,
    docker: bool,
}

impl Hit {
    fn new(
        manager: &str,
        file: &str,
        name: String,
        datasource: String,
        current: &str,
        span: Range<usize>,
        docker: bool,
    ) -> Result<Self, String> {
        if docker {
            if !docker_repository(&name) || planner::observed_image_tag(current).is_none() {
                return Err("invalid custom Docker pin".into());
            }
        } else {
            parsed(current)?;
        }
        if name.is_empty()
            || name.len() > 512
            || name.chars().any(char::is_control)
            || datasource.is_empty()
            || datasource.len() > 128
            || !datasource
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("invalid custom match".into());
        }
        Ok(Self {
            dep: Dependency {
                manager: manager.into(),
                file: file.into(),
                name,
                datasource,
                current: current.into(),
            },
            span,
            docker,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DockerTemplates {
    regex: bool,
    jsonata: bool,
}

impl DockerTemplates {
    pub(crate) fn matches(self, dep: &Dependency) -> bool {
        dep.datasource == "docker"
            && match dep.manager.as_str() {
                MANAGER => self.regex,
                JSON_MANAGER => self.jsonata,
                _ => false,
            }
    }
}

impl CustomManagers {
    pub(crate) fn docker(&self) -> DockerTemplates {
        let has = |kind: &str| {
            self.0
                .iter()
                .any(|m| m.spec.custom_type == kind && m.spec.docker())
        };
        DockerTemplates {
            regex: has("regex"),
            jsonata: has("jsonata"),
        }
    }

    pub(crate) fn retain_enabled(&mut self, names: &[String]) {
        self.0.retain(|manager| {
            names.iter().any(|name| {
                name == if matches!(manager.matcher, Matcher::Patterns(_)) {
                    MANAGER
                } else {
                    JSON_MANAGER
                }
            })
        });
    }

    pub fn parse(config: &str) -> Result<Self, String> {
        Self::parse_layers(&[config], &BTreeMap::new())
    }

    pub fn parse_layers(
        layers: &[&str],
        presets: &BTreeMap<String, String>,
    ) -> Result<Self, String> {
        planner::custom_managers(layers, presets)
    }

    fn hits(&self, file: &str, content: &str) -> Result<Vec<Hit>, String> {
        let mut hits = Vec::new();
        // Generic JSONC projections share the same offset-preserving mask as
        // the pinned Biome path. Do not inspect unrelated regex-only JSONC.
        let parsed = if file.ends_with(".jsonc")
            && self.0.iter().any(|manager| {
                matches!(manager.matcher, Matcher::Projections(_))
                    && manager.spec.manager_file_patterns.matches(file)
            }) {
            if content.len() > 1024 * 1024 {
                return Err("custom JSON exceeds limit".into());
            }
            json::mask(content)?
        } else {
            Cow::Borrowed(content)
        };
        let mut document = None;
        for Manager { spec, matcher } in &self.0 {
            if !spec.manager_file_patterns.matches(file) {
                continue;
            }
            match matcher {
                Matcher::Biome => biome::collect(file, content, &mut hits)?,
                Matcher::Projections(projections) => {
                    let root = match &document {
                        Some(doc) => doc,
                        None => document.insert(json::parse(&parsed)?),
                    };
                    for projection in projections {
                        projection.collect(root, &parsed, content, file, &mut hits)?;
                    }
                }
                Matcher::Patterns(patterns)
                    if spec.match_strings_strategy.as_deref() == Some("combination") =>
                {
                    combination_hits(spec, file, patterns, content, &mut hits)?;
                }
                Matcher::Patterns(patterns)
                    if spec.match_strings_strategy.as_deref() == Some("recursive") =>
                {
                    Recursive {
                        spec,
                        file,
                        stack: Vec::with_capacity(patterns.len()),
                        hits: &mut hits,
                        remaining: 8192,
                    }
                    .collect(patterns, content, 0)?;
                }
                Matcher::Patterns(patterns) => {
                    for re in patterns {
                        for captures in re.captures_iter(content) {
                            regex_hit(spec, file, std::slice::from_ref(&captures), 0, &mut hits)?;
                        }
                    }
                }
            }
        }
        hits.sort_by_key(|h| h.span.start);
        for hit in hits.iter().filter(|hit| hit.docker) {
            let adjacent = |c: char| c.is_alphanumeric() || "._-@+".contains(c);
            if content[..hit.span.start].ends_with(adjacent)
                || content[hit.span.end..].starts_with(adjacent)
            {
                return Err("partial custom Docker tag".into());
            }
        }
        if hits
            .windows(2)
            .any(|pair| pair[0].span.end > pair[1].span.start)
        {
            return Err("overlapping custom captures".into());
        }
        Ok(hits)
    }

    pub fn extract(&self, file: &str, content: &str) -> Result<Vec<Dependency>, String> {
        Ok(self
            .hits(file, content)?
            .into_iter()
            .map(|hit| hit.dep)
            .collect())
    }

    fn repeated_pin(&self, file: &str) -> bool {
        let mut active = self
            .0
            .iter()
            .filter(|m| m.spec.manager_file_patterns.matches(file));
        let Some(manager) = active.next() else {
            return false;
        };
        let Matcher::Patterns(patterns) = &manager.matcher else {
            return false;
        };
        let [pattern] = patterns.as_slice() else {
            return false;
        };
        let spec = &manager.spec;
        active.next().is_none()
            && spec.datasource_template.is_none()
            && spec.dep_name_template.is_none()
            && spec.package_name_template.is_none()
            && pattern.capture_names().flatten().any(|k| k == "depName")
    }

    pub fn edit(&self, content: &str, update: &Update) -> Result<String, String> {
        if crate::lockfile::pip::protected(&update.dep.file, content) {
            return Err("hashed requirements need complete archive evidence".into());
        }
        let mut hits = self.hits(&update.dep.file, content)?;
        let mut matching = hits.iter().filter(|h| h.dep == update.dep);
        let first = matching
            .next()
            .ok_or("stale or unsupported custom update")?;
        if first.docker {
            crate::providers::image_replacement(&first.dep.current, &update.next)?;
        } else {
            let (old_prefix, old) = parsed(&first.dep.current)?;
            let (new_prefix, new) = parsed(&update.next)?;
            if old_prefix != new_prefix || !new.cmp_precedence(&old).is_gt() {
                return Err("invalid custom version update".into());
            }
        }
        let mut previous = first.span.end;
        let can_repeat = std::cell::LazyCell::new(|| self.repeated_pin(&update.dep.file));
        for hit in matching {
            if update.next.len() > 512
                || !content[previous..hit.span.start].contains('\n')
                || !*can_repeat
            {
                return Err("ambiguous custom update".into());
            }
            previous = hit.span.end;
        }
        let mut target = update.dep.clone();
        target.current.clone_from(&update.next);
        if hits.iter().any(|hit| hit.dep == target) {
            return Err("ambiguous custom target".into());
        }

        // Reconstruct once, including the expected byte offsets of every
        // unchanged dependency. A replacement must not reshape other matches.
        let mut output = String::with_capacity(content.len());
        let mut cursor = 0;
        for hit in &mut hits {
            output.push_str(&content[cursor..hit.span.start]);
            let start = output.len();
            if hit.dep == update.dep {
                output.push_str(&update.next);
                hit.dep.current.clone_from(&update.next);
            } else {
                output.push_str(&content[hit.span.clone()]);
            }
            cursor = hit.span.end;
            hit.span = start..output.len();
        }
        output.push_str(&content[cursor..]);
        if self.hits(&update.dep.file, &output)? != hits {
            return Err("custom edit did not round-trip".into());
        }
        Ok(output)
    }
}

pub fn extract(file: &str, content: &str, config: &str) -> Result<Vec<Dependency>, String> {
    CustomManagers::parse(config)?.extract(file, content)
}
pub fn edit(content: &str, update: &Update, config: &str) -> Result<String, String> {
    CustomManagers::parse(config)?.edit(content, update)
}
