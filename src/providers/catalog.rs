//! Named TOML tables with original byte ranges. No interpolation or workspace resolution.
use super::{Hit, hit, strip_prefix};
use regex::Regex;
use semver::Version;
use std::sync::LazyLock;
use toml_edit::{ImDocument, Item, Table};

static REQUIREMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9][A-Za-z0-9_.-]*)(?:\[[A-Za-z0-9_, .-]+\])?\s*==\s*([0-9]+\.[0-9]+\.[0-9]+)\s*(?:;.*)?$").expect("PEP 508 pin")
});

fn pep(file: &str, content: &str, item: &Item, hits: &mut Vec<Hit>) {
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
        hits.push(hit(
            file,
            content,
            ("pep621", "pypi"),
            &caps[1],
            base + version.start()..base + version.end(),
        ));
    }
}

fn requirement_tables(file: &str, content: &str, table: &Item, manager: &str, hits: &mut Vec<Hit>) {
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
            hits.push(hit(
                file,
                content,
                (manager, "pypi"),
                name,
                end - pin.len()..end,
            ));
        }
    }
}

fn python(file: &str, content: &str, root: &Table, hits: &mut Vec<Hit>) {
    if file.rsplit('/').next() == Some("Pipfile") {
        for section in ["packages", "dev-packages"] {
            if let Some(item) = root.get(section) {
                requirement_tables(file, content, item, "pipenv", hits);
            }
        }
        return;
    }
    if let Some(project) = root.get("project") {
        if let Some(deps) = project.get("dependencies") {
            pep(file, content, deps, hits);
        }
        if let Some(groups) = project
            .get("optional-dependencies")
            .and_then(Item::as_table_like)
        {
            for (_, deps) in groups.iter() {
                pep(file, content, deps, hits);
            }
        }
    }
    if let Some(groups) = root.get("dependency-groups").and_then(Item::as_table_like) {
        for (_, deps) in groups.iter() {
            pep(file, content, deps, hits);
        }
    }
    if let Some(poetry) = root.get("tool").and_then(|tool| tool.get("poetry")) {
        for section in ["dependencies", "dev-dependencies"] {
            if let Some(deps) = poetry.get(section) {
                requirement_tables(file, content, deps, "poetry", hits);
            }
        }
        if let Some(groups) = poetry.get("group").and_then(Item::as_table_like) {
            for (_, group) in groups.iter() {
                if let Some(deps) = group.get("dependencies") {
                    requirement_tables(file, content, deps, "poetry", hits);
                }
            }
        }
    }
}

fn gradle(file: &str, content: &str, root: &Table, hits: &mut Vec<Hit>) {
    let Some(libs) = root.get("libraries").and_then(Item::as_table_like) else {
        return;
    };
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
            && Version::parse(&content[span.clone()]).is_ok()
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
        python(file, content, doc.as_table(), &mut hits);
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

pub(super) fn julia(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let doc = ImDocument::parse(content).map_err(|_| "invalid Julia project")?;
    let root = doc.as_table();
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
