//! Selected hosted repository and OCI references. Only named, literal sources
//! and explicit versions are eligible. No URL is fetched by a reader.
use super::{Hit, JSON_TOKEN, hit};
use regex::Regex;
use semver::Version;
use serde_json::Value;
use std::sync::LazyLock;

static REPO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+$").expect("GitHub owner/repository")
});
fn github(url: &str) -> Option<&str> {
    let name = url.strip_prefix("https://github.com/")?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    REPO.is_match(name).then_some(name)
}

fn tag(raw: &str) -> bool {
    Version::parse(raw.strip_prefix('v').unwrap_or(raw)).is_ok()
}

/// Validate the array first, then align each literal token to its entry.
/// Only top-level extends or dependencies are considered.
pub(super) fn json(file: &str, content: &str, presets: bool) -> Result<Vec<Hit>, String> {
    let (field, manager) = if presets {
        ("extends", "renovate-config")
    } else {
        ("dependencies", "jsonnet-bundler")
    };
    let data: Value = serde_json::from_str(content).map_err(|_| "invalid source JSON")?;
    let Some(items) = data.get(field).and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut depth = 0;
    let mut active = false;
    let mut found = false;
    let mut index = 0;
    let mut version_seen = false;
    let mut hits = Vec::new();
    let mut tokens = JSON_TOKEN.find_iter(content).peekable();
    while let Some(token) = tokens.next() {
        let raw = token.as_str();
        let key = tokens.peek().is_some_and(|t| t.as_str() == ":");
        match raw {
            "{" | "[" => depth += 1,
            "}" | "]" => {
                depth -= 1;
                if depth == 1 {
                    active = false;
                }
            }
            "," if active && depth == 2 => {
                index += 1;
                version_seen = false;
            }
            _ if depth == 1 && key => {
                let name: String = serde_json::from_str(raw).map_err(|_| "invalid source key")?;
                active = name == field;
                if active && found {
                    return Err("duplicate source list".into());
                }
                found |= active;
            }
            _ if active && depth == 2 && presets && raw.starts_with('"') => {
                let value = &raw[1..raw.len() - 1];
                if let Some((name, version)) = value
                    .strip_prefix("github>")
                    .and_then(|v| v.split_once('#'))
                    && REPO.is_match(name)
                    && tag(version)
                {
                    let end = token.end() - 1;
                    hits.push(hit(
                        file,
                        content,
                        (manager, "github-tags"),
                        name,
                        end - version.len()..end,
                    ));
                }
            }
            _ if active && !presets && depth == 3 && key && raw == r#""version""# => {
                if version_seen {
                    return Err("duplicate dependency version".into());
                }
                version_seen = true;
                tokens.next();
                let Some(literal) = tokens.peek().filter(|t| t.as_str().starts_with('"')) else {
                    continue;
                };
                let span = literal.start() + 1..literal.end() - 1;
                if let Some(item) = items.get(index)
                    && let Some(name) = item
                        .pointer("/source/git/remote")
                        .and_then(Value::as_str)
                        .and_then(github)
                    && item.get("version").and_then(Value::as_str) == Some(&content[span.clone()])
                    && tag(&content[span.clone()])
                {
                    hits.push(hit(file, content, (manager, "github-tags"), name, span));
                }
            }
            _ => {}
        }
    }
    Ok(hits)
}

pub(super) fn buildpacks(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let doc = toml_edit::ImDocument::parse(content).map_err(|_| "invalid project TOML")?;
    let mut hits = Vec::new();
    if let Some(entries) = doc
        .as_table()
        .get("io")
        .and_then(|item| item.get("buildpacks"))
        .and_then(|item| item.get("group"))
        .and_then(toml_edit::Item::as_array_of_tables)
    {
        for entry in entries.iter() {
            if !entry.contains_key("uri")
                && let Some(id) = entry.get("id").and_then(toml_edit::Item::as_str)
                && REPO.is_match(id)
                && let Some(version) = entry.get("version")
                && let (Some(value), Some(span)) = (version.as_str(), version.span())
                && span.len() == value.len() + 2
                && content.get(span.start + 1..span.end - 1) == Some(value)
                && Version::parse(value).is_ok()
            {
                hits.push(hit(
                    file,
                    content,
                    ("buildpacks", "buildpacks-registry"),
                    id,
                    span.start + 1..span.end - 1,
                ));
            }
            if let Some(uri) = entry.get("uri")
                && !entry.contains_key("version")
                && !entry.contains_key("id")
                && let (Some(text), Some(span)) = (uri.as_str(), uri.span())
                && span.len() == text.len() + 2
                && content.get(span.start + 1..span.end - 1) == Some(text)
                && let Some(image) = text.strip_prefix("docker://")
                && let Some(caps) = super::text::COMPOSE_IMAGE.captures(image)
                && super::runtime_pin(&caps[2])
            {
                let end = span.end - 1;
                hits.push(hit(
                    file,
                    content,
                    ("buildpacks", "docker"),
                    &caps[1],
                    end - caps[2].len()..end,
                ));
            }
        }
    }
    Ok(hits)
}

static PLUGIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^- ([a-z0-9_-]+)#(v?[0-9]+\.[0-9]+\.[0-9]+):[ \t]*(?:#[^\n]*)?$")
        .expect("Buildkite plugin reference")
});
pub(super) fn buildkite(file: &str, content: &str) -> Vec<Hit> {
    let mut active = None;
    let mut start = 0;
    let mut hits = Vec::new();
    for line in content.split_inclusive('\n') {
        let raw = line.trim_end();
        let code = raw.trim_start();
        let indent = raw.len() - code.len();
        let base = start + indent;
        start += line.len();
        if code.is_empty() || code.starts_with('#') {
            continue;
        }
        if code == "plugins:" || code == "- plugins:" {
            active = Some(indent);
            continue;
        }
        if active.is_some_and(|d| indent <= d) {
            active = None;
        }
        if active.is_some()
            && let Some(caps) = PLUGIN.captures(code)
            && let Some(pin) = caps.get(2)
            && tag(pin.as_str())
        {
            let name = format!("buildkite-plugins/{}-buildkite-plugin", &caps[1]);
            hits.push(hit(
                file,
                content,
                ("buildkite", "github-tags"),
                &name,
                base + pin.start()..base + pin.end(),
            ));
        }
    }
    hits
}

pub(super) fn xcodegen(file: &str, content: &str) -> Vec<Hit> {
    let mut active = false;
    let mut depth = None;
    let mut url = None;
    let mut offset = 0;
    let mut hits = Vec::new();
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let code = raw.trim_start();
        let indent = raw.len() - code.len();
        let end = offset + raw.len();
        offset += line.len();
        if code.is_empty() {
            continue;
        }
        if indent == 0 {
            active = code == "packages:";
            depth = None;
            url = None;
            continue;
        }
        if !active {
            continue;
        }
        if indent == *depth.get_or_insert(indent) {
            url = None;
            continue;
        }
        let Some((key, raw_value)) = code.split_once(':') else {
            continue;
        };
        let Some((value, quote)) = super::text::scalar(raw_value.trim_start()) else {
            continue;
        };
        if key == "url" {
            url = github(value).map(|name| (name, indent));
        } else if matches!(key, "from" | "exactVersion")
            && let Some((name, level)) = url.take()
            && level == indent
            && tag(value)
        {
            let end = end - quote;
            hits.push(hit(
                file,
                content,
                ("xcodegen", "github-tags"),
                name,
                end - value.len()..end,
            ));
        }
    }
    hits
}

static MAVEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^"([a-zA-Z0-9_.-]+:[a-zA-Z0-9_.-]+):([0-9][0-9A-Za-z.+-]*)"$"#)
        .expect("Maven coordinate")
});

pub(super) fn smithy(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let data: Value = serde_json::from_str(content).map_err(|_| "invalid Smithy manifest")?;
    let Some(items) = data
        .pointer("/maven/dependencies")
        .and_then(Value::as_array)
    else {
        return Ok(Vec::new());
    };
    let mut depth = 0;
    let mut in_maven = false;
    let mut dependencies = false;
    let mut seen = false;
    let mut hits = Vec::new();
    let mut tokens = JSON_TOKEN.find_iter(content).peekable();
    while let Some(token) = tokens.next() {
        let key = tokens.peek().is_some_and(|v| v.as_str() == ":");
        match token.as_str() {
            "{" | "[" => depth += 1,
            "}" | "]" => {
                depth -= 1;
                if depth == 2 {
                    dependencies = false;
                }
                if depth == 1 {
                    in_maven = false;
                }
            }
            raw if depth == 1 && key => in_maven = raw == r#""maven""#,
            raw if depth == 2 && key && in_maven => {
                dependencies = raw == r#""dependencies""#;
                if dependencies && seen {
                    return Err("duplicate Smithy dependencies".into());
                }
                seen |= dependencies;
            }
            raw if depth == 3 && dependencies => {
                if let Some(caps) = MAVEN.captures(raw)
                    && let Some(pin) = caps.get(2)
                    && Version::parse(pin.as_str()).is_ok()
                {
                    let base = token.start();
                    hits.push(hit(
                        file,
                        content,
                        ("smithy", "maven"),
                        &caps[1],
                        base + pin.start()..base + pin.end(),
                    ));
                }
            }
            _ => {}
        }
    }
    if !items.iter().all(Value::is_string) {
        return Err("invalid Smithy dependency".into());
    }
    Ok(hits)
}

static ORB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^[A-Za-z0-9_-]+:[ \t]+['"]?([A-Za-z0-9_-]+/[A-Za-z0-9_-]+)@([0-9][0-9A-Za-z.+-]*)['"]?$"#).expect("CircleCI orb")
});
static BITRISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^- ([a-zA-Z0-9_-]+)@([0-9][0-9A-Za-z.+-]*):$").expect("Bitrise step")
});

pub(super) fn workflow(file: &str, content: &str, orbs: bool) -> Vec<Hit> {
    let mut paths = Vec::<(usize, &str)>::new();
    let mut hits = Vec::new();
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let code = raw.trim_start();
        let indent = raw.len() - code.len();
        let base = offset + indent;
        offset += line.len();
        if code.is_empty() {
            continue;
        }
        while paths.last().is_some_and(|&(depth, key)| {
            depth > indent || depth == indent && !(key == "steps" && code.starts_with("- "))
        }) {
            paths.pop();
        }
        let route = match (orbs, paths.as_slice()) {
            (true, [(0, "orbs")]) => Some((&*ORB, ("circleci", "orb"))),
            (false, [(0, "workflows"), (_, _), (_, "steps")]) => {
                Some((&*BITRISE, ("bitrise", "bitrise")))
            }
            _ => None,
        };
        if let Some((pattern, provider)) = route
            && let Some(caps) = pattern.captures(code)
            && let Some(pin) = caps.get(2)
            && Version::parse(pin.as_str()).is_ok()
        {
            hits.push(hit(
                file,
                content,
                provider,
                &caps[1],
                base + pin.start()..base + pin.end(),
            ));
        }
        paths.push((indent, code.strip_suffix(':').unwrap_or("")));
    }
    hits
}
