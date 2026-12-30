//! One pinned projection, with no dynamic expression evaluation.
use super::{Hit, JSON_MANAGER, Spec, json};
use std::borrow::Cow;

pub(crate) const EXPRESSION: &str = r#"{"currentValue": $split($."$schema",("/"))[-2]}"#;
const PACKAGE: &str = "@biomejs/biome";

pub(super) fn recognizes(spec: &Spec) -> bool {
    spec.custom_type == "jsonata"
        && spec.dep_name_template.as_deref() == Some(PACKAGE)
        && spec.package_name_template.is_none()
        && spec.datasource_template.as_deref() == Some("npm")
        && matches!(spec.match_strings.as_slice(), [expr] if expr == EXPRESSION)
}

// Mask comments and trailing commas with spaces. Never change byte offsets
// or allocate a second document for ordinary JSON. Serde still validates
// string escapes, object keys, numbers and every structural delimiter.
fn mask(text: &str) -> Result<Cow<'_, str>, String> {
    let bytes = text.as_bytes();
    let mut out = Cow::Borrowed(bytes);
    let mut comma = None;
    let mut quoted = false;
    let mut previous = None;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        if quoted {
            match ch {
                b'\\' => i += 1,
                b'"' => quoted = false,
                _ => {}
            }
        } else if ch == b'/' && matches!(bytes.get(i + 1), Some(b'/' | b'*')) {
            let start = i;
            i += 2;
            if bytes[start + 1] == b'/' {
                while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                    i += 1;
                }
            } else {
                let end = text[i..].find("*/").ok_or("unterminated JSON comment")?;
                i += end + 2;
            }
            out.to_mut()[start..i].fill(b' ');
            continue;
        } else if !matches!(ch, b' ' | b'\t' | b'\r' | b'\n') {
            if matches!(ch, b'}' | b']')
                && let Some(pos) = comma
            {
                out.to_mut()[pos] = b' ';
            }
            comma =
                (ch == b',' && !matches!(previous, None | Some(b'{' | b'[' | b','))).then_some(i);
            previous = Some(ch);
            quoted = ch == b'"';
        }
        i += 1;
    }
    match out {
        Cow::Borrowed(_) => Ok(Cow::Borrowed(text)),
        Cow::Owned(data) => String::from_utf8(data)
            .map(Cow::Owned)
            .map_err(|_| "invalid JSON text".into()),
    }
}

pub(super) fn collect(file: &str, content: &str, hits: &mut Vec<Hit>) -> Result<(), String> {
    if content.len() > 1024 * 1024 {
        return Err("custom JSON exceeds limit".into());
    }
    let doc = mask(content)?;
    let json::Node::Object(fields) = json::parse(&doc)? else {
        return Err("expected Biome configuration object".into());
    };
    let Some(field) = fields.get("$schema") else {
        return Ok(());
    };
    let json::Node::Text(Cow::Borrowed(url)) = field else {
        return Err("expected literal Biome schema".into());
    };
    let Some(version) = url
        .strip_prefix("https://biomejs.dev/schemas/")
        .and_then(|tail| tail.strip_suffix("/schema.json"))
    else {
        return Ok(());
    };
    // Hit::new performs the one SemVer parse. Schema URLs do not
    // permit the extra range or version prefixes of generic hits.
    if hits.len() >= 4096 || !version.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return Err("invalid Biome schema version".into());
    }
    let start = (version.as_ptr() as usize)
        .checked_sub(doc.as_ptr() as usize)
        .ok_or("invalid schema span")?;
    let end = start
        .checked_add(version.len())
        .ok_or("invalid schema span")?;
    if content.get(start..end) != Some(version) {
        return Err("invalid schema span".into());
    }
    hits.push(Hit::new(
        JSON_MANAGER,
        file,
        PACKAGE.into(),
        "npm".into(),
        version,
        start..end,
        false,
    )?);
    Ok(())
}
