//! Match .NET SDK and tool versions in validated, strict JSON.
//! Value spans, rather than serialized objects, preserve the surrounding document.
use super::{Hit, JSON_TOKEN, hit};
use semver::Version;
use std::collections::BTreeSet;

pub(super) fn parse(file: &str, source: &str, sdk: bool) -> Result<Vec<Hit>, String> {
    let value: serde_json::Value = serde_json::from_str(source).map_err(|_| "invalid .NET JSON")?;
    if !value.is_object() {
        return Err("expected .NET manifest object".into());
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
                key = serde_json::from_str(token.as_str()).map_err(|_| "invalid .NET key")?;
                let (_, keys) = stack.last_mut().ok_or("unexpected .NET key")?;
                if !keys.insert(key.clone()) {
                    return Err("duplicate .NET manifest key".into());
                }
                if key != "version" {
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
                    [_, (s, _)] if sdk && s == "sdk" => hits.push(hit(
                        file,
                        source,
                        ("dotnet-sdk", "dotnet-version"),
                        "dotnet-sdk",
                        span,
                    )),
                    [_, (s, _), (tool, _)]
                        if !sdk
                            && s == "tools"
                            && !tool.is_empty()
                            && tool
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) =>
                    {
                        hits.push(hit(file, source, ("dotnet-tools", "nuget"), tool, span));
                    }
                    _ => {}
                }
            }
            _ => key.clear(),
        }
    }
    Ok(hits)
}
