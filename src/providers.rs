//! Offline providers. Only literal versions can produce edits.
use crate::{
    Dependency, Update,
    planner::{image_rank, numeric_pin, observed_image_tag},
};
use regex::Regex;
use semver::Version;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;

mod actions_docker;
pub(crate) mod actions_inputs;
mod actions_manifest;
mod actions_pnpm;
mod actions_types;
pub mod batect;
pub(crate) mod bazel_registry_guard;
mod catalog;
pub(crate) use catalog::assistant_plain_requirements;
pub(crate) fn julia_requires_review(content: &str) -> bool {
    catalog::julia_requires_review(content)
}
pub mod copier;
pub(crate) mod declaration_index;
mod deployment;
pub mod digest;
pub mod docker_digest;
mod dockerfile;
mod dotnet;
pub mod elm;
pub(crate) mod go_companion;
mod go_tools;
pub mod hermit;
pub(crate) mod hex;
mod json_check;
mod literal;
pub(crate) mod mise;
pub(crate) mod npm_batch;
pub(crate) mod npm_literal_preview;
pub(crate) mod npm_replacement_preview;
pub(crate) mod nuget;
pub(crate) mod package_manager;
pub(crate) mod reviewed_companions;
mod runtime;
pub(crate) mod solver_companions;
mod sources;
pub(crate) mod terraform;
mod text;
pub mod unity_editor;
mod wrapper;
mod xml;

struct Hit {
    dep: Dependency,
    span: Range<usize>,
}

fn hit(file: &str, source: &str, provider: (&str, &str), name: &str, span: Range<usize>) -> Hit {
    Hit {
        dep: Dependency {
            file: file.into(),
            manager: provider.0.into(),
            datasource: provider.1.into(),
            name: name.into(),
            current: source[span.clone()].into(),
        },
        span,
    }
}

static JSON_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""(?:[^"\\]|\\.)*"|[{}\[\]:,]|[^\s"{}\[\]:,]+"#).expect("JSON token pattern")
});

const NPM_SECTIONS: &[&str] = &[
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

/// Preserve every existing arm. A new arm uses the final operator and
/// must start at the boundary of a strictly later compatibility line.
/// Exact versions can appear in the history but not as the final arm.
fn peer_tail(requirement: &str) -> Option<(&str, &str, bool)> {
    let mut previous_end = None;
    let mut last = None;
    for (i, arm) in requirement.split(" || ").enumerate() {
        if i >= 32 {
            return None;
        }
        let (operator, raw) = arm.split_at(usize::from(arm.starts_with(['^', '~'])));
        let version = Version::parse(raw).ok()?;
        if !version.pre.is_empty() || !version.build.is_empty() {
            return None;
        }
        let components = (version.major, version.minor, version.patch);
        let (line, end) = match (operator, components) {
            ("^", (major, _, _)) if major > 0 => ((major, 0, 0), (major, u64::MAX, u64::MAX)),
            ("^", (0, 0, _)) | ("", _) => (components, components),
            (_, (major, minor, _)) => ((major, minor, 0), (major, minor, u64::MAX)),
        };
        // Imported ranges may start partway through an existing major or
        // minor. Compare the actual floor, not the full compatibility line.
        if previous_end.is_some_and(|prior| components <= prior) {
            return None;
        }
        previous_end = Some(end);
        last = Some((operator, raw, components == line));
    }
    last.filter(|(op, _, _)| !op.is_empty())
}

pub(crate) fn peer_floor(requirement: &str) -> Option<(&str, &str)> {
    peer_tail(requirement).map(|(operator, floor, _)| (operator, floor))
}

pub(crate) struct NpmDeclaration {
    name: String,
    current: String,
    pub section: &'static str,
    pub alias: Option<String>,
}

impl NpmDeclaration {
    fn identity(&self) -> (&str, &str) {
        (&self.name, &self.current)
    }
}

/// One contiguous index per requested manifest. The registry package and
/// requirement identify a declaration. Alias names never change lookup keys.
#[derive(Default)]
pub(crate) struct NpmDepTypes(Vec<NpmDeclaration>);

impl NpmDepTypes {
    pub fn get(&self, name: &str, current: &str) -> Option<&NpmDeclaration> {
        let index = self
            .0
            .binary_search_by(|d| d.identity().cmp(&(name, current)))
            .ok()?;
        self.0.get(index)
    }
}

pub(crate) fn npm_dep_types(file: &str, content: &str) -> Result<NpmDepTypes, String> {
    let mut types = NpmDepTypes::default();
    if file.rsplit('/').next() != Some("package.json") {
        return Ok(types);
    }
    scan_json(
        file,
        content,
        ("npm", "npm"),
        NPM_SECTIONS,
        |item, section, alias| {
            let dep = item.dep;
            if dep.manager == "npm" {
                types.0.push(NpmDeclaration {
                    name: dep.name,
                    current: dep.current,
                    section,
                    alias,
                });
            }
            Ok(())
        },
    )?;
    types
        .0
        .sort_unstable_by(|a, b| a.identity().cmp(&b.identity()));
    if types
        .0
        .windows(2)
        .any(|items| items[0].identity() == items[1].identity())
    {
        return Err("ambiguous npm dependency type".into());
    }
    Ok(types)
}

fn json_sections(
    file: &str,
    content: &str,
    provider: (&str, &str),
    allowed: &[&'static str],
) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    scan_json(file, content, provider, allowed, |item, _, _| {
        hits.push(item);
        Ok(())
    })?;
    Ok(hits)
}

fn scan_json(
    file: &str,
    content: &str,
    provider: (&str, &str),
    allowed: &[&'static str],
    mut emit: impl FnMut(Hit, &'static str, Option<String>) -> Result<(), String>,
) -> Result<(), String> {
    // Validate first, then retain exact token offsets to avoid reformatting the manifest.
    let is_object = json_check::object(content)
        .map_err(|err| format!("invalid manifest JSON at line {}", err.line()))?;
    if !is_object {
        return Err("expected a JSON object".into());
    }
    let mut sections = BTreeSet::new();
    let mut packages = BTreeSet::new();
    let mut tokens = JSON_TOKEN.find_iter(content).peekable();
    let mut depth = 0_usize;
    let mut section = None;
    let mut bun_catalog = false;
    let mut dev_engines = false;
    while let Some(token) = tokens.next() {
        match token.as_str() {
            "{" | "[" => depth += 1,
            "}" | "]" => depth -= 1,
            _ if depth <= 2 && tokens.peek().is_some_and(|t| t.as_str() == ":") => {
                let key: String =
                    serde_json::from_str(token.as_str()).map_err(|_| "invalid key")?;
                tokens.next();
                let value = tokens.peek().ok_or("missing value")?;
                if depth == 1 {
                    dev_engines =
                        provider.0 == "npm" && key == "devEngines" && value.as_str() == "{";
                    if provider.0 == "npm" && key == "devEngines" && !sections.insert(key.clone()) {
                        return Err("duplicate devEngines".into());
                    }
                    bun_catalog = provider.0 == "npm" && key == "catalog" && value.as_str() == "{";
                    section = if bun_catalog {
                        Some("catalog")
                    } else {
                        allowed.iter().copied().find(|s| *s == key)
                    };
                    if section.is_some() {
                        if !sections.insert(key) || value.as_str() != "{" {
                            return Err("duplicate or invalid dependency section".into());
                        }
                        packages.clear();
                        continue;
                    }
                }
                if key == "packageManager" && provider.0 == "npm" && (depth == 1 || dev_engines) {
                    if !sections.insert(key) {
                        return Err("ambiguous package manager declarations".into());
                    }
                    if let Some((item, alias)) =
                        package_manager::declaration(file, content, *value, depth == 2)
                    {
                        emit(
                            item,
                            if depth == 1 {
                                "packageManager"
                            } else {
                                "devEngines.packageManager"
                            },
                            alias,
                        )?;
                    }
                    continue;
                }
                if depth == 2
                    && let Some(section) = section
                {
                    let provider = if bun_catalog {
                        ("bun", "npm")
                    } else {
                        provider
                    };
                    if !packages.insert(key.clone()) || !value.as_str().starts_with('"') {
                        return Err("duplicate or invalid dependency".into());
                    }
                    let span = value.start() + 1..value.end() - 1;
                    let raw = &content[span.clone()];
                    if provider.0 == "deno" {
                        if let Some((source, rest)) = raw.split_once(':')
                            && matches!(source, "npm" | "jsr")
                            && let Some((name, version)) = rest.rsplit_once('@')
                            && (source == "npm" || name.starts_with('@'))
                            && text::PACKAGE_NAME.is_match(name)
                            && Version::parse(strip_prefix(version)).is_ok()
                        {
                            emit(
                                hit(
                                    file,
                                    content,
                                    ("deno", source),
                                    name,
                                    span.end - version.len()..span.end,
                                ),
                                section,
                                None,
                            )?;
                        }
                        continue;
                    }
                    if matches!(provider.0, "npm" | "bun")
                        && let Some((name, version)) =
                            raw.strip_prefix("npm:").and_then(|s| s.rsplit_once('@'))
                        && text::PACKAGE_NAME.is_match(name)
                        && (Version::parse(strip_prefix(version)).is_ok()
                            || (provider.0 == "npm"
                                && section == "peerDependencies"
                                && version.contains(" || ")
                                && peer_floor(version).is_some()))
                    {
                        emit(
                            hit(
                                file,
                                content,
                                provider,
                                name,
                                span.end - version.len()..span.end,
                            ),
                            section,
                            Some(key),
                        )?;
                        continue;
                    }
                    if provider.0 == "npm"
                        && section == "peerDependencies"
                        && raw.contains(" || ")
                        && peer_floor(raw).is_some()
                    {
                        emit(hit(file, content, provider, &key, span), section, None)?;
                        continue;
                    }
                    if Version::parse(strip_prefix(raw)).is_ok()
                        && (provider.0 != "composer" || key.contains('/'))
                    {
                        emit(hit(file, content, provider, &key, span), section, None)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

static GEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*gem[ \t]+['"]([a-zA-Z0-9_.-]+)['"][ \t]*,[ \t]*['"]((?:(?:~>|>=)[ \t]*)?[0-9][a-zA-Z0-9.+-]*)['"][ \t]*(?:#[^\n]*)?\r?$"#)
        .expect("Gemfile pattern")
});

fn cargo(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    walk_cargo(content, |name, _, _, span| {
        hits.push(hit(file, content, ("cargo", "crate"), name, span));
    })?;
    Ok(hits)
}

fn walk_cargo(
    content: &str,
    mut record: impl FnMut(&str, Option<&str>, Option<&'static str>, Range<usize>),
) -> Result<(), String> {
    let doc = toml_edit::ImDocument::parse(content).map_err(|_| "invalid Cargo.toml")?;
    let root = doc.as_table();
    let workspace = root.get("workspace").and_then(toml_edit::Item::as_table);
    let targets = root
        .get("target")
        .and_then(toml_edit::Item::as_table)
        .into_iter()
        .flat_map(|targets| targets.iter().filter_map(|(_, target)| target.as_table()));
    for (parent, is_workspace) in std::iter::once((root, false))
        .chain(workspace.map(|table| (table, true)))
        .chain(targets.map(|table| (table, false)))
    {
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(table) = parent.get(section).and_then(toml_edit::Item::as_table_like) else {
                continue;
            };
            for (alias, spec) in table.iter() {
                let (name, version) = if let Some(fields) = spec.as_table_like() {
                    if ["git", "path", "workspace", "registry", "registry-index"]
                        .iter()
                        .any(|k| fields.contains_key(k))
                    {
                        continue;
                    }
                    let name = fields
                        .get("package")
                        .and_then(toml_edit::Item::as_str)
                        .unwrap_or(alias);
                    let Some(value) = fields.get("version") else {
                        continue;
                    };
                    (name, value)
                } else {
                    (alias, spec)
                };
                let Some(value) = version.as_str() else {
                    continue;
                };
                // Bare Cargo requirements like "1" or "0.4" describe a
                // release line. Keep the component count in the source.
                if Version::parse(strip_prefix(value)).is_err() && numeric_pin(value).is_none() {
                    continue;
                }
                let raw = version.span().ok_or("missing version span")?;
                if raw.len() == value.len() + 2
                    && content.get(raw.start + 1..raw.end - 1) == Some(value)
                {
                    let kind = match (is_workspace, section) {
                        (false, kind) => Some(kind),
                        (true, "dependencies") => Some("workspace.dependencies"),
                        (true, _) => None,
                    };
                    record(
                        name,
                        (alias != name).then_some(alias),
                        kind,
                        raw.start + 1..raw.end - 1,
                    );
                }
            }
        }
    }
    Ok(())
}

/// A runner family defines the literal grammar. Ubuntu labels carry an
/// explicit two-digit release month, while Windows and macOS use integers.
pub(crate) fn runner_version(family: &str, raw: &str) -> Option<(Version, usize)> {
    match family {
        "ubuntu" | "ubuntu-arm" => {
            let (year, month) = raw.split_once('.')?;
            if year.len() != 2
                || !year.bytes().all(|b| b.is_ascii_digit())
                || year.starts_with('0')
                || !matches!(month, "04" | "10")
            {
                return None;
            }
            Some((Version::new(year.parse().ok()?, month.parse().ok()?, 0), 2))
        }
        "macos" | "macos-intel" | "macos-large" | "macos-xlarge" | "windows-arm"
            if raw.len() == 2 =>
        {
            numeric_pin(raw).filter(|(_, n)| *n == 1)
        }
        "windows" if raw.len() == 4 && raw.starts_with("20") => {
            numeric_pin(raw).filter(|(_, n)| *n == 1)
        }
        _ => None,
    }
}

pub(crate) fn runner_label(family: &str, version: &Version) -> String {
    if matches!(family, "ubuntu" | "ubuntu-arm") {
        format!("{}.{:02}", version.major, version.minor)
    } else {
        version.major.to_string()
    }
}

fn runner(text: &str, base: usize) -> Option<(&str, &str, Range<usize>)> {
    let raw = text
        .strip_prefix("runs-on: ")
        .or_else(|| text.strip_prefix("runner: "))?;
    let value = raw.split_once(" #").map_or(raw, |(s, _)| s).trim();
    let label = if let Some(quote) = value.chars().next().filter(|q| matches!(q, '\'' | '"')) {
        value.strip_prefix(quote)?.strip_suffix(quote)?
    } else {
        value
    };
    let (platform, pin) = label.split_once('-')?;
    let (version, suffix) = pin.split_once('-').unwrap_or((pin, ""));
    let family = match (platform, suffix) {
        ("ubuntu" | "windows" | "macos", "") if pin == version => platform,
        ("ubuntu", "arm") => "ubuntu-arm",
        ("windows", "arm") => "windows-arm",
        ("macos", "intel") => "macos-intel",
        ("macos", "large") => "macos-large",
        ("macos", "xlarge") => "macos-xlarge",
        _ => return None,
    };
    runner_version(family, version)?;
    let start = base + text.find(label)? + platform.len() + 1;
    Some((family, version, start..start + version.len()))
}

static ACTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r##"^uses: +(['"]?)(?:https://github\.com/)?([A-Za-z0-9_-][A-Za-z0-9_.-]*/[A-Za-z0-9_-][A-Za-z0-9_.-]*)(?:/[A-Za-z0-9_./-]+)?@([^'"#\s]+)(['"]?)(?: +#.*)?$"##)
        .expect("GitHub Actions pattern")
});

fn action_pin(version: &str) -> bool {
    // Never interpret an all-numeric Git object identifier as a release line.
    !(version.len() >= 7 && version.bytes().all(|c| c.is_ascii_hexdigit())) && runtime_pin(version)
}

// Restrict to block-style jobs and steps. Never treat shell script lines as actions.
fn actions(
    file: &str,
    content: &str,
    mut visit: impl FnMut(&str, &str, &str, Range<usize>),
) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    walk_actions(file, content, |binding, version, span| {
        let ActionRef { source, name, .. } = binding;
        match seen.entry((source, name.to_owned())) {
            std::collections::btree_map::Entry::Occupied(old) if old.get() != version => {
                return Err("mixed workflow versions for one dependency".into());
            }
            std::collections::btree_map::Entry::Occupied(_) => {}
            std::collections::btree_map::Entry::Vacant(new) => {
                new.insert(version.to_owned());
                hits.push(hit(
                    file,
                    content,
                    ("github-actions", source),
                    name,
                    span.clone(),
                ));
            }
        }
        visit(source, name, version, span);
        Ok(())
    })?;
    Ok(hits)
}

struct ActionRef<'a> {
    source: &'static str,
    kind: &'static str,
    name: &'a str,
}

impl<'a> ActionRef<'a> {
    fn image(name: &'a str, kind: &'static str) -> Self {
        Self {
            source: "docker",
            name,
            kind,
        }
    }

    fn tag(name: &'a str, reference: &str) -> Self {
        let path = action_path(reference)
            .strip_prefix(name)
            .and_then(|s| s.strip_prefix("/.github/workflows/"));
        let workflow = path.is_some_and(|s| {
            !s.contains('/')
                && [".yml", ".yaml"]
                    .iter()
                    .any(|ext| s.len() > ext.len() && s.ends_with(ext))
        });
        Self {
            source: "github-tags",
            name,
            kind: if workflow { "workflow" } else { "action" },
        }
    }
}

// Keep the literal role until after each occurrence has been visited.
// Extraction and edits share this path with matchDepTypes indexing.
fn walk_actions(
    file: &str,
    content: &str,
    mut record: impl FnMut(ActionRef<'_>, &str, Range<usize>) -> Result<(), String>,
) -> Result<(), String> {
    if actions_manifest::matches(file) {
        return actions_manifest::scan(content, &mut record);
    }
    for (image, kind) in text::map_images(file, content, "github-actions", |hit, kind| (hit, kind))
    {
        record(
            ActionRef::image(&image.dep.name, kind),
            &image.dep.current,
            image.span,
        )?;
    }
    workflow_literals(content, |literal, version, span| {
        let binding = match literal {
            WorkflowLiteral::Input(tool) => ActionRef {
                source: tool.datasource,
                name: tool.package,
                kind: "uses-with",
            },
            WorkflowLiteral::Docker(name) => ActionRef::image(name, "docker"),
            WorkflowLiteral::Service(name) => ActionRef::image(name, "service"),
            WorkflowLiteral::Runner(name) => ActionRef {
                source: "github-runners",
                name,
                kind: "github-runner",
            },
            WorkflowLiteral::Action {
                repository,
                reference,
            } if action_pin(version) => ActionRef::tag(repository, reference),
            _ => return Ok(()),
        };
        record(binding, version, span)
    })
}

pub(crate) enum WorkflowLiteral<'a> {
    Input(&'static actions_inputs::Tool),
    Docker(&'a str),
    Service(&'a str),
    Runner(&'a str),
    Action {
        repository: &'a str,
        reference: &'a str,
    },
}

fn action_path(reference: &str) -> &str {
    const GITHUB: &str = "https://github.com/";
    reference.strip_prefix(GITHUB).unwrap_or(reference)
}

fn action_reference(value: &str, base: usize) -> Option<(WorkflowLiteral<'_>, &str, Range<usize>)> {
    let caps = ACTION.captures(value)?;
    if caps[1] != caps[4] {
        return None;
    }
    let repository = caps.get(2)?;
    let version = caps.get(3)?;
    // Keep the origin in the literal reference. A bare action approval
    // cannot authorize a commit change in an absolute URL.
    let reference = &value[caps.get(1)?.end()..version.start() - 1];
    if reference.starts_with("https://")
        && (!action_pin(version.as_str())
            || action_path(reference)
                .split('/')
                .any(|part| matches!(part, "" | "." | "..")))
    {
        return None;
    }
    Some((
        WorkflowLiteral::Action {
            repository: repository.as_str(),
            reference,
        },
        version.as_str(),
        base + version.start()..base + version.end(),
    ))
}

pub(crate) fn workflow_literals(
    content: &str,
    mut visit: impl FnMut(WorkflowLiteral<'_>, &str, Range<usize>) -> Result<(), String>,
) -> Result<(), String> {
    let mut runner_jobs = BTreeSet::new();
    let mut action_jobs = BTreeSet::new();
    let mut services = BTreeSet::new();
    let mut stack = Vec::<(usize, &str)>::new();
    let mut start = 0;
    let mut step_indent = None;
    let mut step_uses = false;
    let mut action_step = actions_pnpm::Step::default();
    let mut matrix = Vec::new();
    let mut matrix_selected = false;
    let mut arch_row = None;
    // A sentinel flushes the final job after both its matrix and selector
    // have been inspected. Either field can precede the other.
    for line in content.split_inclusive('\n').chain([""]) {
        let offset = start;
        start += line.len();
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        let text = trimmed.trim_end();
        if !line.is_empty() && (text.is_empty() || text.starts_with('#')) {
            continue;
        }
        while stack.last().is_some_and(|(n, _)| *n >= indent) {
            stack.pop();
        }
        if stack.len() < 2 {
            services.clear();
            for (family, version, span) in matrix.drain(..) {
                if matrix_selected {
                    visit(WorkflowLiteral::Runner(family), version, span)?;
                }
            }
            matrix_selected = false;
            arch_row = None;
        }
        let mut candidate = None;
        match stack.as_slice() {
            [(0, "jobs"), (_, job)]
                if !job.is_empty()
                    && job
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)) =>
            {
                step_indent = None;
                action_step = actions_pnpm::Step::default();
                if text.starts_with("runs-on:") {
                    if !runner_jobs.insert(*job) {
                        return Err("duplicate runs-on for one workflow job".into());
                    }
                    matrix_selected = text == "runs-on: ${{ matrix.runner }}";
                    if let Some((family, version, span)) = runner(text, offset + indent) {
                        visit(WorkflowLiteral::Runner(family), version, span)?;
                    }
                } else if text.starts_with("uses:") {
                    if !action_jobs.insert(*job) {
                        return Err("duplicate workflow uses".into());
                    }
                    candidate = Some((text, offset + indent));
                }
            }
            [
                (0, "jobs"),
                (_, _),
                (_, "strategy"),
                (_, "matrix"),
                (_, "include"),
            ] => match text {
                "- arch: x86_64" => arch_row = Some((indent + 2, "ubuntu")),
                "- arch: aarch64" => arch_row = Some((indent + 2, "ubuntu-arm")),
                _ => {
                    if let Some((column, expected)) = arch_row.take()
                        && column == indent
                        && text.starts_with("runner:")
                        && let Some((family, version, span)) = runner(text, offset + indent)
                        && family == expected
                    {
                        matrix.push((family, version, span));
                    }
                }
            },
            [(0, "jobs"), (_, job), (_, "services")]
                if !job.is_empty()
                    && job
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)) =>
            {
                if let Some((key, raw)) = text.split_once(':')
                    && key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                {
                    if !services.insert(key) {
                        return Err("duplicate workflow service".into());
                    }
                    if let Some((name, version, span)) =
                        actions_docker::service(raw, offset + indent + key.len() + 1)
                    {
                        visit(WorkflowLiteral::Service(name), version, span)?;
                    }
                }
            }
            [(0, "jobs"), (_, _), (_, "steps"), (depth, "with")]
                if step_indent.is_some_and(|n| n + 2 == *depth) && indent == depth + 2 =>
            {
                if let Some(tool) = action_step.selected()
                    && let Some((version, span)) = action_step.input(text, offset + indent)?
                {
                    visit(WorkflowLiteral::Input(tool), version, span)?;
                }
            }
            [(0, "jobs"), (_, _), (_, "steps")] => {
                if let Some(rest) = text.strip_prefix("- ")
                    && *step_indent.get_or_insert(indent) == indent
                {
                    step_uses = false;
                    action_step = actions_pnpm::Step::default();
                    let value = rest.trim_start_matches(' ');
                    candidate = Some((value, offset + indent + text.len() - value.len()));
                } else if step_indent.is_some_and(|n| n + 2 == indent) {
                    action_step.field(text)?;
                    candidate = Some((text, offset + indent));
                }
                if candidate.is_some_and(|(value, _)| value.starts_with("uses:"))
                    && std::mem::replace(&mut step_uses, true)
                {
                    return Err("duplicate step uses".into());
                }
            }
            _ => {}
        }
        if let Some((value, base)) = candidate
            && matches!(stack.as_slice(), [(0, "jobs"), (_, _), (_, "steps")])
            && value.contains("docker://")
            && let Some((name, version, span)) = actions_docker::literal("uses:", value, base)
        {
            visit(WorkflowLiteral::Docker(name), version, span)?;
        } else if let Some((value, base)) = candidate
            && let Some((literal, version, span)) = action_reference(value, base)
        {
            if matches!(stack.as_slice(), [(0, "jobs"), (_, _), (_, "steps")]) {
                action_step.select(&literal, version);
            }
            visit(literal, version, span)?;
        }
        let run_step = text
            .strip_prefix("- ")
            .and_then(|s| s.split_once(':'))
            .is_some_and(|(key, _)| key.trim().trim_matches(['\'', '"']) == "run");
        if !text.starts_with("- ") || run_step {
            let key = if text
                .strip_prefix("services: ")
                .is_some_and(|comment| comment.trim_start().starts_with('#'))
            {
                "services"
            } else {
                text.trim_end_matches(':')
            };
            stack.push((indent, key));
        }
    }
    Ok(())
}

pub(crate) fn image_replacement(current: &str, next: &str) -> Result<Version, String> {
    let old = observed_image_tag(current).ok_or("invalid image tag")?;
    let new = observed_image_tag(next).ok_or("invalid replacement image tag")?;
    if old.precision != new.precision
        || old.suffix != new.suffix
        || image_rank(&new.version, new.numbers) <= image_rank(&old.version, old.numbers)
    {
        return Err("image tag must advance with matching precision and flavor".into());
    }
    Ok(new.version)
}

fn edit_workflow(content: &str, update: &Update, reviewed_plan: bool) -> Result<String, String> {
    let dep = &update.dep;
    if dep.manager != "github-actions"
        || !(workflow(&dep.file) || actions_manifest::matches(&dep.file))
    {
        return Err("invalid workflow scope".into());
    }
    if dep.datasource == "docker" {
        image_replacement(&dep.current, &update.next)?;
        // The YAML and step readers report independent spans. Reorder only
        // this image's offsets before applying any replacements.
        let mut spans = Vec::new();
        actions(&dep.file, content, |source, name, version, span| {
            if source == "docker" && name == dep.name && version == dep.current {
                spans.push(span);
            }
        })?;
        if spans.is_empty() {
            return Err("stale workflow image".into());
        }
        spans.sort_unstable_by_key(|s| s.start);
        let mut output = String::with_capacity(content.len());
        let mut offset = 0;
        for span in spans {
            output.push_str(
                content
                    .get(offset..span.start)
                    .ok_or("overlapping image spans")?,
            );
            output.push_str(&update.next);
            offset = span.end;
        }
        output.push_str(&content[offset..]);
        return Ok(output);
    }
    let (prefix, next) = if actions_inputs::Tool::dependency(dep).is_some() {
        actions_pnpm::check(&dep.current, &update.next)?;
        ("", update.next.as_str())
    } else if dep.datasource == "github-runners" {
        let (current, _) = runner_version(&dep.name, &dep.current).ok_or("invalid runner label")?;
        let (target, _) =
            runner_version(&dep.name, &update.next).ok_or("invalid runner replacement")?;
        if target <= current {
            return Err("runner replacement must advance".into());
        }
        ("", update.next.as_str())
    } else {
        let prefix = if dep.current.starts_with('v') {
            "v"
        } else {
            ""
        };
        let old = &dep.current[prefix.len()..];
        let next = update.next.strip_prefix(prefix).unwrap_or(&update.next);
        if !action_pin(&update.next) {
            return Err("invalid action replacement".into());
        }
        if let Some((current, precision @ (1 | 2))) = numeric_pin(old) {
            let (target, count) = numeric_pin(next).ok_or("invalid action replacement")?;
            let observed_fallback = reviewed_plan
                && dep.datasource == "github-tags"
                && count > precision
                && (target.major > current.major
                    || (precision == 2
                        && target.major == current.major
                        && target.minor > current.minor));
            if !update.next.starts_with(prefix) || (count != precision && !observed_fallback) {
                return Err("action pin precision changed".into());
            }
        } else if Version::parse(next).is_err() {
            return Err("invalid action version".into());
        }
        (prefix, next)
    };
    let mut output = String::with_capacity(content.len());
    let mut offset = 0;
    actions(&dep.file, content, |source, name, version, span| {
        if source == dep.datasource && name == dep.name && version == dep.current {
            output.push_str(&content[offset..span.start + prefix.len()]);
            output.push_str(next);
            offset = span.end;
        }
    })?;
    if offset == 0 {
        return Err("stale workflow version".into());
    }
    output.push_str(&content[offset..]);
    Ok(output)
}

fn workflow(file: &str) -> bool {
    file.starts_with(".github/workflows/") && (file.ends_with(".yml") || file.ends_with(".yaml"))
}

/// Short release-line tags are eligible only in selected grammars. Version
/// selection still requires explicit loose versioning in the planner.
fn runtime_pin(value: &str) -> bool {
    let raw = value.strip_prefix('v').unwrap_or(value);
    Version::parse(raw).is_ok() || numeric_pin(raw).is_some()
}

/// A suffix can select an incompatible operating system or libc. Never
/// interpret image flavors as SemVer prereleases or drop them implicitly.
fn image_pin(value: &str) -> bool {
    observed_image_tag(value).is_some()
}

fn strip_prefix(value: &str) -> &str {
    value
        .strip_prefix("~>")
        .or_else(|| value.strip_prefix(['^', '~', '=', 'v']))
        .unwrap_or(value)
        .trim_start()
}

fn locate(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let (provider, matcher) = match file.rsplit('/').next() {
        Some("dotnet-tools.json") => return dotnet::parse(file, content, "dotnet-tools"),
        Some("global.json") => return dotnet::parse(file, content, "dotnet-sdk"),
        Some("gradle-wrapper.properties") => return wrapper::distribution(file, content, false),
        Some("pubspec.yaml") => return Ok(text::pubspec(file, content)),
        Some(".pre-commit-config.yaml" | ".pre-commit-config.yml") => {
            return Ok(text::precommit(file, content));
        }
        Some("build.gradle" | "build.gradle.kts") => return Ok(text::gradle(file, content)),
        Some("renovate.json" | ".renovaterc.json") => {
            return sources::json(file, content, "renovate-config");
        }
        Some("apm.yml" | "apm.yaml") => return Ok(sources::workflow(file, content, "apm")),
        Some(".vela.yml" | ".vela.yaml") => return Ok(text::images(file, content, "velaci")),
        Some(name)
            if name.ends_with(".json")
                && (file.starts_with("src/main/features/")
                    || file.contains("/src/main/features/")) =>
        {
            return sources::json(file, content, "osgi");
        }
        Some("builder.yml" | "builder.yaml" | "builder-config.yaml" | "builder-config.yml") => {
            return Ok(text::collector(file, content));
        }
        Some("devbox.json") => return sources::json(file, content, "devbox"),
        Some("jsonnetfile.json") => return sources::json(file, content, "jsonnet-bundler"),
        Some("project.toml") => return sources::buildpacks(file, content),
        Some("project.yml" | "project.yaml")
            if content.lines().any(|line| line.trim_end() == "packages:") =>
        {
            return Ok(sources::xcodegen(file, content));
        }
        Some("pipeline.yml" | "pipeline.yaml") if file.starts_with(".buildkite/") => {
            return Ok(sources::buildkite(file, content));
        }
        Some("bitrise.yml" | "bitrise.yaml") => {
            return Ok(sources::workflow(file, content, "bitrise"));
        }
        Some("flake.nix") => (("nix", "github-tags"), &*literal::FLAKE),
        Some("desired-state.yml" | "desired-state.yaml") => {
            return Ok(deployment::helmsman(file, content));
        }
        Some("vendir.yml" | "vendir.yaml")
            if content
                .lines()
                .any(|line| line.starts_with("apiVersion: vendir.k14s.io/"))
                && content
                    .lines()
                    .any(|line| line.trim_end() == "kind: Config")
                && !content.lines().any(|line| line.trim_end() == "---") =>
        {
            return Ok(text::images(file, content, "vendir"));
        }
        Some("batect.yml" | "batect.yaml") => return Ok(text::images(file, content, "batect")),
        Some("runtime.txt") => return Ok(runtime::runtime_txt(file, content)),
        Some("smithy-build.json") => return sources::smithy(file, content),
        Some(name) if name.ends_with(".js") || name.ends_with(".mjs") || name.ends_with(".ts") => {
            (("cdnurl", "npm"), &*literal::CDN)
        }
        Some(".travis.yml" | ".travis.yaml") => return Ok(text::travis(file, content)),
        Some("devcontainer.json" | ".devcontainer.json") => {
            return dotnet::parse(file, content, "devcontainer");
        }
        Some("azure-pipelines.yml" | "azure-pipelines.yaml") => {
            return Ok(text::images(file, content, "azure-pipelines"));
        }
        Some("cloudbuild.yml" | "cloudbuild.yaml") => {
            return Ok(text::images(file, content, "cloudbuild"));
        }
        Some(".crow.yml" | ".crow.yaml") => return Ok(text::images(file, content, "crow")),
        Some("bitbucket-pipelines.yml" | "bitbucket-pipelines.yaml") => {
            return Ok(text::images(file, content, "bitbucket-pipelines"));
        }
        Some(".gitlab-ci.yml" | ".gitlab-ci.yaml") => {
            let mut hits = text::images(file, content, "gitlabci");
            hits.extend(text::dependencies(file, content, "gitlab")?);
            return Ok(hits);
        }
        Some("config.yml" | "config.yaml") if file.starts_with(".circleci/") => {
            let mut hits = text::images(file, content, "circleci");
            hits.extend(sources::workflow(file, content, "circleci"));
            return Ok(hits);
        }
        Some("kustomization.yaml" | "kustomization.yml" | "Kustomization") => {
            return text::kustomize(file, content);
        }
        Some(".drone.yml" | ".drone.yaml") => return Ok(text::images(file, content, "droneci")),
        Some(".woodpecker.yml" | ".woodpecker.yaml") => {
            return Ok(text::images(file, content, "woodpecker"));
        }
        Some("pom.xml") => return xml::parse(file, content, true),
        Some(name) if xml::nuget_file(name) => return xml::parse(file, content, false),
        Some("pyproject.toml" | "Pipfile") => return catalog::parse(file, content),
        Some(name) if name.ends_with(".versions.toml") => return catalog::parse(file, content),
        Some(
            name @ (".bun-version"
            | ".terraform-version"
            | ".terragrunt-version"
            | ".opentofu-version"
            | ".bazelversion"
            | ".nvmrc"
            | ".node-version"
            | ".ruby-version"
            | ".python-version"
            | ".go-version"
            | ".tool-versions"
            | "rust-toolchain"
            | "rust-toolchain.toml"),
        ) => return runtime::parse(file, content, name),
        Some("Cargo.toml") => return cargo(file, content),
        Some(_) if workflow(file) || actions_manifest::matches(file) => {
            return actions(file, content, |_, _, _, _| {});
        }
        Some(name) if text::compose_name(name) => return Ok(text::compose(file, content)),
        Some("mise.toml" | ".mise.toml") => return runtime::tools(file, content, "mise"),
        Some("pnpm-workspace.yaml" | "pnpm-workspace.yml") => return Ok(text::pnpm(file, content)),
        Some("package.json") => return json_sections(file, content, ("npm", "npm"), NPM_SECTIONS),
        Some("composer.json") => {
            return json_sections(
                file,
                content,
                ("composer", "packagist"),
                &["require", "require-dev"],
            );
        }
        Some("gleam.toml") => return catalog::package_table(file, content, false),
        Some("pixi.toml") => return catalog::package_table(file, content, true),
        Some(name) if name.ends_with(".container") => return Ok(text::quadlet(file, content)),
        Some(".tflint.hcl") => return text::terraform(file, content),
        Some("go.mod") => return text::go(file, content),
        Some(
            name @ ("Chart.yaml" | "Chart.yml" | "helmfile.yaml" | "helmfile.yml"
            | "requirements.yml" | "requirements.yaml"),
        ) => return text::dependencies(file, content, name),
        Some(name) if name.ends_with(".tf") || name.ends_with(".tofu") => {
            return text::terraform(file, content);
        }
        Some(name)
            if name.ends_with(".txt")
                && (name.starts_with("requirements")
                    || name.starts_with("constraints")
                    || file.split('/').any(|v| v == "requirements")) =>
        {
            return Ok(text::requirements(file, content));
        }
        Some(name) if name.ends_with(".yaml") || name.ends_with(".yml") => {
            let mut hits = text::images(file, content, "kubernetes");
            hits.extend(deployment::extract(file, content));
            if content.contains("config.projectsveltos.io/") {
                hits.extend(deployment::sveltos(file, content));
            }
            if file
                .split('/')
                .any(|part| matches!(part, "tasks" | "playbooks" | "ansible"))
            {
                hits.extend(text::images(file, content, "ansible"));
            }
            return Ok(hits);
        }
        Some("deno.json") => return json_sections(file, content, ("deno", "npm"), &["imports"]),
        Some("ProjectVersion.txt") if unity_editor::exact_manifest(file) => {
            return unity_editor::extract(file, content);
        }
        Some("manifest.json") if file == "manifest.json" => {
            return catalog::root_assistant_manifest(file, content);
        }
        Some("manifest.json")
            if file == "Packages/manifest.json" || file.ends_with("/Packages/manifest.json") =>
        {
            return json_sections(file, content, ("unity3d", "unity3d"), &["dependencies"]);
        }
        Some("conanfile.txt") => return Ok(literal::conan(file, content)),
        Some("build.properties")
            if file == "project/build.properties"
                || file.ends_with("/project/build.properties") =>
        {
            return Ok(literal::sbt_version(file, content));
        }
        Some("project.clj") => (("leiningen", "clojure"), &*literal::LEIN),
        Some("deps.edn") => (("deps-edn", "clojure"), &*literal::EDN),
        Some("paket.dependencies") => (("paket", "nuget"), &*literal::PAKET),
        Some(name) if name.ends_with(".main.kts") => {
            (("kotlin-script", "maven"), &*literal::KOTLIN)
        }
        Some(".fvmrc") => return Ok(literal::configuration(file, content, true)),
        Some(".scalafmt.conf") => return Ok(literal::configuration(file, content, false)),
        Some("elm.json") => return elm::extract(file, content),
        Some("Project.toml" | "JuliaProject.toml") => return catalog::julia(file, content),
        Some(".prototools") => return runtime::tools(file, content, "proto"),
        Some("Mintfile") => (("mint", "github-tags"), &*literal::MINT),
        Some("Puppetfile") => (("puppet", "puppet-forge"), &*literal::PUPPET),
        Some("setup.py") => {
            let mut hits = catalog::script(file, content)?;
            hits.extend(catalog::setup_py(file, content));
            return Ok(hits);
        }
        Some("WORKSPACE" | "WORKSPACE.bazel") => (("bazel", "github-tags"), &*literal::BAZEL_GIT),
        Some("terragrunt.hcl") => (("terragrunt", "github-tags"), &*literal::TERRAGRUNT),
        Some(name) if name.ends_with(".html") => (("html", "npm"), &*literal::SCRIPT_SRC),
        Some(name) if name.ends_with(".bicep") => (("bicep", "docker"), &*literal::BICEP),
        Some(name) if name.ends_with(".py") => return catalog::script(file, content),
        Some("manifest.json")
            if file
                .split('/')
                .any(|p| matches!(p, "custom_components" | "components")) =>
        {
            return catalog::assistant_manifest(file, content);
        }
        Some(".bazeliskrc") => return Ok(runtime::bazelisk(file, content)),
        Some("maven-wrapper.properties") => return wrapper::distribution(file, content, true),
        Some("ivy.xml") => return xml::parse(file, content, false),
        Some(name) if name.ends_with(".cake") => (("cake", "nuget"), &*literal::CAKE),
        Some(name) if name.ends_with(".cabal") => (("haskell-cabal", "hackage"), &*literal::CABAL),
        Some("jenkins-plugins.txt") => (("jenkins", "jenkins-plugins"), &*literal::JENKINS),
        Some("plugins.txt") if file.split('/').any(|s| s == "jenkins") => {
            (("jenkins", "jenkins-plugins"), &*literal::JENKINS)
        }
        Some("cpanfile") => (("cpanfile", "cpan"), &*literal::CPAN),
        Some(name) if name.ends_with(".typ") => (("typst", "typst"), &*literal::TYPST),
        Some("rebar.config") => return hex::extract(file, content),
        Some("setup.cfg") => return Ok(text::setup_cfg(file, content)),
        Some(name)
            if name.ends_with(".in")
                && (name.starts_with("requirements")
                    || file.split('/').any(|v| v == "requirements")) =>
        {
            return Ok(text::requirements(file, content));
        }
        Some("MODULE.bazel") => (("bazel-module", "bazel"), &*literal::BAZEL),
        Some("Package.swift") => (("swift", "github-tags"), &*literal::SWIFT),
        Some("Podfile") => (("cocoapods", "pod"), &*literal::POD),
        Some("mix.exs") => return hex::extract(file, content),
        Some(name) if name.ends_with(".gemspec") => (("gemspec", "rubygems"), &*literal::GEMSPEC),
        Some(name) if name.ends_with(".sbt") => return Ok(literal::sbt(file, content)),
        Some("Gemfile") => (("bundler", "rubygems"), &*GEM),
        Some(name) if dockerfile::matches(name) => return dockerfile::locate(file, content),
        _ => return Ok(Vec::new()),
    };
    let mut hits = if file.rsplit('/').next() == Some("package.js") {
        literal::meteor(file, content)
    } else {
        Vec::new()
    };
    let cpan_perl = provider == ("cpanfile", "cpan") && cpan_perl_direct(content);
    for caps in matcher.captures_iter(content) {
        let version = caps.get(2).ok_or("missing version")?;
        let recognized = if provider.1 == "docker" {
            image_pin(version.as_str())
        } else if provider.0 == "bundler" && version.as_str().starts_with(">=") {
            numeric_pin(version.as_str()[2..].trim_start()).is_some_and(|(_, n)| n == 3)
        } else if provider.0 == "bundler" && version.as_str().starts_with("~>") {
            let value = strip_prefix(version.as_str());
            numeric_pin(value).is_some() || Version::parse(value).is_ok()
        } else {
            Version::parse(strip_prefix(version.as_str())).is_ok()
                || (cpan_perl && crate::planner::cpan_perl_pin(version.as_str()).is_some())
        };
        if recognized {
            hits.push(hit(file, content, provider, &caps[1], version.range()));
        }
    }
    Ok(hits)
}

// The independently reviewed Perl module profile is a flat file of
// ordinary quoted requires declarations. Existing generic canonical
// extraction remains available for its previous forms.
fn cpan_perl_direct(content: &str) -> bool {
    let quoted = |line: &str, span: Range<usize>| {
        span.start
            .checked_sub(1)
            .and_then(|i| line.as_bytes().get(i))
            .is_some_and(|q| matches!(q, b'\'' | b'"') && line.as_bytes().get(span.end) == Some(q))
    };
    content.lines().all(|line| {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            return true;
        }
        if !line.trim_start().starts_with("requires") {
            return false;
        }
        let Some(caps) = literal::CPAN.captures(line) else {
            return false;
        };
        let Some(name) = caps.get(1) else {
            return false;
        };
        let Some(version) = caps.get(2) else {
            return false;
        };
        name.as_str() != "perl"
            && quoted(line, name.range())
            && quoted(line, version.range())
            && crate::planner::cpan_perl_pin(version.as_str()).is_some()
    })
}

pub(crate) fn cpan_perl_scope(dep: &Dependency, content: &str) -> Result<(), String> {
    if dep.manager != "cpanfile" || dep.datasource != "cpan" || !cpan_perl_direct(content) {
        return Err("expected ordinary quoted CPAN module declarations".into());
    }
    let mut hits = locate(&dep.file, content)?
        .into_iter()
        .filter(|hit| hit.dep == *dep);
    if hits.next().is_none() || hits.next().is_some() {
        return Err("ambiguous CPAN module declaration".into());
    }
    Ok(())
}

pub fn extract(file: &str, content: &str) -> Result<Vec<Dependency>, String> {
    Ok(locate(file, content)?.into_iter().map(|h| h.dep).collect())
}

type Snapshot = std::collections::BTreeMap<String, String>;

/// Only a sibling lock selects Bun. Single-file extraction remains independent
/// of filesystem state. A binary lock marker grants no permission to edit it.
pub(crate) fn bun_scope(file: &str, files: &Snapshot) -> bool {
    let Some(dir) = file.strip_suffix("package.json") else {
        return false;
    };
    if dir.is_empty() {
        return files.contains_key("bun.lock") || files.contains_key("bun.lockb");
    }
    if !dir.ends_with('/') {
        return false;
    }
    let mut path = String::with_capacity(dir.len() + 9);
    path.push_str(dir);
    path.push_str("bun.lock");
    if files.contains_key(&path) {
        return true;
    }
    path.push('b');
    files.contains_key(&path)
}

pub(crate) fn bind_bun(dep: &mut Dependency) {
    if dep.manager == "npm" && dep.datasource == "npm" {
        dep.manager.clear();
        dep.manager.push_str("bun");
    }
}

/// Apply manager selection after extraction, before policy and job partitioning.
pub fn extract_in_snapshot(file: &str, files: &Snapshot) -> Result<Vec<Dependency>, String> {
    let mut deps = extract(file, files.get(file).ok_or("missing manifest")?)?;
    if bun_scope(file, files) {
        deps.iter_mut().for_each(bind_bun);
    }
    Ok(deps)
}

/// Keep the original range operator and replace only the selected literal.
pub fn edit(content: &str, update: &Update) -> Result<String, String> {
    edit_scoped(content, update, false, false)
}

pub(crate) fn gitlab_coerced_scope(dep: &Dependency, content: &str) -> Result<bool, String> {
    if dep.manager != "gitlabci-include" || dep.datasource != "gitlab-tags" {
        return Err("expected repository include".into());
    }
    let rows = text::coerced_gitlab_dependencies(&dep.file, content)?;
    let mut matching = rows.iter().filter(|hit| hit.dep == *dep);
    let hit = matching
        .next()
        .ok_or("expected a literal GitLab include list")?;
    if matching.next().is_some() {
        return Err("ambiguous GitLab include".into());
    }
    Ok(text::gitlab_ref_quoted(content, &hit.span))
}

// Precision fallback is permitted only during reconstruction of a trusted
// selected plan. A standalone provider edit keeps the legacy precision
// restriction and does not imply that a less-specific ref was unavailable.
pub(crate) fn edit_scoped(
    content: &str,
    update: &Update,
    bun: bool,
    reviewed_plan: bool,
) -> Result<String, String> {
    let dep = &update.dep;
    if dep.datasource == "github-runners"
        || (dep.manager == "github-actions"
            && matches!(
                dep.datasource.as_str(),
                "github-tags" | "docker" | "npm" | "github-releases"
            ))
    {
        return edit_workflow(content, update, reviewed_plan);
    }
    let mut hits = locate(&dep.file, content)?;
    if bun {
        hits.iter_mut().for_each(|hit| bind_bun(&mut hit.dep));
    }
    let mut matches = hits.into_iter().filter(|h| h.dep == *dep);
    let found = matches.next().ok_or("stale or unsupported dependency")?;
    if dep.manager == "docker-compose" && dep.datasource == "docker" {
        image_replacement(&dep.current, &update.next)?;
        // A single grouped target can occur in several services. Only
        // validated service declarations are eligible, in source order.
        let mut output = String::with_capacity(content.len());
        let mut offset = 0;
        for hit in std::iter::once(found).chain(matches) {
            output.push_str(&content[offset..hit.span.start]);
            output.push_str(&update.next);
            offset = hit.span.end;
        }
        output.push_str(&content[offset..]);
        return Ok(output);
    }
    if matches.next().is_some() {
        return Err("ambiguous dependency location".into());
    }
    if matches!(dep.manager.as_str(), "mix" | "rebar") && dep.datasource == "hex" {
        let replacement = hex::replacement(&dep.current, &update.next)?;
        let mut output = content.to_owned();
        output.replace_range(found.span, &replacement);
        return Ok(output);
    }
    if matches!(dep.manager.as_str(), "npm" | "bun")
        && dep.datasource == "npm"
        && package_manager::registry_name(&dep.name)
        && let Some(item) = npm_dep_types(&dep.file, content)?.get(&dep.name, &dep.current)
        && package_manager::section(item.section)
    {
        // An explicit top-level tool replacement can change Yarn generations.
        // Source-aware planning never proposes that transition implicitly.
        let replacement = Version::parse(&update.next).map_err(|_| "invalid tool version")?;
        if !replacement.build.is_empty()
            || (item.section == "devEngines.packageManager"
                && package_manager::candidate(&dep.name, &update.next).is_none())
        {
            return Err("unsupported package manager transition".into());
        }
    }
    if matches!(dep.manager.as_str(), "npm" | "bun")
        && (update.next.contains("||") || dep.current.contains("||"))
    {
        let new_arm = update
            .next
            .strip_prefix(&dep.current)
            .and_then(|text| text.strip_prefix(" || "));
        let (operator, _) = peer_floor(&dep.current).ok_or("unsupported peer edit")?;
        if dep.datasource != "npm"
            || !matches!(peer_tail(&update.next), Some((_, _, true)))
            || new_arm.is_none_or(|arm| arm.contains('|') || !arm.starts_with(operator))
            || npm_dep_types(&dep.file, content)?
                .get(&dep.name, &dep.current)
                .is_none_or(|item| item.section != "peerDependencies")
        {
            return Err("unsupported peer edit".into());
        }
        let mut output = content.to_owned();
        output.replace_range(found.span, &update.next);
        return Ok(output);
    }
    if dep.manager == "gitlabci-include" && dep.datasource == "gitlab-tags" {
        // The new structural subset does not alter a standalone provider edit.
        let legacy = Version::parse(dep.current.strip_prefix('v').unwrap_or(&dep.current)).is_ok();
        if reviewed_plan
            && let Ok(quoted) = gitlab_coerced_scope(dep, content)
            && let Some((old, _)) = crate::planner::gitlab_coerced_tag(&dep.current)
            && let Some((new, precision)) = crate::planner::gitlab_coerced_tag(&update.next)
            && new > old
            && (quoted || precision == 3 || update.next.starts_with('v'))
        {
            let mut output = content.to_owned();
            output.replace_range(found.span, &update.next);
            return Ok(output);
        }
        if !legacy {
            return Err("coerced GitLab edit requires an advancing reviewed plan".into());
        }
    }
    if dep.manager == "cpanfile" && dep.datasource == "cpan" {
        let legacy = Version::parse(strip_prefix(&dep.current)).is_ok();
        if reviewed_plan
            && cpan_perl_scope(dep, content).is_ok()
            && let Some((old, _)) = crate::planner::cpan_perl_pin(&dep.current)
            && let Some((new, _)) = crate::planner::cpan_perl_pin(&update.next)
            && new > old
        {
            let mut output = content.to_owned();
            output.replace_range(found.span, &update.next);
            return Ok(output);
        }
        if !legacy {
            return Err("Perl module edit requires an advancing reviewed plan".into());
        }
    }
    let current = if dep.datasource == "docker" {
        dep.current.as_str()
    } else if dep.manager == "bundler" && dep.current.starts_with(">=") {
        dep.current[2..].trim_start()
    } else {
        strip_prefix(&dep.current)
    };
    let prefix = &dep.current[..dep.current.len() - current.len()];
    let next = update.next.strip_prefix(prefix).unwrap_or(&update.next);
    let parsed = if dep.manager == "bundler" && prefix.starts_with(">=") {
        if !update.next.starts_with(prefix) {
            return Err("Ruby lower bound operator changed".into());
        }
        let (value, _) = numeric_pin(next)
            .filter(|(_, n)| *n == 3)
            .ok_or("expected a three-component Ruby lower bound")?;
        value
    } else if dep.datasource == "docker" {
        image_replacement(current, next)?
    } else if reviewed_plan
        && dep.datasource == "maven"
        && matches!(dep.manager.as_str(), "maven" | "gradle")
        && prefix.is_empty()
        && let Some((old, _)) = numeric_pin(current)
        && let Some((new, _)) = numeric_pin(next)
    {
        if new <= old {
            return Err("coordinate edit must advance its numeric tuple".into());
        }
        new
    } else if let Some((_, precision @ (1 | 2))) = numeric_pin(current) {
        let (version, count) = numeric_pin(next).ok_or("expected a numeric tag")?;
        if count != precision || !update.next.starts_with(prefix) {
            return Err("tag prefix or precision changed".into());
        }
        version
    } else {
        Version::parse(next).map_err(|_| "invalid replacement version")?
    };
    if matches!(
        dep.manager.as_str(),
        "gradle-wrapper"
            | "maven-wrapper"
            | "haskell-cabal"
            | "pip_setup"
            | "pip_requirements"
            | "pep621"
            | "setup-cfg"
            | "pip-compile"
            | "pep723"
            | "homeassistant-manifest"
    ) && (!parsed.pre.is_empty() || !parsed.build.is_empty())
    {
        return Err("unsupported nonnumeric version".into());
    }
    if dep.manager == "mise"
        && dep.datasource == "node-version"
        && numeric_pin(current).is_some_and(|(_, precision)| precision == 3)
        && (!parsed.pre.is_empty() || !parsed.build.is_empty())
    {
        return Err("expected a numeric mise node release".into());
    }
    if dep.manager == "terraform"
        && dep.datasource == "github-releases"
        && (!parsed.pre.is_empty()
            || !parsed.build.is_empty()
            || parsed <= Version::parse(current).map_err(|_| "invalid Terraform CLI version")?)
    {
        return Err("expected a newer Terraform CLI release".into());
    }
    if dep.manager == "gomod"
        && dep.datasource == "golang-version"
        && (parsed.major != 1
            || numeric_pin(next).is_none()
            || parsed <= Version::parse(current).map_err(|_| "invalid Go toolchain")?)
    {
        return Err("expected a newer numeric Go toolchain".into());
    }
    let go_module = dep.manager == "gomod" && dep.datasource == "go";
    if go_module || (matches!(dep.manager.as_str(), "gomod" | "ocb") && parsed.major >= 2) {
        let old = Version::parse(current).map_err(|_| "invalid Go version")?;
        if parsed.major >= 2 && old.major != parsed.major {
            return Err("Go major change requires an import migration".into());
        }
        if go_module {
            let path = crate::lockfile::go_sums::PathMajor::parse(&dep.name);
            if !path.accepts(&old) || !path.accepts(&parsed) {
                return Err("Go version does not match the module path".into());
            }
        }
    }
    if dep.manager == "dockerfile" {
        return dockerfile::rewrite(content, &dep.name, &dep.current, prefix, next);
    }
    let mut output = content.to_owned();
    if dep.manager == "maven-wrapper" {
        // The URL contains the same pin in the directory and archive name.
        // The reader verified both. Replace the later occurrence first.
        let start = found.span.end + "/apache-maven-".len();
        let archive = start..start + current.len();
        if content.get(archive.clone()) != Some(current) {
            return Err("inconsistent Maven archive".into());
        }
        output.replace_range(archive, next);
    }
    output.replace_range(found.span.start + prefix.len()..found.span.end, next);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_scope_and_alias() -> Result<(), String> {
        let src = "[package]\nversion='1.2.3'\n[workspace.dependencies]\nfoo={package='bar', version='=1.2.3'}\nlocal={path='../local', version='1.2.3'}\n";
        let deps = extract("Cargo.toml", src)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, "bar");
        let update = Update {
            dep: deps[0].clone(),
            next: "=1.3.0".into(),
        };
        assert_eq!(edit(src, &update)?, src.replace("=1.2.3", "=1.3.0"));
        Ok(())
    }

    #[test]
    fn actions_skip_shell_literals_and_pinned_revisions() -> Result<(), String> {
        let src = "jobs:\n  test:\n    steps:\n      - run: |\n          uses: bad/bad@v1.0.0\n      - uses: actions/checkout@v4.0.0 # pinned\n      - uses: actions/cache@abcdef\n";
        let deps = extract(".github/workflows/test.yml", src)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, "actions/checkout");
        let update = Update {
            dep: deps[0].clone(),
            next: "4.2.0".into(),
        };
        assert_eq!(edit(src, &update)?, src.replace("v4.0.0", "v4.2.0"));
        Ok(())
    }
    #[test]
    fn npm_sections_follow_native_alias_and_version_identity() -> Result<(), String> {
        let body = r#"{
          "dependencies":{"app":"npm:@org/lib@^1.2.3","workspace":"workspace:*"},
          "devDependencies":{"@org/lib":"2.1.0"},
          "peerDependencies":{"@org/peer":"~1.2.0"},
          "optionalDependencies":{"opt":"0.2.1"},
          "packageManager":"yarn@4.1.0",
          "catalog":{"opt":"0.2.1"},
          "ignored":{"dependencies":{"nested":"1.2.3"}}
        }"#;
        let file = "web/package.json";
        let types = npm_dep_types(file, body)?;
        assert_eq!(types.0.len(), 5);
        assert_eq!(
            types
                .get("@org/lib", "^1.2.3")
                .and_then(|item| item.alias.as_deref()),
            Some("app")
        );
        for (name, pin, kind) in [
            ("@org/lib", "^1.2.3", "dependencies"),
            ("@org/lib", "2.1.0", "devDependencies"),
            ("@org/peer", "~1.2.0", "peerDependencies"),
            ("opt", "0.2.1", "optionalDependencies"),
            ("@yarnpkg/cli-dist", "4.1.0", "packageManager"),
        ] {
            assert_eq!(types.get(name, pin).map(|item| item.section), Some(kind));
        }
        for dep in extract(file, body)?
            .into_iter()
            .filter(|dep| dep.manager == "npm")
        {
            assert!(types.get(&dep.name, &dep.current).is_some());
        }
        assert!(npm_dep_types(file, &body.replace("2.1.0", "^1.2.3")).is_err());
        assert!(npm_dep_types("composer.json", "not npm")?.0.is_empty());
        Ok(())
    }

    #[test]
    fn npm_preserves_format_and_ignores_nested_sections() -> Result<(), String> {
        let src = r#"{ "description":"é", "other":{"dependencies":{"a":"1.2.3"}}, "devDependencies":{"@org/a":"^1.2.3", "b":"workspace:*"}} "#;
        let deps = extract("app/package.json", src)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, "@org/a");
        let update = Update {
            dep: deps[0].clone(),
            next: "1.3.0".into(),
        };
        assert_eq!(edit(src, &update)?, src.replace("^1.2.3", "^1.3.0"));
        assert!(edit("{}", &update).is_err());
        assert!(
            extract(
                "package.json",
                r#"{"dependencies":{"a":"1.0.0","a":"2.0.0"}}"#
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn literal_edits_are_local_and_unambiguous() -> Result<(), String> {
        for (file, src) in [
            (
                "Dockerfile",
                "FROM registry.example:5000/a:1.2.3 AS base\r\n",
            ),
            ("Gemfile", "  gem 'rack', '~> 1.2.3' # keep\n"),
        ] {
            let dep = extract(file, src)?.pop().ok_or("missing dependency")?;
            let mut update = Update {
                dep,
                next: "1.4.0".into(),
            };
            assert_eq!(edit(src, &update)?, src.replace("1.2.3", "1.4.0"));
            assert!(edit(&src.repeat(2), &update).is_err());
            update.next = "2.0.0\nextra".into();
            assert!(edit(src, &update).is_err());
        }
        Ok(())
    }
}
