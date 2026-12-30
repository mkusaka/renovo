//! Literal image declarations and global ARG tag defaults. No Dockerfile evaluation.
use super::{Hit, hit, image_pin};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::LazyLock,
};

mod external;
pub(super) mod types;

pub(super) fn matches(name: &str) -> bool {
    matches!(name, "Dockerfile" | "Containerfile")
        || name.starts_with("Dockerfile.")
        || name.starts_with("Containerfile.")
        || name.ends_with(".Dockerfile")
        || name.ends_with(".Containerfile")
}

const CONTINUATION: &str = r"(?:[\\`][ \t]*\r?\n(?:[ \t]*(?:#[^\r\n]*|[\\`][ \t]*)\r?\n)*[ \t]*)?";

// Keep the platform selector, optional continuation and alias syntax
// identical when identifying registry pins and local stage references.
fn from_pattern(source: &str) -> Regex {
    Regex::new(
        &[
            r"(?i)^[ \t]*FROM[ \t]+",
            CONTINUATION,
            r"(?:--platform=(?:[a-z0-9_./-]+|\$[a-z_][a-z0-9_]*|\$\{[a-z_][a-z0-9_]*\})[ \t]+",
            CONTINUATION,
            r")?",
            source,
            r"(?:[ \t]+AS[ \t]+([a-z0-9_.-]+))?[ \t]*\r?$",
        ]
        .concat(),
    )
    .expect("Dockerfile FROM pattern")
}

static IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    from_pattern(
        r"([a-z0-9_./-]+(?::[0-9]+/[a-z0-9_./-]+)?):(v?[0-9][a-z0-9._-]*|\$(?:[a-z_][a-z0-9_]*|\{[a-z_][a-z0-9_]*\}))",
    )
});

static LOCAL: LazyLock<Regex> = LazyLock::new(|| from_pattern(r"([a-z0-9_.-]+)"));

static WHOLE: LazyLock<Regex> =
    LazyLock::new(|| from_pattern(r"\$([a-z_][a-z0-9_]*|\{[a-z_][a-z0-9_]*\})"));

static ARG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&[
        r"^[ \t]*(?i:ARG)[ \t]+",
        CONTINUATION,
        r"([A-Za-z_][A-Za-z0-9_]{0,127})=(?:",
        r#"([A-Za-z0-9._:/@-]+)|"([A-Za-z0-9._:/@-]+)"|'([A-Za-z0-9._:/@-]+)'|"#,
        r#"\$\{([A-Za-z_][A-Za-z0-9_]{0,127}):-(?:([A-Za-z0-9._:/-]+)|"([A-Za-z0-9._:/-]+)")\}"#,
        r")[ \t]*\r?$",
    ].concat()).expect("Dockerfile ARG pattern")
});

fn syntax(content: &str) -> Option<(&str, &str)> {
    // The frontend directive is recognized only on the first physical
    // line. Other comments must never become editable registry references.
    let line = content.lines().next()?.strip_prefix('#')?;
    let (key, value) = line.split_once('=')?;
    if !key.trim_matches([' ', '\t']).eq_ignore_ascii_case("syntax") {
        return None;
    }
    external::pin(value.trim_matches([' ', '\t']))
}

struct Binding<'a> {
    key: &'a str,
    whole: bool,
}

struct Argument<'a> {
    span: Range<usize>,
    image: Option<&'a str>,
    whole: bool,
    self_default: bool,
    references: usize,
    tokens: usize,
}

/// Bind only global literal defaults that have no other use in the file.
/// Count bare identifier tokens too, so a stage-local ARG, shadowing or
/// indirect use invalidates the binding without evaluating any instructions.
fn arguments<'a>(
    content: &'a str,
    visit: &mut impl FnMut(&'a str, Range<usize>, Option<Binding<'a>>) -> Result<(), String>,
) -> Result<(), String> {
    if !content.contains('$') {
        return Ok(());
    }
    let mut args = BTreeMap::new();
    let mut offset = 0;
    for line in stage_lines(content) {
        let base = offset;
        offset += line.len();
        let instruction = line.trim();
        if instruction.is_empty() || instruction.starts_with('#') {
            continue;
        }
        if !instruction
            .split_ascii_whitespace()
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("ARG"))
        {
            break;
        }
        if let Some(captures) = ARG.captures(line.trim_end_matches('\n')) {
            let key = captures.get(1).ok_or("missing argument name")?.as_str();
            // A self-default contributes one more occurrence of the key.
            // It cannot refer to a different argument or supply a partial tag.
            let fallback = captures.get(5);
            if fallback.is_some_and(|name| name.as_str() != key) {
                continue;
            }
            let tag = captures
                .get(2)
                .or_else(|| captures.get(3))
                .or_else(|| captures.get(4))
                .or_else(|| captures.get(6))
                .or_else(|| captures.get(7))
                .ok_or("missing argument value")?;
            // Never infer an image version from proxy or platform build args.
            // Classify the declaration without changing its identity.
            // Docker substitutes argument references case-sensitively.
            let suffix = key.rsplit('_').next().unwrap_or(key);
            let version = suffix.eq_ignore_ascii_case("version");
            let whole =
                key.eq_ignore_ascii_case("base") || suffix.eq_ignore_ascii_case("image") || version;
            let (image, start) = if whole && tag.as_str().contains(':') {
                let Some((name, version)) = external::pin(tag.as_str()) else {
                    continue;
                };
                if !crate::custom::docker_repository(name) {
                    continue;
                }
                (Some(name), tag.end() - version.len())
            } else if (version
                || suffix.eq_ignore_ascii_case("tag")
                || key.eq_ignore_ascii_case("variant"))
                && fallback.is_none()
                && image_pin(tag.as_str())
            {
                (None, tag.start())
            } else {
                continue;
            };
            if args.len() >= 64 {
                return Err("too many Dockerfile image arguments".into());
            }
            args.insert(
                key,
                Argument {
                    span: base + start..base + tag.end(),
                    image,
                    whole: image.is_some(),
                    self_default: fallback.is_some(),
                    references: 0,
                    tokens: 0,
                },
            );
        }
    }
    if args.is_empty() {
        return Ok(());
    }
    let mut continuation = false;
    for command in stage_lines(content) {
        let line = command.trim_end_matches('\n');
        let instruction = line.trim();
        if instruction.starts_with('#') {
            continue;
        }
        continuation |= instruction.ends_with(['\\', '`']);
        for token in line
            .lines()
            .filter(|part| !part.trim_start().starts_with('#'))
            .flat_map(|part| part.split(|c: char| !c.is_ascii_alphanumeric() && c != '_'))
        {
            if let Some(arg) = args.get_mut(token) {
                arg.tokens += 1;
            }
        }
        if line.contains(":$")
            && let Some(captures) = IMAGE.captures(line)
            && let Some(key) = captures[2].strip_prefix('$')
            && let Some(arg) = args.get_mut(key.trim_matches(['{', '}']))
        {
            let image = captures.get(1).ok_or("missing image")?.as_str();
            if arg.whole || arg.image.replace(image).is_some_and(|old| old != image) {
                return Err("shared Dockerfile image argument".into());
            }
            arg.references += 1;
        } else if line.contains('$')
            && let Some(caps) = WHOLE.captures(line)
            && let Some(arg) = args.get_mut(caps[1].trim_matches(['{', '}']))
            && arg.whole
        {
            arg.references += 1;
        }
    }

    // Rewrite each declaration once, in source order, before literal stages.
    let mut ordered: Vec<_> = args
        .into_iter()
        .filter(|(_, arg)| arg.references != 0)
        .filter_map(|(key, arg)| arg.image.map(|image| (image, key, arg)))
        .collect();
    ordered.sort_unstable_by_key(|(_, _, arg)| arg.span.start);
    for (image, key, arg) in ordered {
        if continuation || arg.tokens != arg.references + 1 + usize::from(arg.self_default) {
            return Err("ambiguous Dockerfile image argument".into());
        }
        visit(
            image,
            arg.span,
            Some(Binding {
                key,
                whole: arg.whole,
            }),
        )?;
    }
    Ok(())
}

// A custom escape is valid only first or directly after syntax.
// Preserve the previous hold for duplicate or malformed directives.
fn escape_marker(content: &str) -> Option<&'static str> {
    let mut allowed = true;
    let mut marker = "\\";
    for (i, line) in content
        .lines()
        .map_while(|s| s.trim_start().strip_prefix('#'))
        .enumerate()
    {
        let (key, value) = line.split_once('=').unwrap_or(("", ""));
        let key = key.trim();
        if key.eq_ignore_ascii_case("escape") {
            if !allowed {
                return None;
            }
            marker = match value.trim() {
                "`" => "`",
                "\\" => "\\",
                _ => return None,
            };
        }
        allowed = i == 0 && key.eq_ignore_ascii_case("syntax") && !value.trim().is_empty();
    }
    Some(marker)
}

fn stage_lines(content: &str) -> impl Iterator<Item = &str> {
    let mut marker = escape_marker(content);
    // Do not partially interpret a custom-escaped file if other commands
    // also need unfolding. An independent syntax directive remains eligible.
    if marker == Some("`")
        && joined_lines(content, marker).any(|line| {
            !line.trim_start().starts_with('#') && line.trim_end().ends_with(['\\', '`'])
        })
    {
        marker = None;
    }
    joined_lines(content, marker)
}

/// Join a FROM operand or one literal ARG assignment. Keep the original
/// byte offsets, including CRLF and intervening comments.
/// Never join an arbitrary shell command or consume an unrecognized line.
fn joined_lines<'a>(
    content: &'a str,
    marker: Option<&'static str>,
) -> impl Iterator<Item = &'a str> {
    let mut lines = content.split_inclusive('\n');
    let mut offset = 0;
    std::iter::from_fn(move || {
        let line = lines.next()?;
        let start = offset;
        offset += line.len();
        let Some(prefix) = marker.and_then(|m| line.trim_end().strip_suffix(m)) else {
            return Some(line);
        };
        let arg = prefix.trim().eq_ignore_ascii_case("arg");
        let from = prefix
            .split_ascii_whitespace()
            .next()
            .is_some_and(|op| op.eq_ignore_ascii_case("from"));
        if arg || from {
            let mut end = offset;
            for (index, next) in lines.clone().take(8).enumerate() {
                end += next.len();
                if next.trim_start().starts_with('#') || Some(next.trim()) == marker {
                    continue;
                }
                let joined = &content[start..end];
                let command = joined.trim_end_matches('\n');
                let valid = if arg {
                    ARG.is_match(command)
                } else {
                    IMAGE.is_match(command) || LOCAL.is_match(command) || WHOLE.is_match(command)
                };
                if valid {
                    lines.nth(index)?;
                    offset = end;
                    return Some(joined);
                }
                break;
            }
        }
        Some(line)
    })
}

fn stages<'a>(
    content: &'a str,
    mut visit: impl FnMut(&'a str, Range<usize>, Option<Binding<'a>>) -> Result<(), String>,
) -> Result<(), String> {
    // Parse without the leading UTF-8 marker, but return byte offsets in
    // the original snapshot even for the first directive or argument.
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let shift = content.len() - body.len();
    let mut visit = |name: &'a str, span: Range<usize>, binding| {
        let adjusted = span.start + shift..span.end + shift;
        visit(name, adjusted, binding)
    };
    let content = body;
    let frontend = syntax(content);
    if let Some((name, tag)) = frontend {
        let start = tag.as_ptr().addr() - content.as_ptr().addr();
        visit(name, start..start + tag.len(), None)?;
    }
    let mut visit = |name: &'a str, span, binding| {
        if frontend.is_some_and(|(image, _)| image == name) {
            return Err("ambiguous Dockerfile frontend and stage image".into());
        }
        visit(name, span, binding)
    };
    arguments(content, &mut visit)?;
    let mut offset = 0;
    let mut continued = false;
    let mut aliases = BTreeSet::new();
    let mut in_stage = false;
    for line in stage_lines(content) {
        let base = offset;
        offset += line.len();
        let instruction = line.trim();
        if instruction.is_empty() || instruction.starts_with('#') {
            continue;
        }
        // An embedded script can contain arbitrary text that looks like
        // another stage. Reject the whole file until we parse heredoc bodies.
        if line.contains("<<") {
            return Err("Dockerfile heredocs are unsupported".into());
        }
        let continuation = continued;
        continued = instruction.ends_with(['\\', '`']);
        if continuation || continued {
            continue;
        }
        if instruction
            .split_ascii_whitespace()
            .next()
            .is_some_and(|op| op.eq_ignore_ascii_case("from"))
        {
            in_stage = true;
            let command = line.trim_end_matches('\n');
            if let Some(local) = LOCAL.captures(command).or_else(|| WHOLE.captures(command)) {
                if let Some(alias) = local.get(2)
                    && !aliases.insert(alias.as_str().to_ascii_lowercase())
                {
                    return Err("duplicate Dockerfile stage name".into());
                }
                continue;
            }
        }
        if let Some(captures) = IMAGE.captures(line.trim_end_matches('\n')) {
            if let Some(alias) = captures.get(3)
                && !aliases.insert(alias.as_str().to_ascii_lowercase())
            {
                return Err("duplicate Dockerfile stage name".into());
            }
            let name = captures.get(1).ok_or("missing image")?.as_str();
            let tag = captures.get(2).ok_or("missing tag")?;
            if image_pin(tag.as_str()) {
                visit(name, base + tag.start()..base + tag.end(), None)?;
            }
        } else if in_stage
            && let Ok(Some(source)) = external::reference(line)
            && let Some((name, tag)) = external::pin(source)
        {
            // The tag is borrowed directly from this line. Its spelling
            // may also appear in a preceding flag or the command itself.
            let start = base + (tag.as_ptr().addr() - line.as_ptr().addr());
            visit(name, start..start + tag.len(), None)?;
        }
    }
    Ok(())
}

pub(super) fn locate(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut tags = BTreeMap::new();
    let mut hits = Vec::new();
    stages(content, |name, span, _| {
        let tag = &content[span.clone()];
        match tags.insert(name, tag) {
            Some(previous) if previous != tag => return Err("mixed Dockerfile stage tags".into()),
            Some(_) => {}
            None => hits.push(hit(file, content, ("dockerfile", "docker"), name, span)),
        }
        Ok(())
    })?;
    Ok(hits)
}

/// Called after exact identity and tag validation. Stream unchanged bytes
/// once, even if a tag grows and later source offsets would otherwise move.
pub(super) fn rewrite(
    content: &str,
    image: &str,
    current: &str,
    prefix: &str,
    next: &str,
) -> Result<String, String> {
    let mut out = String::with_capacity(content.len());
    let mut offset = 0;
    stages(content, |name, span, _| {
        if name == image && &content[span.clone()] == current {
            out.push_str(&content[offset..span.start + prefix.len()]);
            out.push_str(next);
            offset = span.end;
        }
        Ok(())
    })?;
    if offset == 0 {
        return Err("missing Dockerfile stage".into());
    }
    out.push_str(&content[offset..]);
    Ok(out)
}
