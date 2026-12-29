//! Bind Go tools to versioned requirements using exact slash components.
use super::declaration_index::Occurrence;

const UNSUPPORTED: &str = "unsupported Go tool dependency context";

pub(super) fn apply(content: &str, items: &mut [Occurrence<'_>]) -> Result<(), String> {
    if !content
        .lines()
        .any(|line| line.split_ascii_whitespace().next() == Some("tool"))
    {
        return Ok(());
    }
    // A skipped or malformed requirement could hide a longer module name.
    // Restrict typed tool promotion to complete, simple module lists.
    if items.iter().any(|item| item.kind.is_none()) {
        return Err(UNSUPPORTED.into());
    }
    let mut block = None;
    let mut required = 0;
    let mut tools = 0;
    for line in content.lines() {
        let (code, comment) = line
            .split_once("//")
            .map_or((line, false), |(code, _)| (code, true));
        let text = code.trim();
        if text.is_empty() {
            continue;
        }
        if text == ")" {
            block.take().ok_or(UNSUPPORTED)?;
            continue;
        }
        let (directive, value) = if let Some(directive) = block {
            if line.len() == line.trim_start().len() {
                return Err(UNSUPPORTED.into());
            }
            (directive, text)
        } else {
            if line.len() != line.trim_start().len() {
                return Err(UNSUPPORTED.into());
            }
            let (directive, value) = text.split_once(char::is_whitespace).ok_or(UNSUPPORTED)?;
            let value = value.trim_start();
            if matches!(directive, "require" | "tool") && value == "(" {
                block = Some(directive);
                continue;
            }
            (directive, value)
        };
        match directive {
            "module" | "go" | "toolchain" => {}
            "require" => required += 1,
            "tool" if !comment && tools < 4096 => {
                tools += 1;
                promote(items, value)?;
            }
            _ => return Err(UNSUPPORTED.into()),
        }
    }
    if block.is_some() || required != items.iter().filter(|item| item.source == "go").count() {
        return Err(UNSUPPORTED.into());
    }
    Ok(())
}

fn promote(items: &mut [Occurrence<'_>], mut path: &str) -> Result<(), String> {
    if path.len() > 1024
        || path.split('/').count() > 64
        || !path.contains('/')
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b))
    {
        return Err(UNSUPPORTED.into());
    }
    loop {
        let pos = items.partition_point(|item| (item.source, item.name.as_str()) < ("go", path));
        if items
            .get(pos)
            .is_some_and(|item| item.source == "go" && item.name == path)
        {
            if items
                .get(pos + 1)
                .is_some_and(|item| item.source == "go" && item.name == path)
            {
                return Err(UNSUPPORTED.into());
            }
            items[pos].promoted = items[pos].kind == Some("indirect");
            return Ok(());
        }
        let Some((parent, _)) = path.rsplit_once('/') else {
            return Ok(());
        };
        path = parent;
    }
}
