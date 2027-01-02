//! Byte-preserving readers for constrained line and block grammars.
mod compose_anchor;

use super::{Hit, hit};
use regex::Regex;
use semver::Version;
use std::ops::Range;
use std::sync::LazyLock;

static PIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*([A-Za-z0-9][A-Za-z0-9._-]*)(?:\[[A-Za-z0-9_, .-]+\])?[ \t]*==[ \t]*([0-9]+\.[0-9]+\.[0-9]+)[ \t]*(?:;[^#\r\n\\]*)?(?:#[^\n]*)?\r?$").expect("Python requirement pattern")
});
pub(super) fn requirements(file: &str, content: &str) -> Vec<Hit> {
    if crate::lockfile::pip::protected(file, content) {
        return Vec::new();
    }
    let manager = if file.ends_with(".in") {
        "pip-compile"
    } else {
        "pip_requirements"
    };
    PIN.captures_iter(content)
        .filter_map(|c| {
            let version = c.get(2)?;
            Version::parse(version.as_str()).ok()?;
            Some(hit(
                file,
                content,
                (manager, "pypi"),
                &c[1],
                version.range(),
            ))
        })
        .collect()
}

static MODULE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([a-zA-Z0-9_./~-]+)\s+(v[0-9][0-9A-Za-z.+-]*)$").expect("go.mod pattern")
});

pub(super) fn go(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    walk_go(content, |source, name, _, span| {
        hits.push(hit(file, content, ("gomod", source), name, span));
    })?;
    Ok(hits)
}

pub(super) fn walk_go(
    content: &str,
    mut record: impl FnMut(&'static str, &str, Option<&'static str>, Range<usize>),
) -> Result<(), String> {
    let mut block = None;
    let mut minimum = None;
    let mut toolchain = None;
    let mut pos = 0;
    for line in content.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let (code, comment) = line
            .split_once("//")
            .map_or((line, None), |(code, comment)| (code, Some(comment.trim())));
        let code = code.trim();
        if code.is_empty() {
            continue;
        }
        if code == ")" {
            block.take().ok_or("unexpected go.mod block terminator")?;
            continue;
        }
        if let Some(name) = code.strip_suffix('(') {
            if block.replace(name.trim()).is_some() {
                return Err("nested go.mod block".into());
            }
            continue;
        }
        let requirement = match block {
            Some("require") => code,
            Some(_) => continue,
            None => match code.split_once(char::is_whitespace) {
                Some(("require", tail)) => tail.trim_start(),
                Some(("go", tail)) => {
                    if minimum.replace(tail.trim_start()).is_some() {
                        return Err("duplicate Go language directive".into());
                    }
                    continue;
                }
                Some(("toolchain", tail)) => {
                    let end = start + line.len() - line.trim_start().len() + code.len();
                    if toolchain
                        .replace((tail.trim_start(), end, comment.is_none()))
                        .is_some()
                    {
                        return Err("duplicate Go toolchain directive".into());
                    }
                    continue;
                }
                _ => continue,
            },
        };
        if let Some(caps) = MODULE.captures(requirement) {
            let v = caps.get(2).ok_or("missing Go version")?;
            if Version::parse(&v.as_str()[1..]).is_ok() {
                let offset =
                    start + line.len() - line.trim_start().len() + code.len() - requirement.len();
                // The pinned module parser accepts a single comment token.
                // Unsupported layouts have no type, even when the existing
                // extraction path can still identify an exact version span.
                let indented = line.len() != line.trim_start().len();
                let kind = if indented != block.is_some() {
                    None
                } else {
                    match comment {
                        Some("indirect") => Some("indirect"),
                        Some(text) if text.is_empty() || text.contains(char::is_whitespace) => None,
                        _ => Some("require"),
                    }
                };
                record("go", &caps[1], kind, offset + v.start()..offset + v.end());
            }
        }
    }
    if block.is_some() {
        return Err("unclosed go.mod block".into());
    }
    // The go directive is a compatibility floor, not a toolchain pin.
    // Resolve it after scanning because the directives can appear in either order.
    if let Some((tool, end,typed)) = toolchain
        && let Some(raw) = tool.strip_prefix("go")
        && let Some((version, 3)) = super::numeric_pin(raw)
        && version.major == 1
        && minimum.is_none_or(|floor| {
            matches!(super::numeric_pin(floor), Some((v, 2 | 3)) if v.major == 1 && v <= version)
        })
    {
        record("golang-version","go",typed.then_some("toolchain"),end - raw.len()..end);
    }
    Ok(())
}

#[derive(Default)]
struct ListEntry<'a> {
    name: Option<&'a str>,
    version: Option<Range<usize>>,
    excluded: bool,
    // A single GitLab include map has one depth and one literal file.
    gitlab_map: Option<(usize, bool)>,
    gitlab_list_file: bool,
    gitlab_list_extra: bool,
}
impl ListEntry<'_> {
    fn finish(
        self,
        file: &str,
        content: &str,
        source: Option<(&str, &str)>,
        coerced_only: bool,
    ) -> Option<Hit> {
        if self.excluded || matches!(self.gitlab_map, Some((_, false))) {
            return None;
        }
        let name = self.name?;
        let source = source?;
        let valid = |part: &str| {
            part.as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        };
        let name = match source.0 {
            "gitlabci-include" => {
                if !name.contains('/') || !name.split('/').all(valid) {
                    return None;
                }
                let span = self.version?;
                let raw = &content[span.clone()];
                let canonical = Version::parse(raw.strip_prefix('v').unwrap_or(raw)).is_ok();
                if coerced_only || !canonical {
                    if self.gitlab_map.is_some() || !self.gitlab_list_file || self.gitlab_list_extra
                    {
                        return None;
                    }
                    let (_, precision) = crate::planner::gitlab_coerced_tag(raw)?;
                    if precision < 3 && !raw.starts_with('v') && !gitlab_ref_quoted(content, &span)
                    {
                        return None;
                    }
                }
                return Some(hit(file, content, source, name, span));
            }
            "helmfile" => {
                let (repo, chart) = name.split_once('/')?;
                if !valid(repo) {
                    return None;
                }
                chart
            }
            "ansible-galaxy" => {
                let (owner, package) = name.split_once('.')?;
                if !valid(owner) || !valid(package) || package.contains('.') {
                    return None;
                }
                name
            }
            _ => name,
        };
        if !valid(name) {
            return None;
        }
        let span = self.version?;
        Version::parse(&content[span.clone()]).ok()?;
        Some(hit(file, content, source, name, span))
    }
}

pub(super) fn gitlab_ref_quoted(content: &str, span: &Range<usize>) -> bool {
    span.start
        .checked_sub(1)
        .and_then(|i| content.as_bytes().get(i))
        .is_some_and(|quote| {
            matches!(quote, b'\'' | b'"') && content.as_bytes().get(span.end) == Some(quote)
        })
}

pub(super) fn dependencies(file: &str, content: &str, filename: &str) -> Result<Vec<Hit>, String> {
    dependency_rows(file, content, filename, false)
}

pub(super) fn coerced_gitlab_dependencies(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    dependency_rows(file, content, "gitlab", true)
}

fn dependency_rows(
    file: &str,
    content: &str,
    filename: &str,
    coerced_only: bool,
) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let mut source = None;
    let mut depth = None;
    let mut item = ListEntry::default();
    let mut included = false;
    let mut pos = 0;
    for line in content.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let mut code = raw.trim_start();
        let indent = raw.len() - code.len();
        if code.is_empty() {
            continue;
        }
        if indent == 0 && !code.starts_with("- ") {
            hits.extend(std::mem::take(&mut item).finish(file, content, source, coerced_only));
            source = match (filename, code) {
                ("gitlab", "---") => {
                    included = false;
                    None
                }
                ("gitlab", "include:") => {
                    if included {
                        return Err("duplicate GitLab include".into());
                    }
                    included = true;
                    Some(("gitlabci-include", "gitlab-tags"))
                }
                ("Chart.yaml" | "Chart.yml", "dependencies:") => Some(("helmv3", "helm")),
                ("helmfile.yaml" | "helmfile.yml", "releases:") => Some(("helmfile", "helm")),
                ("requirements.yml" | "requirements.yaml", "dependencies:") => {
                    Some(("helm-requirements", "helm"))
                }
                ("requirements.yml" | "requirements.yaml", "collections:") => {
                    Some(("ansible-galaxy", "galaxy-collection"))
                }
                ("requirements.yml" | "requirements.yaml", "roles:") => {
                    Some(("ansible-galaxy", "galaxy"))
                }
                _ => None,
            };
            depth = None;
            continue;
        }
        if source.is_none() {
            continue;
        }
        if filename == "gitlab"
            && depth.is_none()
            && (item.gitlab_map.is_some() || !code.starts_with("- "))
        {
            let (column, _) = item.gitlab_map.get_or_insert((indent, false));
            if indent != *column
                || raw.contains('\t')
                || !code.contains(':')
                || code.starts_with("- ")
            {
                item.excluded = true;
                continue;
            }
        } else if let Some(field) = code.strip_prefix("- ") {
            if *depth.get_or_insert(indent) != indent {
                continue;
            }
            hits.extend(std::mem::take(&mut item).finish(file, content, source, coerced_only));
            code = field.trim_start();
        } else if !depth.is_some_and(|d| d + 2 == indent) {
            continue;
        }
        let Some((key, raw_value)) = code.split_once(':') else {
            continue;
        };
        if item.gitlab_map.is_some()
            && (!raw_value.starts_with(' ') || line.as_bytes().get(raw.len()) == Some(&b'#'))
        {
            item.excluded = true;
            continue;
        }
        let value = raw_value.trim();
        let quoted = value.starts_with(['"', '\'']);
        let v = if quoted && value.len() >= 2 && value.as_bytes().first() == value.as_bytes().last()
        {
            &value[1..value.len() - 1]
        } else {
            value
        };
        let key = if filename == "gitlab" {
            match key {
                "project" => "name",
                "ref" => "version",
                "file" if item.gitlab_map.is_some() => {
                    let path = v.strip_prefix('/').unwrap_or(v);
                    if let Some((_, seen)) = &mut item.gitlab_map {
                        item.excluded |= std::mem::replace(seen, true)
                            || !path.split('/').all(|part| {
                                !matches!(part, "" | "." | "..")
                                    && part
                                        .bytes()
                                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                            });
                    }
                    continue;
                }
                "file" => {
                    let path = v.strip_prefix('/').unwrap_or(v);
                    item.gitlab_list_extra |= std::mem::replace(&mut item.gitlab_list_file, true)
                        || !path.split('/').all(|part| {
                            !matches!(part, "" | "." | "..")
                                && part
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                        });
                    continue;
                }
                _ if item.gitlab_map.is_some() => {
                    item.excluded = true;
                    continue;
                }
                _ => {
                    item.gitlab_list_extra = true;
                    continue;
                }
            }
        } else {
            key
        };
        match key {
            "name" | "chart" if (key == "chart") == matches!(source, Some(("helmfile", _))) => {
                if item.name.replace(v).is_some() {
                    return Err("duplicate dependency name".into());
                }
            }
            "version" => {
                let end = start + raw.len() - usize::from(quoted);
                if quoted && v == value {
                    return Err("invalid dependency version".into());
                }
                if item.version.replace(end - v.len()..end).is_some() {
                    return Err("duplicate dependency version".into());
                }
            }
            "src" | "source" | "type" if matches!(source, Some(("ansible-galaxy", _))) => {
                item.excluded = true
            }
            "repository" => item.excluded |= v.starts_with("file:") || v.starts_with("oci:"),
            _ => {}
        }
    }
    hits.extend(item.finish(file, content, source, coerced_only));
    Ok(hits)
}

static HCL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)/\*.*?\*/|(?:#|//)[^\n]*|"(?:[^"\\]|\\.)*"|[A-Za-z_][A-Za-z0-9_-]*|<<|\S"#)
        .expect("HCL token pattern")
});

#[derive(Default)]
struct Block<'a> {
    kind: &'static str,
    local: Option<&'a str>,
    source: Option<&'a str>,
    version: Option<Range<usize>>,
}
pub(super) fn terraform(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let manager = if file.rsplit('/').next() == Some(".tflint.hcl") {
        "tflint-plugin"
    } else {
        "terraform"
    };
    walk_terraform(file, content, |source, name, _, span| {
        hits.push(hit(file, content, (manager, source), name, span));
        Ok(())
    })?;
    Ok(hits)
}

pub(super) fn walk_terraform<'a>(
    file: &str,
    content: &'a str,
    mut visit: impl FnMut(&'static str, &str, Option<&'a str>, Range<usize>) -> Result<(), String>,
) -> Result<(), String> {
    let lint = file.rsplit('/').next() == Some(".tflint.hcl");
    let terraform_cli = file.ends_with(".tf");
    let mut required_version = false;
    let mut stack = Vec::<Block>::new();
    let mut prev = "";
    let mut before = "";
    let mut earlier = "";
    for token in HCL.find_iter(content) {
        let word = token.as_str();
        if word.starts_with('#') || word.starts_with("//") || word.starts_with("/*") {
            continue;
        }
        match word {
            "<<" => return Err("HCL heredocs require a full parser".into()),
            "=" if terraform_cli
                && prev == "required_version"
                && before != "."
                && matches!(stack.as_slice(), [root] if root.kind == "terraform") =>
            {
                if required_version {
                    return Err("duplicate Terraform CLI requirement".into());
                }
                required_version = true;
            }
            "{" => {
                let kind = match stack.as_slice() {
                    [] if lint && before == "plugin" && prev.starts_with('"') => "tflint-plugin",
                    [] if lint => "",
                    [] if prev == "terraform" => "terraform",
                    [] if before == "module" && prev.starts_with('"') => "terraform-module",
                    [root] if root.kind == "terraform" && prev == "required_providers" => {
                        "required_providers"
                    }
                    [_, parent] if parent.kind == "required_providers" && prev == "=" => {
                        "terraform-provider"
                    }
                    _ => "",
                };
                stack.push(Block {
                    kind,
                    local: (kind == "terraform-provider" && earlier != ".").then_some(before),
                    ..Default::default()
                });
            }
            "}" => {
                let b = stack.pop().ok_or("unmatched HCL closing brace")?;
                if b.kind == "tflint-plugin" {
                    if let (Some(repo), Some(span)) = (
                        b.source.and_then(|s| s.strip_prefix("github.com/")),
                        b.version,
                    ) && repo.split('/').count() == 2
                        && repo.split('/').all(|s| {
                            !s.is_empty()
                                && s.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                        })
                        && Version::parse(&content[span.clone()]).is_ok()
                    {
                        visit("github-releases", repo, None, span)?;
                    }
                    continue;
                }
                if !matches!(b.kind, "terraform-provider" | "terraform-module") {
                    continue;
                }
                if let (Some(name), Some(span)) = (b.source, b.version)
                    && let Some(name) = terraform_address(b.kind, name)
                    && Version::parse(&content[span.clone()]).is_ok()
                {
                    visit(b.kind, name, b.local, span)?;
                }
            }
            _ if word.starts_with('"') && word.len() >= 2 && prev == "=" && earlier != "." => {
                let literal = &word[1..word.len() - 1];
                if let Some(b) = stack.last_mut() {
                    match before {
                        "required_version" if terraform_cli && b.kind == "terraform" => {
                            let rest = content[token.end()..].trim_start_matches([' ', '\t']);
                            if matches!(super::numeric_pin(literal), Some((_, 3)))
                                && (rest.starts_with(['\r', '\n', '}', '#'])
                                    || rest.starts_with("//"))
                            {
                                visit(
                                    "github-releases",
                                    "hashicorp/terraform",
                                    None,
                                    token.start() + 1..token.end() - 1,
                                )?;
                            }
                        }
                        "source" if b.source.replace(literal).is_some() => {
                            return Err("duplicate source".into());
                        }
                        "version" => {
                            let v = literal
                                .strip_prefix("~>")
                                .or_else(|| literal.strip_prefix('='))
                                .unwrap_or(literal)
                                .trim_start();
                            let end = token.end() - 1;
                            if b.version.replace(end - v.len()..end).is_some() {
                                return Err("duplicate version".into());
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        earlier = before;
        before = prev;
        prev = word;
    }
    if !stack.is_empty() {
        return Err("unclosed HCL block".into());
    }
    Ok(())
}

fn terraform_address<'a>(kind: &str, raw: &'a str) -> Option<&'a str> {
    fn component(part: &str) -> bool {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    }
    let (name, fields) = match kind {
        "terraform-module" => {
            // A registry module's subdirectory belongs to the source text,
            // never to the package queried for available versions.
            let name = match raw.split_once("//") {
                Some((name, path)) if path.split('/').all(component) => name,
                Some(_) => return None,
                None => raw,
            };
            (name, 3)
        }
        "terraform-provider" => {
            let name = if let Some(address) = raw.strip_prefix("registry.terraform.io/") {
                if address.bytes().any(|c| c.is_ascii_uppercase()) {
                    return None;
                }
                address
            } else {
                raw
            };
            // This namespace uses a different upstream release endpoint,
            // including when no public registry hostname was written.
            if name
                .split_once('/')
                .is_some_and(|(namespace, _)| namespace.eq_ignore_ascii_case("terraform-providers"))
            {
                return None;
            }
            (name, 2)
        }
        _ => return None,
    };
    (name.split('/').count() == fields && name.split('/').all(component)).then_some(name)
}

pub(super) static COMPOSE_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9_./-]+(?::[0-9]+/[A-Za-z0-9_./-]+)?):([vV]?[0-9][A-Za-z0-9._-]*)$")
        .expect("Compose image pattern")
});

pub(super) fn compose_name(name: &str) -> bool {
    let name = name.strip_prefix("docker-").unwrap_or(name);
    let Some(rest) = name.strip_prefix("compose") else {
        return false;
    };
    let Some((stem, "yml" | "yaml")) = rest.rsplit_once('.') else {
        return false;
    };
    let separator = ['.', '-', '_'];
    stem.is_empty()
        || stem.strip_prefix(separator).is_some_and(|suffix| {
            suffix
                .split(separator)
                .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric()))
        })
}

fn compose_code(line: &str) -> &str {
    let line = line.trim_end();
    match line.split_once('#') {
        Some((code, _)) if code.is_empty() || code.ends_with([' ', '\t']) => code.trim_end(),
        _ => line,
    }
}

fn compose_key(text: &str) -> Option<&str> {
    let (name, _) = scalar(text)?;
    let valid = |c: u8| c.is_ascii_alphanumeric() || b"._-".contains(&c);
    (!name.is_empty() && name.bytes().all(valid)).then_some(name)
}

fn service_name(text: &str) -> Option<&str> {
    compose_key(text.strip_suffix(':')?)
}

// V1 puts services at the root. Require a block of plain service mappings
// and never interpret a modern document's other sections as services.
fn legacy_compose(content: &str) -> bool {
    content.lines().map(compose_code).all(|line| {
        line.is_empty()
            || line.starts_with([' ', '\t'])
            || service_name(line).is_some_and(|name| {
                !name.starts_with("x-")
                    && !matches!(
                        name,
                        "services" | "networks" | "volumes" | "secrets" | "configs" | "models"
                    )
            })
    })
}

/// Accept a whole-image fallback without consulting the environment.
/// The editable span excludes the variable, braces and any YAML quotes.
fn compose_image(file: &str, content: &str, raw: &str, end: usize) -> Option<Hit> {
    let (value, quote) = scalar(raw)?;
    let mut end = end - quote;
    let image = if let Some(body) = value.strip_prefix("${") {
        let (variable, fallback) = body.strip_suffix('}')?.split_once(":-")?;
        let mut bytes = variable.bytes();
        if raw.starts_with('\'')
            || !matches!(bytes.next(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
            || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        end -= 1;
        fallback
    } else {
        value
    };
    let caps = COMPOSE_IMAGE.captures(image)?;
    if !super::image_pin(&caps[2]) {
        return None;
    }
    Some(hit(
        file,
        content,
        ("docker-compose", "docker"),
        &caps[1],
        end - caps[2].len()..end,
    ))
}

/// Inspect direct child properties only. A later build or merge key can
/// invalidate a previously observed image, so remember each service start.
pub(super) fn compose(file: &str, content: &str) -> Vec<Hit> {
    if content
        .lines()
        .any(|line| line.starts_with("x-") && compose_code(line).contains('&'))
    {
        return compose_anchor::locate(file, content).unwrap_or_default();
    }
    let legacy = legacy_compose(content);
    let mut names = std::collections::BTreeSet::new();
    let mut stack = Vec::new();
    let mut hits = Vec::new();
    let mut offset = 0;
    let mut start = 0;
    let mut blocked = true;
    let mut seen_image = false;
    let mut seen_services = false;
    let mut started = false;
    for line in content.split_inclusive('\n') {
        let raw = compose_code(line);
        let text = raw.trim_start();
        let indent = raw.len() - text.len();
        let end = offset + raw.len();
        offset += line.len();
        if text.is_empty() {
            continue;
        }
        if indent == 0 {
            if started && text == "---" {
                return Vec::new();
            }
            started = true;
            if service_name(text) == Some("services") {
                if seen_services || text != "services:" {
                    return Vec::new();
                }
                seen_services = true;
            }
        }
        while stack.last().is_some_and(|&(depth, _)| depth >= indent) {
            stack.pop();
        }
        let service = if legacy {
            stack.is_empty()
        } else {
            matches!(stack.as_slice(), [(0, "services:")])
        };
        let direct = if legacy {
            stack.len() == 1
        } else {
            matches!(stack.as_slice(), [(0, "services:"), _])
        };
        if service {
            start = hits.len();
            let name = service_name(text);
            if name.is_some_and(|name| !names.insert(name)) {
                return Vec::new();
            }
            blocked = name.is_none();
            seen_image = false;
        } else if direct && !blocked {
            let (field, value) = text.split_once(':').unwrap_or((text, ""));
            // A nonliteral key can resolve to build, image or a merge.
            // Keep any earlier declaration in this service out of edits.
            let key = compose_key(field.trim_end());
            let held_image = seen_image || field != "image" || !value.starts_with([' ', '\t']);
            if matches!(key, None | Some("build")) || key == Some("image") && held_image {
                hits.truncate(start);
                blocked = true;
            } else if key == Some("image") {
                seen_image = true;
                if let Some(image) = compose_image(file, content, value.trim_start(), end) {
                    hits.push(image);
                }
            }
        }
        stack.push((indent, text));
    }
    hits
}

/// Strip a matching YAML quote pair. Escapes are not decoded. Only literal
/// versions and package identifiers will pass the caller's syntax checks.
pub(super) fn scalar(raw: &str) -> Option<(&str, usize)> {
    if raw.starts_with(['"', '\'']) {
        if raw.len() < 2 || raw.as_bytes().first() != raw.as_bytes().last() {
            return None;
        }
        Some((&raw[1..raw.len() - 1], 1))
    } else {
        Some((raw, 0))
    }
}

pub(super) fn pubspec(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut active = false;
    let mut indent = None;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let end = offset + raw.len();
        offset += line.len();
        if raw.is_empty() {
            continue;
        }
        let code = raw.trim_start();
        let depth = raw.len() - code.len();
        if depth == 0 {
            active = matches!(
                code,
                "dependencies:" | "dev_dependencies:" | "dependency_overrides:"
            );
            indent = None;
            continue;
        }
        if !active || *indent.get_or_insert(depth) != depth {
            continue;
        }
        if let Some((name, v)) = code.split_once(':')
            && !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && let Some((v, offset)) = scalar(v.trim_start())
            && Version::parse(v.strip_prefix('^').unwrap_or(v)).is_ok()
        {
            let end = end - offset;
            hits.push(hit(
                file,
                content,
                ("pub", "dart"),
                name,
                end - v.len()..end,
            ));
        }
    }
    hits
}

fn hook_repository(raw: &str) -> Option<(&'static str, &str)> {
    let (host, path) = raw.strip_prefix("https://")?.split_once('/')?;
    let name = path.strip_suffix(".git").unwrap_or(path);
    if !name.contains('/')
        || name.split('/').any(|part| {
            part.is_empty()
                || part.starts_with(['.', '-'])
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
    {
        return None;
    }
    let source = match host {
        "github.com" if name.matches('/').count() == 1 => "github-tags",
        "gitlab.com" => "gitlab-tags",
        _ => return None,
    };
    Some((source, name))
}

pub(super) fn precommit(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut active = false;
    let mut repo = None;
    let mut pending = None;
    let mut level = None;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let end = offset + raw.len();
        offset += line.len();
        let text = raw.trim_start();
        if text.is_empty() {
            continue;
        }
        let depth = raw.len() - text.len();
        let adjacent = line.as_bytes().get(raw.len()) == Some(&b'#');
        if depth == 0 && !text.starts_with("- ") {
            hits.extend(pending.take());
            active = text == "repos:" && !adjacent;
            repo = None;
            level = None;
            continue;
        }
        if !active {
            continue;
        }
        if text.starts_with("- ") && *level.get_or_insert(depth) == depth {
            hits.extend(pending.take());
            repo = text
                .strip_prefix("- repo: ")
                .filter(|_| !adjacent)
                .and_then(|s| scalar(s.trim()))
                .and_then(|(s, _)| hook_repository(s));
            continue;
        }
        if level.is_none_or(|n| n + 2 != depth) {
            continue;
        }
        // Only commit a revision after seeing the entire mapping. A second
        // revision or repository key makes the original location ambiguous.
        if let Some((key, value)) = text.split_once(':')
            && let Some((key, _)) = scalar(key.trim_end())
            && matches!(key, "rev" | "repo")
        {
            pending = None;
            if let Some((source, name)) = repo.take()
                && key == "rev"
                && !adjacent
                && let Some(raw_version) = value.strip_prefix(' ')
                && let Some((version, trim)) = scalar(raw_version.trim_start())
                && Version::parse(version.strip_prefix('v').unwrap_or(version)).is_ok()
            {
                let end = end - trim;
                pending = Some(hit(
                    file,
                    content,
                    ("pre-commit", source),
                    name,
                    end - version.len()..end,
                ));
            }
        }
    }
    hits.extend(pending);
    hits
}

/// Match direct image values only at recognized manifest locations. Exclude
/// script bodies, environment mappings, tag interpolation and digest aliases.
pub(super) fn images(file: &str, content: &str, manager: &str) -> Vec<Hit> {
    map_images(file, content, manager, |hit, _| hit)
}

// Preserve container and service ancestry while it is still on the parser
// stack. Other managers retain their ordinary untyped image representation.
pub(super) fn map_images<T>(
    file: &str,
    content: &str,
    manager: &str,
    map: impl Fn(Hit, &'static str) -> T,
) -> Vec<T> {
    let mut hits = Vec::new();
    let mut stack = Vec::<(usize, &str)>::new();
    let mut offset = 0;
    let mut workload = false;
    let mut tekton = false;
    let mut package_api = false;
    let mut package_kind = false;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let text = raw.trim_start();
        let indent = raw.len() - text.len();
        let end = offset + raw.len();
        offset += line.len();
        if text.is_empty() {
            continue;
        }
        if indent == 0 && text == "---" {
            stack.clear();
            workload = false;
            tekton = false;
            package_api = false;
            package_kind = false;
            continue;
        }
        if indent == 0
            && let Some(api) = text.strip_prefix("apiVersion:")
        {
            package_api = api.trim().starts_with("pkg.crossplane.io/");
        }
        if indent == 0
            && let Some(kind) = text.strip_prefix("kind:")
        {
            package_kind = matches!(kind.trim(), "Configuration" | "Provider" | "Function");
            tekton = matches!(kind.trim(), "Task" | "ClusterTask");
            workload = matches!(
                kind.trim(),
                "Pod"
                    | "Deployment"
                    | "DaemonSet"
                    | "StatefulSet"
                    | "Job"
                    | "CronJob"
                    | "ReplicaSet"
                    | "ReplicationController"
            );
        }
        let list = text.starts_with("- ");
        while stack.last().is_some_and(|&(depth, key)| {
            depth > indent
                || depth == indent
                    && !(list
                        && matches!(
                            key,
                            "containers"
                                | "initContainers"
                                | "ephemeralContainers"
                                | "docker"
                                | "steps"
                                | "jobs"
                                | "directories"
                                | "contents"
                                | "sidecars"
                                | "services"
                        ))
        }) {
            stack.pop();
        }
        let field = text.strip_prefix("- ").unwrap_or(text);
        let (key, value) = field.split_once(':').unwrap_or((field, ""));
        let manager = if manager == "kubernetes" && package_api && package_kind {
            "crossplane"
        } else if manager == "kubernetes" && tekton {
            "tekton"
        } else {
            manager
        };
        let allowed = match manager {
            "ansible" => {
                key == "image"
                    && matches!(
                        stack.last(),
                        Some((_, "docker_container" | "community.docker.docker_container"))
                    )
            }
            "batect" => key == "image" && matches!(stack.as_slice(), [(0, "containers"), (_, _)]),
            "velaci" => {
                key == "image"
                    && matches!(
                        stack.as_slice(),
                        [(0, "steps" | "services"), (_, "-")]
                            | [(0, "stages"), (_, _), (_, "steps"), (_, "-")]
                    )
            }
            "vendir" => {
                key == "url"
                    && matches!(
                        stack.as_slice(),
                        [
                            (0, "directories"),
                            (_, "-"),
                            (_, "contents"),
                            (_, "-"),
                            (_, "image")
                        ]
                    )
            }
            "crossplane" => key == "package" && matches!(stack.as_slice(), [(0, "spec")]),
            "cloudbuild" => {
                key == "name"
                    && (list && matches!(stack.as_slice(), [(0, "steps")])
                        || matches!(stack.as_slice(), [(0, "steps"), (_, "-")]))
            }
            "azure-pipelines" => {
                (key == "container" && matches!(stack.as_slice(), [] | [(0, "jobs"), (_, "-")]))
                    || (key == "image"
                        && matches!(
                            stack.as_slice(),
                            [(0, "resources"), (_, "containers"), (_, "-")]
                        ))
            }
            "tekton" => {
                key == "image"
                    && matches!(
                        stack.as_slice(),
                        [(0, "spec"), (_, "steps" | "sidecars")]
                            | [(0, "spec"), (_, "steps" | "sidecars"), (_, "-")]
                    )
            }
            "gitlabci"
                if !matches!(
                    stack.first(),
                    Some((
                        0,
                        "variables"
                            | "workflow"
                            | "include"
                            | "stages"
                            | "script"
                            | "before_script"
                            | "after_script"
                    ))
                ) =>
            {
                key == "image" && (stack.is_empty() || matches!(stack.as_slice(), [(0, _)]))
                    || key == "name"
                        && matches!(stack.as_slice(), [(0, "image")] | [(0, _), (_, "image")])
            }
            "bitbucket-pipelines" => {
                key == "image"
                    && matches!(
                        stack.as_slice(),
                        [] | [(0, "definitions"), (_, "services"), (_, _)]
                            | [(0, "pipelines"), (_, "default"), (_, "-")]
                    )
            }
            "github-actions" => {
                // Only mapping ancestors can own an image property. In
                // particular, a block scalar may itself contain "image:".
                !list
                    && stack.len() <= 4
                    && stack.iter().all(|(_, name)| !name.is_empty())
                    && ((key == "container" && matches!(stack.as_slice(), [(0, "jobs"), (_, _)]))
                        || (key == "image"
                            && matches!(
                                stack.as_slice(),
                                [(0, "jobs"), (_, _), (_, "container")]
                                    | [(0, "jobs"), (_, _), (_, "services"), (_, _)]
                            )))
            }
            "droneci" | "woodpecker" | "crow" => {
                key == "image"
                    && matches!(
                        stack.as_slice(),
                        [(0, "steps" | "services" | "pipeline"), (_, _)]
                    )
            }
            "circleci" => {
                key == "image"
                    && matches!(
                        stack.as_slice(),
                        [(0, "jobs" | "executors"), (_, _), (_, "docker")]
                    )
            }
            "kubernetes" if workload && key == "image" => {
                let parent = if stack.last().is_some_and(|(_, key)| *key == "-") {
                    &stack[..stack.len() - 1]
                } else {
                    &stack
                };
                matches!(
                    parent,
                    [
                        (0, "spec"),
                        (_, "containers" | "initContainers" | "ephemeralContainers")
                    ] | [
                        (0, "spec"),
                        (_, "template"),
                        (_, "spec"),
                        (_, "containers" | "initContainers")
                    ] | [
                        (0, "spec"),
                        (_, "jobTemplate"),
                        (_, "spec"),
                        (_, "template"),
                        (_, "spec"),
                        (_, "containers" | "initContainers")
                    ]
                )
            }
            _ => false,
        };
        if allowed
            && let Some((image, trim)) = scalar(value.trim_start())
            && let Some(caps) = COMPOSE_IMAGE.captures(image)
            && super::image_pin(&caps[2])
        {
            let end = end - trim;
            let kind = if manager != "github-actions" {
                "docker"
            } else if matches!(
                stack.as_slice(),
                [(0, "jobs"), (_, _), (_, "services"), (_, _)]
            ) {
                "service"
            } else {
                "container"
            };
            hits.push(map(
                hit(
                    file,
                    content,
                    (manager, "docker"),
                    &caps[1],
                    end - caps[2].len()..end,
                ),
                kind,
            ));
        }
        stack.push((
            indent,
            if manager == "github-actions" && (list || !value.is_empty() || !field.ends_with(':')) {
                ""
            } else if list && manager != "ansible" {
                "-"
            } else {
                key
            },
        ));
    }
    hits
}

static GRADLE_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"^(?:api|implementation|compileOnly|runtimeOnly|annotationProcessor|testImplementation|testRuntimeOnly|testCompileOnly|classpath|kapt|ksp)\s*(?:\(\s*)?["']([a-zA-Z0-9._-]+:[a-zA-Z0-9._-]+):([0-9][a-zA-Z0-9.+-]*)["']\s*\)?\s*;?\s*(?://.*)?$"#
).expect("Gradle dependency literal")
});

pub(super) fn gradle(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut scope = None;
    let mut offset = 0;
    let mut comment = false;
    for line in content.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let code = line.trim();
        if comment || code.starts_with("/*") {
            comment = !code.contains("*/");
            continue;
        }
        if code.starts_with("//") {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if matches!(code, "dependencies {" | "dependencies{") {
            scope = Some(indent);
            continue;
        }
        if scope.is_some_and(|d| indent <= d) && code.starts_with('}') {
            scope = None;
            continue;
        }
        if scope.is_none() {
            continue;
        }
        if let Some(caps) = GRADLE_DEP.captures(code)
            && let Some(version) = caps.get(2)
            && (Version::parse(version.as_str()).is_ok()
                || super::numeric_pin(version.as_str()).is_some())
        {
            let base = start + indent;
            hits.push(hit(
                file,
                content,
                ("gradle", "maven"),
                &caps[1],
                base + version.start()..base + version.end(),
            ));
        }
    }
    hits
}

#[derive(Default)]
struct ImagePin<'a> {
    name: Option<&'a str>,
    replacement: Option<&'a str>,
    tag: Option<Range<usize>>,
    digest: bool,
}

impl ImagePin<'_> {
    fn finish(self, file: &str, content: &str) -> Option<Hit> {
        let original = self.name?;
        let name = self.replacement.unwrap_or(original);
        let span = self.tag?;
        if self.digest
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._/-:".contains(&b))
            || name.is_empty()
        {
            return None;
        }
        let tag = &content[span.clone()];
        if !super::image_pin(tag) {
            return None;
        }
        Some(hit(file, content, ("kustomize", "docker"), name, span))
    }
}

pub(super) fn kustomize(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let mut active = false;
    let mut level = None;
    let mut item = ImagePin::default();
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let mut text = raw.trim_start();
        let indent = raw.len() - text.len();
        let end = offset + raw.len();
        offset += line.len();
        if text.is_empty() {
            continue;
        }
        if indent == 0 && !text.starts_with("- ") {
            hits.extend(std::mem::take(&mut item).finish(file, content));
            active = text == "images:";
            level = None;
            continue;
        }
        if !active {
            continue;
        }
        if let Some(field) = text.strip_prefix("- ") {
            if *level.get_or_insert(indent) != indent {
                continue;
            }
            hits.extend(std::mem::take(&mut item).finish(file, content));
            text = field.trim_start();
        } else if !level.is_some_and(|d| d + 2 == indent) {
            continue;
        }
        let Some((key, raw_value)) = text.split_once(':') else {
            continue;
        };
        let Some((value, trim)) = scalar(raw_value.trim_start()) else {
            return Err("invalid image scalar".into());
        };
        let end = end - trim;
        let duplicate = match key {
            "name" => item.name.replace(value).is_some(),
            "newName" => item.replacement.replace(value).is_some(),
            "newTag" => item.tag.replace(end - value.len()..end).is_some(),
            "digest" => {
                item.digest = true;
                false
            }
            _ => false,
        };
        if duplicate {
            return Err("duplicate image field".into());
        }
    }
    hits.extend(item.finish(file, content));
    Ok(hits)
}

pub(super) static PACKAGE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:@[A-Za-z0-9._-]+/)?[A-Za-z0-9._-]+$").expect("npm name"));

/// Read direct named and default catalog mappings. Ignore unrelated maps,
/// nonliteral registry URLs and workspace, patch or link references.
pub(super) fn pnpm(file: &str, content: &str) -> Vec<Hit> {
    let mut active = None;
    let mut category = None;
    let mut depth = None;
    let mut hits = Vec::new();
    let mut pos = 0;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let text = raw.trim_start();
        let indent = raw.len() - text.len();
        let end = pos + raw.len();
        pos += line.len();
        if text.is_empty() {
            continue;
        }
        if indent == 0 {
            active = match text {
                "catalog:" => Some(false),
                "catalogs:" => Some(true),
                _ => None,
            };
            category = None;
            depth = None;
            continue;
        }
        let Some(named) = active else {
            continue;
        };
        if named && (category.is_none() || category.is_some_and(|d| d >= indent)) {
            category = text.ends_with(':').then_some(indent);
            depth = None;
            continue;
        }
        if *depth.get_or_insert(indent) != indent {
            continue;
        }
        let Some((key, value)) = text.split_once(':') else {
            continue;
        };
        if let Some((package, _)) = scalar(key.trim_end())
            && PACKAGE_NAME.is_match(package)
            && let Some((pin, quote)) = scalar(value.trim_start())
            && Version::parse(super::strip_prefix(pin)).is_ok()
        {
            let end = end - quote;
            hits.push(hit(
                file,
                content,
                ("npm", "npm"),
                package,
                end - pin.len()..end,
            ));
        }
    }
    hits
}

pub(super) fn quadlet(file: &str, content: &str) -> Vec<Hit> {
    let mut active = false;
    let mut result = None;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line.trim();
        let end = offset + line.trim_end().len();
        offset += line.len();
        if raw.starts_with(['#', ';']) {
            continue;
        }
        if raw.ends_with('\\') {
            return Vec::new();
        }
        if raw.starts_with('[') {
            active = raw == "[Container]";
            continue;
        }
        if active
            && let Some((key, value)) = raw.split_once('=')
            && key.trim() == "Image"
        {
            if result.is_some() {
                return Vec::new();
            }
            let Some(caps) = COMPOSE_IMAGE.captures(value.trim()) else {
                return Vec::new();
            };
            if !super::image_pin(&caps[2]) {
                return Vec::new();
            }
            result = Some(hit(
                file,
                content,
                ("quadlet", "docker"),
                &caps[1],
                end - caps[2].len()..end,
            ));
        }
    }
    result.into_iter().collect()
}

pub(super) fn setup_cfg(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut section = "";
    let mut active = false;
    let mut position = 0;
    for line in content.split_inclusive('\n') {
        let start = position;
        position += line.len();
        let raw = line.trim_end();
        let field = raw.trim_start();
        if field.is_empty() || field.starts_with([';', '#']) {
            continue;
        }
        if field.starts_with('[') {
            section = field;
            active = false;
            continue;
        }
        if field.len() == raw.len() {
            active = field.split_once('=').is_some_and(|(key, value)| {
                value.trim().is_empty()
                    && (section == "[options.extras_require]"
                        || section == "[options]"
                            && matches!(
                                key.trim(),
                                "install_requires" | "tests_require" | "setup_requires"
                            ))
            });
            continue;
        }
        if active
            && let Some(cap) = PIN.captures(raw)
            && let Some(pin) = cap.get(2)
            && Version::parse(pin.as_str()).is_ok()
        {
            hits.push(hit(
                file,
                content,
                ("setup-cfg", "pypi"),
                &cap[1],
                start + pin.start()..start + pin.end(),
            ));
        }
    }
    hits
}

pub(super) fn travis(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut offset = 0;
    let mut active = false;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let end = offset + raw.len();
        offset += line.len();
        if raw.is_empty() {
            continue;
        }
        let value = if let Some(value) = raw.strip_prefix("node_js:") {
            active = value.trim().is_empty();
            value.trim_start()
        } else if active && let Some(value) = raw.trim_start().strip_prefix("- ") {
            value.trim_start()
        } else {
            active = false;
            continue;
        };
        if let Some((pin, quote)) = scalar(value)
            && super::runtime_pin(pin)
        {
            let end = end - quote;
            hits.push(hit(
                file,
                content,
                ("travis", "node-version"),
                "node",
                end - pin.len()..end,
            ));
        }
    }
    hits
}

pub(super) fn collector(file: &str, content: &str) -> Vec<Hit> {
    let mut active = false;
    let mut depth = None;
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
        if indent == 0 && !code.starts_with("- ") {
            active = matches!(
                code,
                "receivers:"
                    | "connectors:"
                    | "exporters:"
                    | "extensions:"
                    | "processors:"
                    | "providers:"
            );
            depth = None;
            continue;
        }
        if active
            && let Some(value) = code.strip_prefix("- gomod:")
            && *depth.get_or_insert(indent) == indent
            && let Some((pair, quote)) = scalar(value.trim_start())
            && let Some(caps) = MODULE.captures(pair)
            && Version::parse(&caps[2][1..]).is_ok()
        {
            let end = end - quote;
            hits.push(hit(
                file,
                content,
                ("ocb", "go"),
                &caps[1],
                end - caps[2].len()..end,
            ));
        }
    }
    hits
}
