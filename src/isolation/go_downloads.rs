//! The public download list includes file manifests. Read only the
//! release header and discard artifacts without constructing a JSON tree.
use serde::Deserialize;
use serde::de::{Deserializer, Error, SeqAccess, Visitor};
use std::fmt;

const INVALID: &str = "invalid Go download catalog";

#[derive(Deserialize)]
struct Header<'a> {
    version: &'a str,
    stable: bool,
}

#[derive(Deserialize)]
struct Row<'a>(#[serde(borrow, deserialize_with = "crate::unique_json::object")] Header<'a>);

struct Catalog;

impl<'de> Visitor<'de> for Catalog {
    type Value = Vec<String>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("current Go downloads")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
        let mut versions = Vec::new();
        while let Some(Row(header)) = rows.next_element()? {
            if !header.stable {
                continue;
            }
            let version = header
                .version
                .strip_prefix("go")
                .filter(|value| {
                    value.len() <= 64 && value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                })
                .filter(|value| semver::Version::parse(value).is_ok())
                .ok_or_else(|| A::Error::custom(INVALID))?;
            if versions.len() == 64 {
                return Err(A::Error::custom(INVALID));
            }
            versions.push(version.to_owned());
        }
        versions.sort_unstable();
        if versions.is_empty() || versions.windows(2).any(|w| w[0] == w[1]) {
            return Err(A::Error::custom(INVALID));
        }
        Ok(versions)
    }
}

pub(super) fn releases(body: &[u8]) -> Result<Vec<String>, String> {
    let mut decoder = serde_json::Deserializer::from_slice(body);
    let names = decoder.deserialize_seq(Catalog).map_err(|_| INVALID)?;
    decoder.end().map_err(|_| INVALID)?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_stable_headers_contribute() {
        let body = br#"[
            {"version":"go1.27.5","stable":true,"files":[{"version":"go9.0.0"}]},
            {"version":"go1.28rc1","stable":false},
            {"version":"go2.0.0","stable":false},
            {"stable":true,"version":"go1.26.7"}
        ]"#;
        assert_eq!(releases(body).unwrap(), ["1.26.7", "1.27.5"]);
    }

    #[test]
    fn incomplete_or_ambiguous_catalogs_hold_the_whole_job() {
        for raw in [
            r#"[]"#,
            r#"[{"version":"go1.0.0","stable":false}]"#,
            r#"[{"version":"go1.2.3","stable":true},{"version":"go1.2.4"}]"#,
            r#"[{"version":"go1.2.3","stable":true,"stable":false}]"#,
            r#"[{"version":"go1.2.3","version":"go1.2.4","stable":true}]"#,
            r#"[["go1.2.3",true]]"#,
            r#"[{"version":"go1.2.3","stable":true}]{}"#,
        ] {
            assert!(releases(raw.as_bytes()).is_err());
        }
        for version in [
            "1.2.3",
            "go1.2",
            "go1.2.3+local",
            "go1.2.3-beta",
            "go01.2.3",
        ] {
            let raw = format!(r#"[{{"version":"{version}","stable":true}}]"#);
            assert!(releases(raw.as_bytes()).is_err());
        }
    }

    #[test]
    fn stable_listing_is_bounded_and_unambiguous() {
        let mut rows: Vec<_> = (0..64)
            .map(|n| format!(r#"{{"version":"go1.20.{n}","stable":true}}"#))
            .collect();
        let decode = |list: &[String]| releases(format!("[{}]", list.join(",")).as_bytes());
        assert_eq!(decode(&rows).unwrap().len(), 64);
        rows.push(r#"{"version":"go1.21.1","stable":true}"#.into());
        assert!(decode(&rows).is_err());
        rows.pop();
        rows[1] = rows[0].clone();
        assert!(decode(&rows).is_err());
    }
}
