//! Match dev container, Elm, .NET SDK and tool versions in validated, strict JSON.
//! Value spans, rather than serialized objects, preserve the surrounding document.
use super::{Hit, JSON_TOKEN, hit};
use semver::Version;
use std::collections::BTreeSet;

pub(super) fn parse(file: &str, source: &str, manager: &str) -> Result<Vec<Hit>, String> {
    let value: serde_json::Value =
        serde_json::from_str(source).map_err(|_| "invalid JSON manifest")?;
    if !value.is_object() {
        return Err("expected JSON manifest object".into());
    }
    if manager == "elm"
        && value.get("type").and_then(serde_json::Value::as_str) != Some("application")
    {
        return Ok(Vec::new());
    }
    drop(value);
    let mut stack = Vec::<(String, BTreeSet<String>)>::new();
    let mut tokens = JSON_TOKEN.find_iter(source).peekable();
    let mut key = String::new();
    let mut hits = Vec::new();
    while let Some(token) = tokens.next() {
        match token.as_str() {
            "{" | "[" => stack.push((std::mem::take(&mut key), BTreeSet::new())),
            "}" | "]" => {
                stack.pop();
            }
            _ if tokens.peek().is_some_and(|next| next.as_str() == ":") => {
                tokens.next();
                key = serde_json::from_str(token.as_str()).map_err(|_| "invalid manifest key")?;
                let (_, keys) = stack.last_mut().ok_or("unexpected manifest key")?;
                if !keys.insert(key.clone()) {
                    return Err("duplicate manifest key".into());
                }
                if manager == "devcontainer" {
                    if stack.len() == 1
                        && key == "image"
                        && let Some(raw) = tokens.peek().filter(|v| v.as_str().starts_with('"'))
                    {
                        let value = &source[raw.start() + 1..raw.end() - 1];
                        if let Some(caps) = super::text::COMPOSE_IMAGE.captures(value)
                            && Version::parse(super::strip_prefix(&caps[2])).is_ok()
                        {
                            let end = raw.end() - 1;
                            hits.push(hit(
                                file,
                                source,
                                ("devcontainer", "docker"),
                                &caps[1],
                                end - caps[2].len()..end,
                            ));
                        }
                    }
                    continue;
                }
                if manager != "elm" && key != "version" {
                    continue;
                }
                let Some(raw) = tokens.peek().filter(|v| v.as_str().starts_with('"')) else {
                    continue;
                };
                let span = raw.start() + 1..raw.end() - 1;
                if Version::parse(&source[span.clone()]).is_err() {
                    continue;
                }
                match stack.as_slice() {
                    [_, (s, _)] if manager == "dotnet-sdk" && s == "sdk" => hits.push(hit(
                        file,
                        source,
                        ("dotnet-sdk", "dotnet-version"),
                        "dotnet-sdk",
                        span,
                    )),
                    [_, (s, _), (tool, _)]
                        if manager == "dotnet-tools"
                            && s == "tools"
                            && !tool.is_empty()
                            && tool
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) =>
                    {
                        hits.push(hit(file, source, ("dotnet-tools", "nuget"), tool, span));
                    }
                    [_, (section, _), (kind, _)]
                        if manager == "elm"
                            && matches!(section.as_str(), "dependencies" | "test-dependencies")
                            && kind == "direct"
                            && key.split('/').count() == 2
                            && key.split('/').all(|part| {
                                !part.is_empty()
                                    && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                            }) =>
                    {
                        hits.push(hit(file, source, ("elm", "elm-package"), &key, span));
                    }
                    _ => {}
                }
            }
            _ => key.clear(),
        }
    }
    Ok(hits)
}
