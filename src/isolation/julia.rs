//! Project only the Julia runtime versions and stability flags. Archive
//! mirrors, checksums and signatures are never download instructions.
use serde::Deserialize;
use serde::de::{Deserializer, Error, MapAccess, Visitor};
use std::fmt;

const INVALID: &str = "invalid Julia release index";
const MAX_ENTRIES: usize = 4096;

#[derive(Deserialize)]
struct Header {
    stable: bool,
}

#[derive(Deserialize)]
struct Row(#[serde(deserialize_with = "crate::unique_json::object")] Header);

struct Catalog;

impl<'de> Visitor<'de> for Catalog {
    type Value = Vec<String>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Julia release index")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
        let mut entries = Vec::new();
        while let Some(key) = rows.next_key::<&'de str>()? {
            if entries.len() == MAX_ENTRIES || key.len() > 64 {
                return Err(A::Error::custom(INVALID));
            }
            let version = semver::Version::parse(key).map_err(|_| A::Error::custom(INVALID))?;
            let Row(header) = rows.next_value()?;
            if header.stable && !version.pre.is_empty() {
                return Err(A::Error::custom(INVALID));
            }
            entries.push((key, header.stable));
        }
        entries.sort_unstable();
        if entries.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err(A::Error::custom(INVALID));
        }
        let versions: Vec<_> = entries
            .into_iter()
            .filter(|(_, stable)| *stable)
            .map(|(key, _)| key.to_owned())
            .collect();
        if versions.is_empty() {
            return Err(A::Error::custom(INVALID));
        }
        Ok(versions)
    }
}

pub(super) fn releases(body: &[u8]) -> Result<Vec<String>, String> {
    let mut decoder = serde_json::Deserializer::from_slice(body);
    let names = decoder.deserialize_map(Catalog).map_err(|_| INVALID)?;
    decoder.end().map_err(|_| INVALID)?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_or_ambiguous_release_keys_invalidate_the_index() {
        for invalid in [
            r#"{}"#,
            r#"{"1.2.3":[true]}"#,
            r#"{"1.2.3":{"stable":true,"stable":true}}"#,
            r#"{"1.2.3":{"stable":true},"1.2.3":{"stable":false}}"#,
            r#"{"1.2.3":{"stable":true},"\u0031.2.3":{"stable":true}}"#,
            r#"{"1.2.3":{"stable":false}}"#,
            r#"{"1.2.3-rc1":{"stable":true}}"#,
            r#"{"1.2.3":{"stable":true}}{}"#,
        ] {
            assert!(releases(invalid.as_bytes()).is_err());
        }
    }

    #[test]
    fn release_count_includes_filtered_rows() {
        use std::fmt::Write;
        let mut page = String::from(r#"{"1.0.0":{"stable":true}"#);
        for patch in 1..MAX_ENTRIES {
            write!(page, r#","1.0.{patch}":{{"stable":false}}"#).unwrap();
        }
        page.push('}');
        assert_eq!(releases(page.as_bytes()).unwrap(), ["1.0.0"]);
        page.pop();
        page.push_str(r#","2.0.0":{"stable":false}}"#);
        assert!(releases(page.as_bytes()).is_err());
    }
}
