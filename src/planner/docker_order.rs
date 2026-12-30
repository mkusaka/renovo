//! Read-only comparison against historical Docker numeric ordering.
//! Keep this out of planning and patching. The reference can prefer
//! overlong tags, and rounded numbers can hide a real update.
use super::versioning::DockerMarker;
use std::{cmp::Ordering, io::Read};

const INVALID: &str = "invalid Docker ordering request";
const LIMIT: u64 = 1024 * 1024;

struct Tag<'a> {
    numeric: &'a str,
    marker: &'a str,
    flavor: &'a str,
    components: usize,
}

impl<'a> Tag<'a> {
    fn parse(raw: &'a str) -> Option<Self> {
        if (7..=40).contains(&raw.len())
            && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            && raw.bytes().any(|b| !b.is_ascii_digit())
        {
            return None;
        }
        let tag = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
        let (body, flavor) = tag.split_once('-').unwrap_or((tag, ""));
        let (numeric, marker) = body.split_at(
            body.find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(body.len()),
        );
        if marker.contains('.') || numeric.split('.').any(str::is_empty) {
            return None;
        }
        Some(Self {
            numeric,
            marker,
            flavor,
            components: numeric.split('.').count(),
        })
    }

    fn cmp(&self, other: &Self) -> Ordering {
        // Only nonnegative decimal components reach this point. Positive
        // IEEE 754 bit patterns preserve order, including ties and infinity.
        let number = |s: &str| s.parse::<f64>().expect("validated decimal").to_bits();
        self.numeric
            .split('.')
            .map(number)
            .cmp(other.numeric.split('.').map(number))
            .then_with(|| DockerMarker(self.marker).cmp(&DockerMarker(other.marker)))
    }
}

fn winner(current: &str, releases: &[&str]) -> Result<Option<usize>, &'static str> {
    for value in std::iter::once(&current).chain(releases) {
        if value.is_empty()
            || value.len() > 512
            || !value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(INVALID);
        }
    }
    let current = Tag::parse(current).ok_or(INVALID)?;
    Ok(releases
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, Tag::parse(s)?)))
        .filter(|(_, t)| {
            t.components == current.components
                && t.flavor == current.flavor
                && t.cmp(&current).is_gt()
        })
        .max_by(|(_, a), (_, b)| a.cmp(b))
        .map(|(i, _)| i))
}

/// Read up to 1 MiB of literal tag pairs, returning only zero-based indices.
/// Borrow tag bytes from the request. JSON escapes are outside this format.
pub fn inspect(input: impl Read) -> Result<Vec<Option<usize>>, &'static str> {
    let mut buf = Vec::new();
    input
        .take(LIMIT + 1)
        .read_to_end(&mut buf)
        .map_err(|_| INVALID)?;
    if buf.len() as u64 > LIMIT {
        return Err(INVALID);
    }
    let pages: Vec<(&str, Vec<&str>)> = serde_json::from_slice(&buf).map_err(|_| INVALID)?;
    if pages.is_empty() || pages.len() > 4096 || pages.iter().any(|(_, tags)| tags.len() > 16384) {
        return Err(INVALID);
    }
    pages.iter().map(|(c, r)| winner(c, r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_indices_preserve_response_order_and_rounding() {
        let data = br#"[["9007199254740992",["9007199254740993"]],
            ["1",["9007199254740993","9007199254740992"]],
            ["v1.0-alpine",["2","1.1","1.2-alpine","1.3-ALPINE"]],
            ["1",["123abcd","2rc1","2","2RC1"]]]"#;
        assert_eq!(
            inspect(&data[..]),
            Ok(vec![None, Some(1), Some(2), Some(2)])
        );
        assert_eq!(winner("1", &[&"9".repeat(512)]), Ok(Some(0)));
    }

    #[test]
    fn rejects_unsupported_requests_before_reporting_positions() {
        for request in [
            r#"[]"#,
            r#"[["1",[],0]]"#,
            r#"[["1",["2"]],["bad",[]]]"#,
            r#"[["1",["private/path"]]]"#,
            r#"[["1",["\u0032"]]]"#,
        ] {
            assert_eq!(inspect(request.as_bytes()), Err(INVALID));
        }
        assert_eq!(winner("1", &[&"1".repeat(513)]), Err(INVALID));
        assert_eq!(inspect(std::io::repeat(b' ')), Err(INVALID));
    }
}
