//! The public preview index contains many packages. Keep only the versions
//! selected by the approved preview import as each row is decoded.
use super::Denied;
use crate::unique_json::Unique;
use serde::de::{Deserializer, Error, SeqAccess, Visitor};
use std::{collections::BTreeSet, fmt};

pub(super) const HOST: &str = "packages.typst.org";

struct Preview<'a>(&'a str);

impl<'de> Visitor<'de> for Preview<'_> {
    type Value = Vec<String>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a Typst preview index")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
        let mut versions = BTreeSet::new();
        while let Some(Unique(row)) = rows.next_element::<Unique<true>>()? {
            let name = row
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|name| !name.is_empty())
                .ok_or_else(|| A::Error::custom("missing package identity"))?;
            if name != self.0 {
                continue;
            }
            if row.get("namespace").is_some_and(|v| v != "preview") {
                return Err(A::Error::custom("unexpected package namespace"));
            }
            let version = row
                .get("version")
                .and_then(|v| v.as_str())
                .filter(|v| v.len() <= 512 && semver::Version::parse(v).is_ok())
                .ok_or_else(|| A::Error::custom("invalid preview package version"))?;
            versions.insert(version.to_owned());
        }
        if versions.is_empty() {
            return Err(A::Error::custom("missing preview package"));
        }
        Ok(versions.into_iter().collect())
    }
}

// The transport enforces RESPONSE_LIMIT before selecting this decoder.
pub(super) fn releases(package: &str, body: &[u8]) -> Result<Vec<String>, Denied> {
    let mut decoder = serde_json::Deserializer::from_slice(body);
    let versions = (&mut decoder)
        .deserialize_seq(Preview(package))
        .map_err(|_| Denied::InvalidResponse)?;
    decoder.end().map_err(|_| Denied::InvalidResponse)?;
    Ok(versions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_index_selects_exact_identity_without_returning_metadata() {
        let page = br#"[
            {"name":"demo","version":"2.0.0","updatedAt":1234},
            {"name":"demo-other","version":"8.0.0"},
            {"name":"other","version":"9.0.0"},
            {"name":"demo","version":"1.0.0","namespace":"preview","description":"ignore"},
            {"name":"demo","version":"2.0.0"}
        ]"#;
        assert_eq!(releases("demo", page).unwrap(), ["1.0.0", "2.0.0"]);
        assert_eq!(releases("other", page).unwrap(), ["9.0.0"]);
        assert_eq!(releases("absent", page), Err(Denied::InvalidResponse));
    }

    #[test]
    fn incomplete_or_ambiguous_indexes_release_no_versions() {
        for invalid in [
            r#"[]"#,
            r#"{"name":"demo","version":"1.0.0"}"#,
            r#"[{"name":"demo","version":"1.0.0"}] []"#,
            r#"[{"name":"demo","version":"1.0.0"},"#,
            r#"[{"name":"demo","version":"1.0.0"},{"version":"2.0.0"}]"#,
            r#"[{"name":"demo","n\u0061me":"other","version":"1.0.0"}]"#,
            r#"[{"name":"demo","namespace":"private","version":"1.0.0"}]"#,
            r#"[{"name":"demo","version":"1.0.0"},{"name":"demo","version":"latest"}]"#,
            r#"[{"name":"demo","version":"1.0.0","extra":{"id":1,"id":2}}]"#,
        ] {
            assert_eq!(
                releases("demo", invalid.as_bytes()),
                Err(Denied::InvalidResponse)
            );
        }
    }
}
