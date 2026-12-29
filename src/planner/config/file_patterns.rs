//! Lower one literal whole-segment minimatch alternative to a globset union.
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
        if (!before.is_empty() && !before.ends_with('/'))
            || (!after.is_empty() && !after.starts_with('/'))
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
