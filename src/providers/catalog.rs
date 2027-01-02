//! Named TOML tables with original byte ranges. No interpolation or workspace resolution.
use super::{Hit, hit, strip_prefix};
use regex::Regex;
use semver::Version;
use std::{ops::Range, sync::LazyLock};
use toml_edit::{ImDocument, Item, Table};

static REQUIREMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9][A-Za-z0-9_.-]*)(?:\[[A-Za-z0-9_, .-]+\])?\s*==\s*([0-9]+\.[0-9]+\.[0-9]+)\s*(?:;.*)?$").expect("PEP 508 pin")
});

fn pep(content: &str, item: &Item, mut visit: impl FnMut(&str, Range<usize>)) {
    let Some(requirements) = item.as_array() else {
        return;
    };
    for requirement in requirements.iter() {
        let (Some(value), Some(span)) = (requirement.as_str(), requirement.span()) else {
            continue;
        };
        if span.len() != value.len() + 2 || content.get(span.start + 1..span.end - 1) != Some(value)
        {
            continue;
        }
        let Some(caps) = REQUIREMENT.captures(value) else {
            continue;
        };
        let Some(version) = caps.get(2) else {
            continue;
        };
        if Version::parse(version.as_str()).is_err() {
            continue;
        }
        let base = span.start + 1;
        visit(&caps[1], base + version.start()..base + version.end());
    }
}

fn requirement_tables(
    content: &str,
    table: &Item,
    manager: &str,
    mut visit: impl FnMut(&str, Range<usize>, bool),
) {
    let Some(table) = table.as_table_like() else {
        return;
    };
    for (name, spec) in table.iter() {
        if name.eq_ignore_ascii_case("python") {
            continue;
        }
        let value = if let Some(fields) = spec.as_table_like() {
            if ["path", "git", "url", "source", "index", "hashes", "file"]
                .iter()
                .any(|field| fields.contains_key(field))
            {
                continue;
            }
            let Some(v) = fields.get("version") else {
                continue;
            };
            v
        } else {
            spec
        };
        let (Some(literal), Some(span)) = (value.as_str(), value.span()) else {
            continue;
        };
        if span.len() != literal.len() + 2
            || content.get(span.start + 1..span.end - 1) != Some(literal)
        {
            continue;
        }
        let pin = literal.strip_prefix("==").unwrap_or(literal);
        if manager == "pipenv" && !literal.starts_with("==") {
            continue;
        }
        if Version::parse(strip_prefix(pin)).is_ok() {
            let end = span.end - 1;
            let optional = spec.get("optional").and_then(Item::as_bool) == Some(true);
            visit(name, end - pin.len()..end, optional);
        }
    }
}

// Recover the actual key from the manifest instead of retaining the TOML
// tree. Decoded escapes and npm-only tool sections are outside this grammar.
fn poetry_group<'a>(key: &toml_edit::Key, content: &'a str) -> Option<&'a str> {
    let raw = content.get(key.span()?)?;
    let name = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(raw);
    if name != key.get()
        || name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        || super::package_manager::section(name)
    {
        return None;
    }
    Some(name)
}

fn python<'a>(
    file: &str,
    content: &'a str,
    root: &Table,
    mut visit: impl FnMut(&'static str, Option<&'a str>, &str, Range<usize>),
) {
    if file.rsplit('/').next() == Some("Pipfile") {
        for section in ["packages", "dev-packages"] {
            if let Some(item) = root.get(section) {
                requirement_tables(content, item, "pipenv", |name, span, _| {
                    visit("pipenv", Some(section), name, span)
                });
            }
        }
        return;
    }
    if let Some(project) = root.get("project") {
        if let Some(deps) = project.get("dependencies") {
            pep(content, deps, |name, span| {
                visit("pep621", Some("project.dependencies"), name, span)
            });
        }
        if let Some(groups) = project
            .get("optional-dependencies")
            .and_then(Item::as_table_like)
        {
            for (_, deps) in groups.iter() {
                pep(content, deps, |name, span| {
                    visit("pep621", Some("project.optional-dependencies"), name, span)
                });
            }
        }
    }
    if let Some(groups) = root.get("dependency-groups").and_then(Item::as_table_like) {
        for (_, deps) in groups.iter() {
            pep(content, deps, |name, span| {
                visit("pep621", Some("dependency-groups"), name, span)
            });
        }
    }
    if let Some(poetry) = root.get("tool").and_then(|tool| tool.get("poetry")) {
        for section in ["dependencies", "dev-dependencies"] {
            if let Some(deps) = poetry.get(section) {
                requirement_tables(content, deps, "poetry", |name, span, optional| {
                    let kind = if optional && section == "dependencies" {
                        "extras"
                    } else {
                        section
                    };
                    visit("poetry", Some(kind), name, span)
                });
            }
        }
        if let Some(groups) = poetry.get("group").and_then(Item::as_table_like) {
            for (label, group) in groups.iter() {
                if let Some(deps) = group.get("dependencies") {
                    let kind = groups.key(label).and_then(|key| poetry_group(key, content));
                    requirement_tables(content, deps, "poetry", |name, span, _| {
                        visit("poetry", kind, name, span)
                    });
                }
            }
        }
    }
}

pub(super) fn python_declarations<'a>(
    dep: &crate::Dependency,
    content: &'a str,
) -> Result<Vec<super::declaration_index::Occurrence<'a>>, String> {
    let doc = ImDocument::parse(content).map_err(|_| "invalid TOML manifest")?;
    let root = doc.as_table();
    let tool = root.get("tool");
    let poetry = tool.and_then(|t| t.get("poetry"));
    let unsupported = match dep.manager.as_str() {
        "pipenv" => root.contains_key("source"),
        "poetry" => {
            poetry.is_none_or(|p| p.get("source").is_some())
                || root.contains_key("project")
                || root.contains_key("dependency-groups")
        }
        "pep621" => {
            poetry.is_some()
                || tool.is_some_and(|t| ["uv", "pdm", "hatch"].iter().any(|k| t.get(k).is_some()))
        }
        _ => true,
    };
    if unsupported {
        return Err("unsupported Python dependency context".into());
    }
    let mut items = Vec::new();
    python(&dep.file, content, root, |_, kind, name, span| {
        items.push(super::declaration_index::Occurrence {
            source: "pypi",
            name: name.to_owned(),
            current: &content[span],
            kind,
            alias: None,
            promoted: false,
        });
    });
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}

fn gradle(file: &str, content: &str, root: &Table, hits: &mut Vec<Hit>) {
    let Some(libs) = root.get("libraries").and_then(Item::as_table_like) else {
        return;
    };
    // A catalog alias may be shared by many libraries or plugins. Updating
    // one declaration must never silently change another consumer.
    let mut aliases = std::collections::BTreeMap::new();
    let normalized = |name: &str| name.replace(['-', '_'], ".");
    if let Some(versions) = root.get("versions").and_then(Item::as_table_like) {
        for (key, value) in versions.iter() {
            aliases
                .entry(normalized(key))
                .and_modify(|slot| *slot = None)
                .or_insert(Some((value, 0usize)));
        }
        for section in ["libraries", "plugins"] {
            if let Some(table) = root.get(section).and_then(Item::as_table_like) {
                for (_, item) in table.iter() {
                    if let Some(reference) = item
                        .get("version")
                        .and_then(|v| v.get("ref"))
                        .and_then(Item::as_str)
                        && let Some(Some((_, count))) = aliases.get_mut(&normalized(reference))
                    {
                        *count += 1;
                    }
                }
            }
        }
    }
    for (_, lib) in libs.iter() {
        let (module, span) = if let Some(value) = lib.as_str() {
            let Some((module, _)) = value.rsplit_once(':') else {
                continue;
            };
            let Some(span) = lib.span() else {
                continue;
            };
            if span.len() != value.len() + 2
                || content.get(span.start + 1..span.end - 1) != Some(value)
            {
                continue;
            }
            (
                module.to_string(),
                span.start + 2 + module.len()..span.end - 1,
            )
        } else {
            let module = if let Some(name) = lib.get("module").and_then(Item::as_str) {
                name.to_owned()
            } else if let (Some(group), Some(name)) = (
                lib.get("group").and_then(Item::as_str),
                lib.get("name").and_then(Item::as_str),
            ) {
                format!("{group}:{name}")
            } else {
                continue;
            };
            let Some(version) = lib.get("version") else {
                continue;
            };
            let version = if let Some(pointer) = version.as_table_like() {
                let Some(key) = pointer.get("ref").and_then(Item::as_str) else {
                    continue;
                };
                let Some(Some((literal, 1))) = aliases.get(&normalized(key)) else {
                    continue;
                };
                if pointer.len() != 1 {
                    continue;
                }
                *literal
            } else {
                version
            };
            let (Some(literal), Some(span)) = (version.as_str(), version.span()) else {
                continue;
            };
            if span.len() != literal.len() + 2
                || content.get(span.start + 1..span.end - 1) != Some(literal)
            {
                continue;
            }
            (module, span.start + 1..span.end - 1)
        };
        if module.split(':').count() == 2
            && module.split(':').all(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            })
            && (Version::parse(&content[span.clone()]).is_ok()
                || super::numeric_pin(&content[span.clone()]).is_some())
        {
            hits.push(hit(file, content, ("gradle", "maven"), &module, span));
        }
    }
}

pub(super) fn parse(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let doc = ImDocument::parse(content).map_err(|_| "invalid TOML manifest")?;
    let mut hits = Vec::new();
    if file.ends_with(".versions.toml") {
        gradle(file, content, doc.as_table(), &mut hits);
    } else {
        python(file, content, doc.as_table(), |manager, _, name, span| {
            hits.push(hit(file, content, (manager, "pypi"), name, span))
        });
    }
    Ok(hits)
}

pub(super) fn package_table(file: &str, content: &str, is_pixi: bool) -> Result<Vec<Hit>, String> {
    let doc = ImDocument::parse(content).map_err(|_| "invalid TOML package manifest")?;
    let provider = if is_pixi {
        ("pixi", "conda")
    } else {
        ("gleam", "hex")
    };
    let sections: &[&str] = if is_pixi {
        &["dependencies", "host-dependencies", "build-dependencies"]
    } else {
        &["dependencies", "dev-dependencies"]
    };
    let mut hits = Vec::new();
    for section in sections {
        let Some(table) = doc.as_table().get(section).and_then(Item::as_table_like) else {
            continue;
        };
        for (name, item) in table.iter() {
            let (Some(value), Some(span)) = (item.as_str(), item.span()) else {
                continue;
            };
            if span.len() != value.len() + 2
                || content.get(span.start + 1..span.end - 1) != Some(value)
            {
                continue;
            }
            let pin = if is_pixi {
                value.strip_prefix("==").unwrap_or(value)
            } else {
                value
            };
            if Version::parse(pin).is_ok() {
                let end = span.end - 1;
                hits.push(hit(file, content, provider, name, end - pin.len()..end));
            }
        }
    }
    Ok(hits)
}

pub(super) fn julia_requires_review(content: &str) -> bool {
    ImDocument::parse(content).map_or(true, |doc| {
        doc.as_table().contains_key("workspace") || doc.as_table().contains_key("manifest")
    })
}

pub(super) fn julia(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let doc = ImDocument::parse(content).map_err(|_| "invalid Julia project")?;
    let root = doc.as_table();
    if root.contains_key("workspace") || root.contains_key("manifest") {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    if let Some(compat) = root.get("compat").and_then(Item::as_table_like) {
        for (key, item) in compat.iter() {
            let (source, package) = if key == "julia" {
                ("julia", "julia")
            } else {
                if root
                    .get("deps")
                    .and_then(|d| d.get(key))
                    .and_then(Item::as_str)
                    .is_none()
                    || root.get("sources").and_then(|d| d.get(key)).is_some()
                {
                    continue;
                }
                ("julia-general-metadata", key)
            };
            if let (Some(value), Some(span)) = (item.as_str(), item.span())
                && Version::parse(value.strip_prefix('=').unwrap_or(value)).is_ok()
                && span.len() == value.len() + 2
                && content.get(span.start + 1..span.end - 1) == Some(value)
            {
                hits.push(hit(
                    file,
                    content,
                    ("julia", source),
                    package,
                    span.start + 1..span.end - 1,
                ));
            }
        }
    }
    Ok(hits)
}

/// Replace the Python comment marker with a space so TOML spans remain
/// byte-for-byte aligned. Only one explicitly delimited script block is safe.
pub(super) fn script(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut base = None;
    let mut closed = false;
    let mut block = String::new();
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        offset += line.len();
        if line.trim_end() == "# /// script" {
            if base.replace(offset).is_some() {
                return Err("duplicate script metadata".into());
            }
        } else if base.is_some() && !closed {
            if line.trim_end() == "# ///" {
                closed = true;
                continue;
            }
            let code = line.strip_prefix('#').ok_or("invalid script metadata")?;
            if !code.starts_with(' ') && !code.trim().is_empty() {
                return Err("invalid script comment".into());
            }
            block.push(' ');
            block.push_str(code);
        }
    }
    let Some(base) = base else {
        return Ok(Vec::new());
    };
    if !closed {
        return Err("unterminated script metadata".into());
    }
    let doc = ImDocument::parse(block.as_str()).map_err(|_| "invalid script TOML")?;
    let mut hits = Vec::new();
    if let Some(item) = doc.as_table().get("dependencies") {
        pep(&block, item, |name, span| {
            hits.push(hit(
                file,
                content,
                ("pep723", "pypi"),
                name,
                span.start + base..span.end + base,
            ));
        });
    }
    Ok(hits)
}

// Parse the complete measured Home Assistant plain exact dependency
// profile while preserving the source bytes for the existing locator.
// The observed inert metadata fields remain non-executable strings or
// string lists; all other fields stay outside this supplied profile.
pub(crate) fn assistant_plain_requirements(content: &str) -> Option<Vec<String>> {
    let data = serde_json::from_str::<crate::unique_json::Unique<false>>(content)
        .ok()?
        .0;
    let table = data.as_object()?;
    if table.get("domain")?.as_str()?.is_empty()
        || table.get("name")?.as_str()?.is_empty()
        || !table.iter().all(|(key, value)| match key.as_str() {
            "domain" | "name" | "version" | "documentation" => value.is_string(),
            "requirements" | "dependencies" | "codeowners" => value
                .as_array()
                .is_some_and(|items| items.iter().all(serde_json::Value::is_string)),
            _ => false,
        })
    {
        return None;
    }
    let items = table.get("requirements")?.as_array()?;
    if items.is_empty() {
        return None;
    }
    let mut pins = Vec::with_capacity(items.len());
    for item in items {
        let value = item.as_str()?;
        let captures = REQUIREMENT.captures(value)?;
        if value != format!("{}=={}", &captures[1], &captures[2])
            || Version::parse(&captures[2]).is_err()
        {
            return None;
        }
        pins.push(value.to_owned());
    }
    Some(pins)
}

pub(super) fn root_assistant_manifest(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let Some(items) = assistant_plain_requirements(content) else {
        return Ok(Vec::new());
    };
    let hits = assistant_manifest(file, content)?;
    if hits.len() != items.len() {
        return Ok(Vec::new());
    }
    Ok(hits)
}

pub(super) fn assistant_manifest(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let data: serde_json::Value =
        serde_json::from_str(content).map_err(|_| "invalid integration manifest")?;
    let Some(items) = data
        .get("requirements")
        .and_then(serde_json::Value::as_array)
    else {
        return Ok(Vec::new());
    };
    let mut tokens = super::JSON_TOKEN.find_iter(content).peekable();
    let mut depth = 0;
    let mut active = false;
    let mut found = false;
    let mut index = 0;
    let mut hits = Vec::new();
    while let Some(token) = tokens.next() {
        match token.as_str() {
            "{" | "[" => depth += 1,
            "}" | "]" => {
                depth -= 1;
                if depth == 1 {
                    active = false;
                }
            }
            text if depth == 1 && tokens.peek().is_some_and(|v| v.as_str() == ":") => {
                let key: String = serde_json::from_str(text).map_err(|_| "invalid manifest key")?;
                active = key == "requirements";
                if active && found {
                    return Err("duplicate requirements".into());
                }
                found |= active;
            }
            text if depth == 2 && active && text.starts_with('"') => {
                let expected = items
                    .get(index)
                    .and_then(serde_json::Value::as_str)
                    .ok_or("invalid requirement")?;
                index += 1;
                if &text[1..text.len() - 1] != expected {
                    continue;
                }
                if let Some(caps) = REQUIREMENT.captures(expected)
                    && let Some(pin) = caps.get(2)
                    && Version::parse(pin.as_str()).is_ok()
                {
                    let base = token.start() + 1;
                    hits.push(hit(
                        file,
                        content,
                        ("homeassistant-manifest", "pypi"),
                        &caps[1],
                        base + pin.start()..base + pin.end(),
                    ));
                }
            }
            _ => {}
        }
    }
    if index != items.len() {
        return Err("invalid requirements array".into());
    }
    Ok(hits)
}

/// Recognize complete, literal dependency lists only. Avoid updating any
/// entry if a list also contains computed values or spread expressions.
pub(super) fn setup_py(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut pending = Vec::new();
    let mut active = false;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line.trim_end();
        let code = raw.trim_start();
        let base = offset + raw.len() - code.len();
        offset += line.len();
        if code.is_empty() || code.starts_with('#') {
            continue;
        }
        if !active {
            active = code.split_once('=').is_some_and(|(key, value)| {
                matches!(
                    key.trim(),
                    "install_requires" | "tests_require" | "setup_requires"
                ) && value.trim() == "["
            });
            continue;
        }
        if matches!(code, "]" | "],") {
            active = false;
            hits.append(&mut pending);
            continue;
        }
        let value = code.strip_suffix(',').unwrap_or(code).trim_end();
        if let Some((value, 1)) = super::text::scalar(value)
            && !value.contains(['\\', '\'', '"'])
            && let Some(caps) = REQUIREMENT.captures(value)
            && let Some(pin) = caps.get(2)
            && Version::parse(pin.as_str()).is_ok()
        {
            pending.push(hit(
                file,
                content,
                ("pip_setup", "pypi"),
                &caps[1],
                base + 1 + pin.start()..base + 1 + pin.end(),
            ));
        } else {
            active = false;
            pending.clear();
        }
    }
    hits
}
