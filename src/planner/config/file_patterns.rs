//! Lower one literal minimatch alternative within a segment to a globset union.
//! No expansion into separate rules or per-dependency allocations.
use serde_json::Value;

fn has_operator(pattern: &str) -> bool {
    let mut bytes = pattern.bytes().peekable();
    let mut class = false;
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'[' => class = true,
            b']' => class = false,
            b'@' | b'+' | b'*' | b'?' | b'!' if !class && bytes.peek() == Some(&b'(') => {
                return true;
            }
            _ => {}
        }
    }
    false
}

const UNSUPPORTED: &str = "unsupported matchFileNames extglob";

pub(super) fn normalize(patterns: &mut [Value]) -> Result<(), String> {
    for item in patterns {
        let Value::String(pattern) = item else {
            return Err("invalid matchFileNames entry".into());
        };
        let glob = pattern.strip_prefix('!').unwrap_or(pattern);
        if !glob.contains('(') || glob.starts_with('/') || !has_operator(glob) {
            continue;
        }
        if glob.len() > 4096 {
            return Err(UNSUPPORTED.into());
        }
        let (before, tail) = glob.split_once("@(").ok_or(UNSUPPORTED)?;
        let (arms, after) = tail.split_once(')').ok_or(UNSUPPORTED)?;
        let literal = |b: u8| b.is_ascii_alphanumeric() || b"._-@+".contains(&b);
        // Literal affixes stay outside the union: foo-@(a|b)-client
        // becomes foo-{a,b}-client. Other segments can still use globs.
        let prefix = before.rsplit_once('/').map_or(before, |(_, part)| part);
        let suffix = after.split_once('/').map_or(after, |(part, _)| part);
        if !prefix.bytes().chain(suffix.bytes()).all(literal)
            || !before
                .bytes()
                .chain(after.bytes())
                .all(|b| literal(b) || b"/*?".contains(&b))
            || !(2..=32).contains(&arms.split('|').count())
            || arms.split('|').any(|arm| {
                !(1..=128).contains(&arm.len())
                    || matches!(arm, "." | "..")
                    || !arm.bytes().all(literal)
            })
        {
            return Err(UNSUPPORTED.into());
        }
        // Keep the optional leading negation outside the union. Splitting a
        // negative into positive patterns would reverse its meaning.
        let start = pattern.len() - tail.len() - 2;
        let end = pattern.len() - after.len();
        pattern.replace_range(start..end, &format!("{{{}}}", arms.replace('|', ",")));
    }
    Ok(())
}
