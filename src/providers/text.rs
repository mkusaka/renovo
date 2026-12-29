//! Byte-preserving readers for constrained line and block grammars.
use super::{Hit, hit};
use regex::Regex;
use semver::Version;
use std::ops::Range;
use std::sync::LazyLock;

static PIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*([A-Za-z0-9][A-Za-z0-9._-]*)(?:\[[A-Za-z0-9_, .-]+\])?[ \t]*==[ \t]*([0-9]+\.[0-9]+\.[0-9]+)[ \t]*(?:;[^#\r\n\\]*)?(?:#[^\n]*)?\r?$").expect("Python requirement pattern")
});
pub(super) fn requirements(file: &str, content: &str) -> Vec<Hit> {
    PIN.captures_iter(content)
        .filter_map(|c| {
            let version = c.get(2)?;
            Version::parse(version.as_str()).ok()?;
            Some(hit(
                file,
                content,
                ("pip_requirements", "pypi"),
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
    let mut block = None;
    let mut pos = 0;
    for line in content.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let code = line.split_once("//").map_or(line, |(code, _)| code).trim();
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
                _ => continue,
            },
        };
        if let Some(caps) = MODULE.captures(requirement) {
            let v = caps.get(2).ok_or("missing Go version")?;
            if Version::parse(&v.as_str()[1..]).is_ok() {
                let offset =
                    start + line.len() - line.trim_start().len() + code.len() - requirement.len();
                hits.push(hit(
                    file,
                    content,
                    ("gomod", "go"),
                    &caps[1],
                    offset + v.start()..offset + v.end(),
                ));
            }
        }
    }
    if block.is_some() {
        return Err("unclosed go.mod block".into());
    }
    Ok(hits)
}

#[derive(Default)]
struct Chart<'a> {
    name: Option<&'a str>,
    version: Option<Range<usize>>,
    local: bool,
}
impl Chart<'_> {
    fn finish(self, file: &str, content: &str) -> Option<Hit> {
        if self.local {
            return None;
        }
        let name = self.name?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        {
            return None;
        }
        let span = self.version?;
        Version::parse(&content[span.clone()]).ok()?;
        Some(hit(file, content, ("helmv3", "helm"), name, span))
    }
}

pub(super) fn helm(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let mut active = false;
    let mut depth = None;
    let mut item = Chart::default();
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
            hits.extend(std::mem::take(&mut item).finish(file, content));
            active = code == "dependencies:";
            depth = None;
            continue;
        }
        if !active {
            continue;
        }
        if let Some(field) = code.strip_prefix("- ") {
            if *depth.get_or_insert(indent) != indent {
                continue;
            }
            hits.extend(std::mem::take(&mut item).finish(file, content));
            code = field.trim_start();
        } else if !depth.is_some_and(|d| d + 2 == indent) {
            continue;
        }
        let Some((key, raw_value)) = code.split_once(':') else {
            continue;
        };
        let value = raw_value.trim();
        let quoted = value.starts_with(['"', '\'']);
        let v = if quoted && value.len() >= 2 && value.as_bytes().first() == value.as_bytes().last()
        {
            &value[1..value.len() - 1]
        } else {
            value
        };
        match key {
            "name" => {
                if item.name.replace(v).is_some() {
                    return Err("duplicate chart name".into());
                }
            }
            "version" => {
                let end = start + raw.len() - usize::from(quoted);
                if quoted && v == value {
                    return Err("invalid chart version".into());
                }
                if item.version.replace(end - v.len()..end).is_some() {
                    return Err("duplicate chart version".into());
                }
            }
            "repository" => item.local |= v.starts_with("file:") || v.starts_with("oci:"),
            _ => {}
        }
    }
    hits.extend(item.finish(file, content));
    Ok(hits)
}

static HCL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)/\*.*?\*/|(?:#|//)[^\n]*|"(?:[^"\\]|\\.)*"|[A-Za-z_][A-Za-z0-9_-]*|<<|\S"#)
        .expect("HCL token pattern")
});

#[derive(Default)]
struct Block<'a> {
    kind: &'a str,
    source: Option<&'a str>,
    version: Option<Range<usize>>,
}
pub(super) fn terraform(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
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
            "{" => {
                let kind = match stack.as_slice() {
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
                    ..Default::default()
                });
            }
            "}" => {
                let b = stack.pop().ok_or("unmatched HCL closing brace")?;
                if !matches!(b.kind, "terraform-provider" | "terraform-module") {
                    continue;
                }
                if let (Some(name), Some(span)) = (b.source, b.version) {
                    let parts = if b.kind == "terraform-module" { 3 } else { 2 };
                    if name.split('/').count() == parts
                        && name.split('/').all(|s| {
                            !s.is_empty()
                                && s.bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                        })
                        && Version::parse(&content[span.clone()]).is_ok()
                    {
                        hits.push(hit(file, content, ("terraform", b.kind), name, span));
                    }
                }
            }
            _ if word.starts_with('"') && word.len() >= 2 && prev == "=" && earlier != "." => {
                let literal = &word[1..word.len() - 1];
                if let Some(b) = stack.last_mut() {
                    match before {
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
    Ok(hits)
}

static COMPOSE_IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9_./-]+(?::[0-9]+/[A-Za-z0-9_./-]+)?):(v?[0-9][A-Za-z0-9.-]*)$")
        .expect("Compose image pattern")
});

/// A deliberately narrow block reader. Descendants of script and environment
/// entries cannot be mistaken for the service's own image property.
pub(super) fn compose(file: &str, content: &str) -> Vec<Hit> {
    let mut stack = Vec::new();
    let mut hits = Vec::new();
    let mut offset = 0;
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
        while stack.last().is_some_and(|&(depth, _)| depth >= indent) {
            stack.pop();
        }
        if matches!(stack.as_slice(),[(0,"services:"),(_,service)] if service.ends_with(':'))
            && let Some(image) = text.strip_prefix("image:")
        {
            let value = image.trim_start();
            let quoted = value.starts_with(['\'', '"']);
            if quoted && (value.len() < 2 || value.as_bytes().first() != value.as_bytes().last()) {
                continue;
            }
            let value = if quoted {
                &value[1..value.len() - 1]
            } else {
                value
            };
            if let Some(caps) = COMPOSE_IMAGE.captures(value)
                && Version::parse(caps[2].strip_prefix('v').unwrap_or(&caps[2])).is_ok()
            {
                let end = end - usize::from(quoted);
                hits.push(hit(
                    file,
                    content,
                    ("docker-compose", "docker"),
                    &caps[1],
                    end - caps[2].len()..end,
                ));
            }
        }
        stack.push((indent, text));
    }
    hits
}
