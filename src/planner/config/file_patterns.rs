//! Lower literal minimatch alternatives in distinct segments to globset unions.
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
        let literal = |b: u8| b.is_ascii_alphanumeric() || b"._-@+".contains(&b);
        // Each segment can contain at most one union. Bound the product,
        // even though no list of expanded paths is materialized here.
        let mut combinations = 1;
        let mut output = String::with_capacity(pattern.len());
        if pattern.starts_with('!') {
            output.push('!');
        }
        for (index, segment) in glob.split('/').enumerate() {
            if index > 0 {
                output.push('/');
            }
            let Some((prefix, tail)) = segment.split_once("@(") else {
                // A source selector can contain an HTTPS scheme or port.
                if !segment.bytes().all(|b| literal(b) || b"*?:".contains(&b)) {
                    return Err(UNSUPPORTED.into());
                }
                output.push_str(segment);
                continue;
            };
            let (arms, suffix) = tail.split_once(')').ok_or(UNSUPPORTED)?;
            let count = arms.split('|').count();
            if !prefix.bytes().chain(suffix.bytes()).all(literal)
                || !(2..=32).contains(&count)
                || arms.split('|').any(|arm| {
                    !(1..=128).contains(&arm.len())
                        || matches!(arm, "." | "..")
                        || !arm.bytes().all(literal)
                })
            {
                return Err(UNSUPPORTED.into());
            }
            combinations *= count;
            if combinations > 32 {
                return Err(UNSUPPORTED.into());
            }
            output.push_str(prefix);
            output.push('{');
            output.push_str(&arms.replace('|', ","));
            output.push('}');
            output.push_str(suffix);
        }
        *pattern = output;
    }
    Ok(())
}
