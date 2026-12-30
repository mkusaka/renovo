//! Read-only comparison against historical Docker numeric ordering.
//! Keep this out of planning and patching. The reference can prefer
//! overlong tags, and rounded numbers can hide a real update.
use super::versioning::DockerMarker;
use serde::de::{Deserialize, DeserializeSeed, Deserializer, Error, SeqAccess, Visitor};
use std::{cmp::Ordering, fmt, io::Read};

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

fn literal(value: &str) -> bool {
    (1..=512).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

// Borrow the current and leading tags directly from the request. Even
// rejected pages never allocate a list proportional to the candidate count.
struct Candidates<'a>(Tag<'a>);

impl<'de> DeserializeSeed<'de> for Candidates<'de> {
    type Value = Option<usize>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Candidates<'de> {
    type Value = Option<usize>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Docker tag list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut best = self.0;
        let mut winner = None;
        let mut index = 0;
        while let Some(raw) = seq.next_element::<&str>()? {
            if index == 16384 || !literal(raw) {
                return Err(A::Error::custom(INVALID));
            }
            if let Some(tag) = Tag::parse(raw)
                && tag.components == best.components
                && tag.flavor == best.flavor
            {
                // Equality cannot upgrade the current tag. Once a winner
                // exists the last spelling of an equal release takes priority.
                let order = tag.cmp(&best);
                if order.is_gt() || (order.is_eq() && winner.is_some()) {
                    winner = Some(index);
                    best = tag;
                }
            }
            index += 1;
        }
        Ok(winner)
    }
}

struct Page;
struct Position(Option<usize>);

impl<'de> Deserialize<'de> for Position {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_tuple(2, Page)
    }
}

impl<'de> Visitor<'de> for Page {
    type Value = Position;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("current tag and candidates")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Position, A::Error> {
        let current = seq
            .next_element::<&str>()?
            .filter(|tag| literal(tag))
            .and_then(Tag::parse)
            .ok_or_else(|| A::Error::custom(INVALID))?;
        seq.next_element_seed(Candidates(current))?
            .map(Position)
            .ok_or_else(|| A::Error::custom(INVALID))
    }
}

struct Pages;

impl<'de> Visitor<'de> for Pages {
    type Value = Vec<Option<usize>>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Docker ordering pages")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut positions = Vec::new();
        while let Some(Position(index)) = seq.next_element()? {
            if positions.len() == 4096 {
                return Err(A::Error::custom(INVALID));
            }
            positions.push(index);
        }
        if positions.is_empty() {
            return Err(A::Error::custom(INVALID));
        }
        Ok(positions)
    }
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
    let mut decoder = serde_json::Deserializer::from_slice(&buf);
    let positions = decoder.deserialize_seq(Pages).map_err(|_| INVALID)?;
    decoder.end().map_err(|_| INVALID)?;
    Ok(positions)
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
        let page = format!(r#"[["1",["{}"]]]"#, "9".repeat(512));
        assert_eq!(inspect(page.as_bytes()), Ok(vec![Some(0)]));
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
        let page = format!(r#"[["1",["{}"]]]"#, "1".repeat(513));
        assert_eq!(inspect(page.as_bytes()), Err(INVALID));
        assert_eq!(inspect(std::io::repeat(b' ')), Err(INVALID));
    }

    #[test]
    fn exact_limits_and_last_equal_candidate() {
        let candidates = |n| format!(r#"[["1",[{}"02"]]]"#, r#""2","#.repeat(n));
        assert_eq!(inspect(candidates(16383).as_bytes()), Ok(vec![Some(16383)]));
        assert_eq!(inspect(candidates(16384).as_bytes()), Err(INVALID));
        let pages = |n| format!(r#"[{}["1",[]]]"#, r#"["1",["01"]],"#.repeat(n));
        assert_eq!(inspect(pages(4095).as_bytes()), Ok(vec![None; 4096]));
        assert_eq!(inspect(pages(4096).as_bytes()), Err(INVALID));
        for bad in [
            r#"[["1"]]"#,
            r#"[["1",[]]][]"#,
            r#"[["1",["2","bad/tag"]]]"#,
        ] {
            assert_eq!(inspect(bad.as_bytes()), Err(INVALID));
        }
    }
}
