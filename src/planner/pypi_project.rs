//! Bind each supplied PyPI project to one normal exact pin. A yanked
//! file changes upgrade eligibility, not the old registry inventory.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::PypiProject, snapshot::Input};
use std::collections::BTreeMap;
use toml_edit::ImDocument;

const INVALID: &str = "unsupported PyPI project snapshot";
type Pins<'a> = BTreeMap<&'a str, &'a str>;

fn take_requirement(pins: &mut Pins<'_>, line: &str) -> bool {
    line.split_once("==")
        .is_some_and(|(name, current)| pins.remove(name) == Some(current))
}

// The supplied inline-metadata comparison covers one inert script block.
// Do not infer unobserved Python/runtime metadata from the ordinary extractor.
fn plain_script(text: &str, pins: &mut Pins<'_>) -> Option<()> {
    let mut inside = false;
    let mut closed = false;
    let mut content = String::new();
    for line in text.lines() {
        if line == "# /// script" {
            if inside || closed {
                return None;
            }
            inside = true;
        } else if inside && line == "# ///" {
            inside = false;
            closed = true;
        } else if inside {
            let item = line
                .strip_prefix("# ")
                .or_else(|| (line == "#").then_some(""))?;
            content.push_str(item);
            content.push('\n');
        } else if (!line.is_empty() && !line.starts_with('#')) || line.starts_with("# ///") {
            return None;
        }
    }
    if !closed || inside {
        return None;
    }
    let doc = ImDocument::parse(content.as_str()).ok()?;
    if doc.as_table().len() != 1 {
        return None;
    }
    let deps = doc.get("dependencies")?.as_array()?;
    for value in deps {
        if !take_requirement(pins, value.as_str()?) {
            return None;
        }
    }
    pins.is_empty().then_some(())
}

// Check the whole physical manifest, not only the rows the ordinary
// extractor recognized. Each plain declaration consumes one owner.
fn plain_owner(files: &BTreeMap<String, String>, deps: &[&Dependency]) -> Option<&'static str> {
    let first = deps.first()?;
    let text = files.get(&first.file)?;
    let file = first.file.rsplit('/').next()?;
    let mut pins = Pins::new();
    for dep in deps {
        if dep.file != first.file
            || dep.manager != first.manager
            || pins.insert(&dep.name, &dep.current).is_some()
        {
            return None;
        }
    }
    // Preserve the original single-pin textual uniqueness check. A pair
    // has independent owner identities, not necessarily different values.
    if deps.len() == 1 && text.matches(&format!("=={}", first.current)).count() != 1 {
        return None;
    }
    if first.manager == "pip_requirements" && file == "requirements.txt" {
        let plain = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .all(|line| take_requirement(&mut pins, line));
        return (plain && pins.is_empty()).then_some("pip_requirements");
    }
    if first.manager == "homeassistant-manifest"
        && (first.file == "manifest.json"
            || first
                .file
                .strip_prefix("custom_components/")
                .and_then(|p| p.strip_suffix("/manifest.json"))
                .is_some_and(|component| !component.is_empty() && !component.contains('/')))
    {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        let table = value.as_object()?;
        if table.len() != 3
            || table.get("domain")?.as_str()?.is_empty()
            || table.get("name")?.as_str()?.is_empty()
        {
            return None;
        }
        // The fixed source exercise used canonical JSON text; do not
        // silently reinterpret duplicate keys, escaped pins, or other syntax.
        let canonical = serde_json::to_string_pretty(&value).ok()?;
        if text.as_str() != canonical.as_str()
            && text.strip_suffix('\n') != Some(canonical.as_str())
        {
            return None;
        }
        for requirement in table.get("requirements")?.as_array()? {
            if !take_requirement(&mut pins, requirement.as_str()?) {
                return None;
            }
        }
        return pins.is_empty().then_some("homeassistant-manifest");
    }
    if first.manager == "setup-cfg" && first.file == "setup.cfg" {
        let mut lines = text.lines();
        if lines.next()? != "[options]" || lines.next()? != "install_requires =" {
            return None;
        }
        for line in lines {
            if !take_requirement(&mut pins, line.strip_prefix("    ")?) {
                return None;
            }
        }
        return pins.is_empty().then_some("setup-cfg");
    }
    if first.manager == "pep723" && file.ends_with(".py") && first.file == file {
        if files.contains_key(&format!("{file}.lock")) {
            return None;
        }
        plain_script(text, &mut pins)?;
        return Some("pep723");
    }
    let doc = ImDocument::parse(text).ok()?;
    if doc.as_table().len() != 1 {
        return None;
    }
    match (first.manager.as_str(), file) {
        ("pipenv", "Pipfile") => {
            let packages = doc.get("packages")?.as_table()?;
            for (name, value) in packages {
                if pins.remove(name)? != value.as_str()?.strip_prefix("==")? {
                    return None;
                }
            }
            pins.is_empty().then_some("pipenv")
        }
        ("poetry", "pyproject.toml") if first.file == "pyproject.toml" => {
            if files.keys().any(|path| {
                matches!(
                    path.rsplit('/').next(),
                    Some("poetry.toml" | "pyproject.lock")
                )
            }) {
                return None;
            }
            let tool = doc.get("tool")?.as_table()?;
            if tool.len() != 1 {
                return None;
            }
            let poetry = tool.get("poetry")?.as_table()?;
            if poetry.len() != 1 {
                return None;
            }
            let dependencies = poetry.get("dependencies")?.as_table()?;
            for (name, value) in dependencies {
                if pins.remove(name)? != value.as_str()?.strip_prefix("==")? {
                    return None;
                }
            }
            pins.is_empty().then_some("poetry")
        }
        ("pep621", "pyproject.toml") => {
            let project = doc.get("project")?.as_table()?;
            if !project
                .iter()
                .all(|(k, v)| k == "dependencies" || (k == "name" && v.is_str()))
            {
                return None;
            }
            let list = project.get("dependencies")?.as_array()?;
            for value in list {
                if !take_requirement(&mut pins, value.as_str()?) {
                    return None;
                }
            }
            pins.is_empty().then_some("pep621")
        }
        _ => None,
    }
}

fn release_dates(
    dep: &Dependency,
    project: PypiProject,
    now: u64,
) -> Result<BTreeMap<String, u64>, &'static str> {
    let catalog = project.catalog(&dep.name, now)?;
    let current_deprecated = catalog.get(&dep.current).ok_or(INVALID)?.deprecated;
    let mut dates = BTreeMap::new();
    for (version, release) in catalog {
        // These exact-pin managers share the same ordering only within the
        // reviewed family of canonical numeric triples.
        if Versioning::Pep440.current(&version).is_none() {
            return Err(INVALID);
        }
        // A deprecated current lifts the source's default deprecation
        // filter for this project only, never for a sibling.
        if current_deprecated || !release.deprecated {
            dates.insert(version, release.published);
        }
    }
    Ok(dates)
}

impl PreparedPlan {
    pub(super) fn bind_pypi_project(
        &mut self,
        mut projects: BTreeMap<String, PypiProject>,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        if !matches!(projects.len(), 1 | 2)
            || !matches!(self.cfg.versioning, Versioning::Semver | Versioning::Pep440)
            || self
                .cfg
                .package_rules
                .iter()
                .any(|r| r.uses_source() || r.versioning.is_some())
            || input.files.keys().any(|path| {
                matches!(
                    path.rsplit('/').next(),
                    Some("Pipfile.lock" | "poetry.lock" | "pdm.lock" | "uv.lock" | "pylock.toml")
                )
            })
        {
            return Err(INVALID);
        }
        let python: Vec<_> = deps
            .iter()
            .filter(|d| d.datasource == "pypi")
            .take(projects.len() + 1)
            .collect();
        if projects.len() != python.len() {
            return Err(INVALID);
        }
        let manager = plain_owner(&input.files, &python).ok_or(INVALID)?;
        if manager == "pep723"
            && !self
                .cfg
                .enabled_managers
                .as_ref()
                .is_some_and(|managers| managers.iter().any(|name| name == "pep723"))
        {
            return Err(INVALID);
        }
        if deps.iter().filter(|d| d.manager == manager).count() != python.len() {
            return Err(INVALID);
        }
        let clock = input.time.as_mut().ok_or(INVALID)?;
        let mut validated = Vec::with_capacity(python.len());
        for dep in python {
            let key = format!("pypi:{}", dep.name);
            let project = projects.remove(&key).ok_or(INVALID)?;
            if input.releases.contains_key(&key)
                || clock.published.contains_key(&key)
                || input
                    .sources
                    .as_ref()
                    .is_some_and(|sources| sources.contains_key(&key))
            {
                return Err(INVALID);
            }
            validated.push((key, release_dates(dep, project, clock.now)?));
        }
        for (key, dates) in validated {
            input
                .releases
                .insert(key.clone(), dates.keys().cloned().collect());
            clock.published.insert(key, dates);
        }
        // The complete manager scope is covered. Root, manager and
        // narrower explicit buffers (including zero) still win.
        if self.cfg.minimum_release_age_buffer.is_none() {
            self.cfg
                .managers
                .entry(manager)
                .or_default()
                .minimum_release_age_buffer
                .get_or_insert(Age(30 * 60));
        }
        Ok(())
    }
}
