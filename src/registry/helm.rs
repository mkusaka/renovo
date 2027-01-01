//! Restricted Helm v1 repository index. Never follow chart or source URLs.
use std::collections::BTreeSet;
use std::iter::Peekable;

const INVALID: &str = "invalid or unsupported Helm index";

fn scalar(raw: &str) -> Result<&str, String> {
    if let Some(quote @ ('\'' | '"')) = raw.chars().next() {
        let inner = raw[1..].strip_suffix(quote).ok_or(INVALID)?;
        if !inner.contains([quote, '\\']) {
            return Ok(inner);
        }
    } else if !raw.starts_with([
        '&', '*', '!', '|', '>', '{', '[', ']', '}', '#', '%', '@', '`', ',',
    ]) && !raw.starts_with("- ")
        && !raw.starts_with("? ")
        && !raw.contains(": ")
        && !raw.ends_with(':')
        && !raw.contains(" #")
    {
        return Ok(raw);
    }
    Err(INVALID.into())
}

fn field(line: &str) -> Result<(&str, &str), String> {
    let (key, raw) = line.split_once(':').ok_or(INVALID)?;
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
        || !(raw.is_empty() || raw.starts_with(' '))
    {
        return Err(INVALID.into());
    }
    Ok((key, raw.trim_start_matches(' ')))
}

fn metadata<'a>(
    lines: &mut Peekable<impl Iterator<Item = (usize, &'a str)>>,
    depth: usize,
    key: &str,
) -> Result<(), String> {
    // Helm's serializer normally aligns the sequence marker with its key.
    // Also accept one extra indentation level, consistently for the entire list.
    let depth = if key != "annotations"
        && lines
            .peek()
            .is_some_and(|(n, s)| *n == depth + 2 && s.starts_with("- "))
    {
        depth + 2
    } else {
        depth
    };
    let mut count = 0;
    let mut fields = BTreeSet::new();
    while let Some(&(indent, line)) = lines.peek() {
        if key == "annotations" {
            if indent != depth + 2 {
                break;
            }
            let (k, v) = field(line)?;
            if !fields.insert(k) || scalar(v)?.is_empty() {
                return Err(INVALID.into());
            }
        } else if indent == depth && line.starts_with("- ") {
            let item = &line[2..];
            if matches!(key, "maintainers" | "dependencies") {
                fields.clear();
                let (k, v) = field(item)?;
                fields.insert(k);
                if scalar(v)?.is_empty() {
                    return Err(INVALID.into());
                }
            } else if scalar(item)?.is_empty() {
                return Err(INVALID.into());
            }
        } else if indent == depth + 2 && count > 0 && matches!(key, "maintainers" | "dependencies")
        {
            let (k, v) = field(line)?;
            if !fields.insert(k) {
                return Err(INVALID.into());
            }
            if key == "dependencies" && k == "tags" && v.is_empty() {
                // One nested list of plain scalars. The tags branch cannot
                // recurse into mappings or another dependency list.
                lines.next();
                metadata(lines, depth + 2, "tags")?;
                continue;
            }
            if scalar(v)?.is_empty() {
                return Err(INVALID.into());
            }
        } else {
            break;
        }
        lines.next();
        count += 1;
    }
    if count == 0 {
        return Err(INVALID.into());
    }
    Ok(())
}

struct Release<'a> {
    label: &'a str,
    created: Option<&'a str>,
}

fn release<'a>(
    lines: &mut Peekable<impl Iterator<Item = (usize, &'a str)>>,
    depth: usize,
    first: &'a str,
    chart: &str,
) -> Result<Release<'a>, String> {
    let mut fields = BTreeSet::new();
    let mut version = None;
    let mut created = None;
    let mut current = Some(first);
    while let Some(line) = current {
        let (k, raw) = field(line)?;
        if !fields.insert(k) {
            return Err(INVALID.into());
        }
        match k {
            "apiVersion" if !matches!(scalar(raw)?, "v1" | "v2") => return Err(INVALID.into()),
            "name" if scalar(raw)? != chart => return Err(INVALID.into()),
            "created" => created = Some(scalar(raw)?),
            "version" => {
                let v = scalar(raw)?;
                if v.len() > 512 {
                    return Err(INVALID.into());
                }
                semver::Version::parse(v.strip_prefix('v').unwrap_or(v)).map_err(|_| INVALID)?;
                version = Some(v);
            }
            "urls" | "sources" | "keywords" | "maintainers" | "dependencies" | "annotations"
                if raw.is_empty() =>
            {
                metadata(lines, depth, k)?
            }
            "urls" => return Err(INVALID.into()),
            "description" if !raw.is_empty() && !raw.starts_with(['\'', '"']) => {
                scalar(raw)?;
                while let Some((_, value)) = lines.next_if(|(indent, _)| *indent == depth + 2) {
                    scalar(value)?;
                }
            }
            _ => {
                scalar(raw)?;
            }
        }
        current = lines
            .next_if(|(indent, _)| *indent == depth)
            .map(|(_, line)| line);
    }
    if !fields.contains("name") || !fields.contains("urls") {
        return Err(INVALID.into());
    }
    Ok(Release {
        label: version.ok_or(INVALID)?,
        created,
    })
}

pub(crate) fn index(body: &[u8], expected: &str) -> Result<Vec<String>, String> {
    scan(body, expected, |_, _| Ok(()))
}

// The inventory requires only labels. Interpret publication dates only when
// requested by a caller, and only for its selected chart.
pub(super) fn scan(
    body: &[u8],
    expected: &str,
    mut observe: impl FnMut(&str, Option<&str>) -> Result<(), &'static str>,
) -> Result<Vec<String>, String> {
    let text = std::str::from_utf8(body).map_err(|_| INVALID)?;
    // Preflight before exposing the iterator. No tree or line table is needed.
    if text
        .lines()
        .enumerate()
        .any(|(n, raw)| n >= 250_000 || raw.len() > 16_384 || raw.chars().any(char::is_control))
    {
        return Err(INVALID.into());
    }
    let mut lines = text
        .lines()
        .filter_map(|raw| {
            let line = raw.trim_start_matches(' ');
            (!line.is_empty() && !line.starts_with('#'))
                .then(|| (raw.len() - line.len(), line.trim_end_matches(' ')))
        })
        .peekable();
    lines.next_if_eq(&(0, "---"));
    if lines.next() != Some((0, "apiVersion: v1")) || lines.next() != Some((0, "entries:")) {
        return Err(INVALID.into());
    }
    let mut charts = BTreeSet::new();
    let mut result = None;
    while let Some((_, line)) = lines.next_if(|(indent, _)| *indent == 2) {
        let (chart, value) = field(line)?;
        if !charts.insert(chart) || chart.contains('/') || !matches!(value, "" | "[]") {
            return Err(INVALID.into());
        }
        let mut versions = BTreeSet::new();
        if value.is_empty() {
            let &(depth, _) = lines.peek().ok_or(INVALID)?;
            if !matches!(depth, 2 | 4) {
                return Err(INVALID.into());
            }
            while let Some((_, item)) =
                lines.next_if(|(indent, item)| *indent == depth && item.starts_with("- "))
            {
                let row = release(&mut lines, depth + 2, &item[2..], chart)?;
                if !versions.insert(row.label) {
                    return Err(INVALID.into());
                }
                if chart == expected {
                    observe(row.label, row.created)?;
                }
            }
            if versions.is_empty() {
                return Err(INVALID.into());
            }
        }
        if chart == expected {
            result = Some(versions.into_iter().map(str::to_owned).collect());
        }
    }
    let mut seen = BTreeSet::new();
    while let Some((depth, line)) = lines.next() {
        let (key, raw) = field(line)?;
        if depth != 0 || !seen.insert(key) {
            return Err(INVALID.into());
        }
        match key {
            "generated" if !scalar(raw)?.is_empty() => {}
            "serverInfo" if raw.is_empty() => {
                let (2, context) = lines.next().ok_or(INVALID)? else {
                    return Err(INVALID.into());
                };
                let ("contextPath", value) = field(context)? else {
                    return Err(INVALID.into());
                };
                if scalar(value)?.is_empty() {
                    return Err(INVALID.into());
                }
            }
            _ => return Err(INVALID.into()),
        }
    }
    result.ok_or_else(|| "approved chart missing from Helm index".into())
}

#[cfg(test)]
mod tests {

    #[test]
    fn dependency_tags_are_only_a_scalar_list_inside_one_dependency() {
        let index = r#"apiVersion: v1
entries:
  demo:
  - apiVersion: v1
    dependencies:
    - name: child
      tags:
      - app
      - service
      version: 0.4.1
    name: demo
    urls:
    - https://example.invalid/demo-1.2.3.tgz
    version: 1.2.3
"#;
        for tags in [
            "      - app\n      - service",
            "        - app\n        - service",
        ] {
            let body = index.replace("      - app\n      - service", tags);
            assert_eq!(super::index(body.as_bytes(), "demo").unwrap(), ["1.2.3"]);
        }
        for bad in [
            "",
            "      - &alias app",
            "      - *alias",
            "      - name: nested",
            "      - app\n      tags:\n      - service",
            "      - app\n        - service",
            "      - app\n      name: replacement",
        ] {
            let body = index.replace("      - app\n      - service", bad);
            assert!(super::index(body.as_bytes(), "demo").is_err());
        }
    }
}
