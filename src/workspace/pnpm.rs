//! Read literal package lists with an optional default catalog. Other YAML
//! remains a marker that blocks independent lock jobs, never an authorization to run pnpm.
pub(super) mod importers;
use super::{Declaration, MAX_PATTERNS, MAX_RAW_PATTERN};
use semver::Version;
use std::collections::BTreeSet;
use std::iter::Peekable;

fn scalar(item: &str) -> Option<&str> {
    let raw = item.trim();
    let quote = raw.chars().next().filter(|&c| matches!(c, '\'' | '"'));
    let value = if let Some(quote) = quote {
        raw.strip_prefix(quote)?.strip_suffix(quote)?
    } else {
        if raw.starts_with(['!', '*', '@', '?']) {
            return None;
        }
        raw
    };
    Some(value)
}

pub(super) fn literal(item: &str) -> Option<&str> {
    let value = scalar(item)?;
    let path = value.strip_prefix('!').unwrap_or(value);
    if path.is_empty()
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._@/*?+-".contains(&c))
    {
        return None;
    }
    Some(value)
}

fn patterns<'a>(items: impl Iterator<Item = &'a str>) -> Result<Option<Declaration>, String> {
    let mut members = Vec::new();
    let mut exclusions = false;
    for item in items {
        let Some(raw) = literal(item) else {
            return Ok(None);
        };
        if raw.len() > MAX_RAW_PATTERN || members.len() == MAX_PATTERNS {
            return Err("workspace declaration limit exceeded".into());
        }
        if raw.starts_with('!') {
            if members.is_empty() {
                return Ok(None);
            }
            exclusions = true;
        } else if exclusions {
            return Ok(None);
        }
        members.push(raw.to_owned());
    }
    Ok((!members.is_empty()).then_some(Declaration {
        members,
        pnpm: true,
        ..Declaration::default()
    }))
}

// Only whitespace-delimited comments are separators. A hash in a quoted
// selector leaves an unmatched quote or invalid literal and fails closed.
fn content(line: &str) -> &str {
    let Some((before, _)) = line.split_once('#') else {
        return line.trim_end();
    };
    if before.is_empty() || before.ends_with([' ', '\t']) {
        before.trim_end()
    } else {
        line.trim_end()
    }
}

// A flat catalog cannot affect package selection. Check the complete
// section so an unknown setting or alias cannot hide among its entries.
fn catalog<'a>(lines: &mut Peekable<impl Iterator<Item = &'a str>>) -> Option<()> {
    let mut names = BTreeSet::new();
    while let Some(line) = lines.next_if(|s| s.starts_with("  ")) {
        let (key, value) = line[2..].split_once(": ")?;
        let name = scalar(key)?;
        let valid = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        };
        let package = if let Some(scoped) = name.strip_prefix('@') {
            let (scope, package) = scoped.split_once('/')?;
            valid(scope) && valid(package)
        } else {
            valid(name)
        };
        if key.starts_with(char::is_whitespace)
            || !package
            || name.len() > 214
            || names.len() == MAX_PATTERNS
            || !names.insert(name)
        {
            return None;
        }
        let pin = scalar(value)?;
        if pin.len() > 96 {
            return None;
        }
        Version::parse(pin.strip_prefix(['^', '~', '=']).unwrap_or(pin)).ok()?;
    }
    (!names.is_empty()).then_some(())
}

// These policy scalars do not change package selection. Recognizing them
// here never applies a policy or grants permission to install dependencies.
fn policy_tail<'a>(lines: impl Iterator<Item = &'a str>) -> bool {
    let mut keys = BTreeSet::new();
    for line in lines {
        let Some((key, value)) = line.split_once(": ") else {
            return false;
        };
        let valid = match key {
            "minimumReleaseAge" => {
                (value == "0" || !value.starts_with(['0', '+'])) && value.parse::<u32>().is_ok()
            }
            "minimumReleaseAgeStrict" | "strictDepBuilds" | "blockExoticSubdeps" => value == "true",
            "trustPolicy" => value == "no-downgrade",
            _ => false,
        };
        if !valid || !keys.insert(key) {
            return false;
        }
    }
    true
}

pub(super) fn read(source: &str) -> Result<Option<Declaration>, String> {
    let mut lines = source
        .lines()
        .map(content)
        .filter(|s| !s.is_empty())
        .peekable();
    let catalog_first = lines.next_if_eq(&"catalog:").is_some();
    if catalog_first && catalog(&mut lines).is_none() {
        return Ok(None);
    }
    let Some(value) = lines.next().and_then(|s| s.strip_prefix("packages:")) else {
        return Ok(None);
    };
    let spec = if value.is_empty() {
        let prefix = match lines.peek() {
            Some(line) if line.starts_with("- ") => "- ",
            _ => "  - ",
        };
        let items = std::iter::from_fn(|| {
            let line = lines.next_if(|s| s.starts_with(prefix))?;
            line.strip_prefix(prefix)
        });
        patterns(items)?
    } else {
        if !value.starts_with(' ') {
            return Ok(None);
        }
        let Some(list) = value.trim().strip_prefix('[') else {
            return Ok(None);
        };
        let Some(list) = list.strip_suffix(']') else {
            return Ok(None);
        };
        let list = list.trim_end();
        patterns(list.strip_suffix(',').unwrap_or(list).split(','))?
    };
    let trailing = !catalog_first && lines.next_if_eq(&"catalog:").is_some();
    if trailing && catalog(&mut lines).is_none() {
        return Ok(None);
    }
    Ok(if policy_tail(lines) { spec } else { None })
}

#[cfg(test)]
mod tests {
    use super::{MAX_PATTERNS, read};

    #[test]
    fn partial_catalogs_never_establish_membership() -> Result<(), String> {
        use std::fmt::Write;
        let mut yaml = String::from("packages: ['apps/*']\ncatalog:\n");
        for i in 0..MAX_PATTERNS {
            writeln!(yaml, "  package-{i}: 1.0.0").unwrap();
        }
        assert!(read(&yaml)?.is_some());
        yaml.push_str("  extra: 1.0.0\n");
        assert!(read(&yaml)?.is_none());
        Ok(())
    }
}
