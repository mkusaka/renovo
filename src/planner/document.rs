//! Preserve JSON5 values during migration and reject ambiguous object keys.
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Number, Value};
use std::fmt;

struct Document(Value);

struct Reader;

impl<'de> Visitor<'de> for Reader {
    type Value = Document;
    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON-compatible configuration value")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut source: M) -> Result<Document, M::Error> {
        let mut map = Map::new();
        while let Some(key) = source.next_key::<String>()? {
            if map.contains_key(&key) {
                return Err(M::Error::custom("duplicate configuration option"));
            }
            map.insert(key, source.next_value::<Document>()?.0);
        }
        Ok(Document(Value::Object(map)))
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut source: S) -> Result<Document, S::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = source.next_element::<Document>()? {
            entries.push(entry.0);
        }
        Ok(Document(Value::Array(entries)))
    }
    fn visit_string<E: Error>(self, v: String) -> Result<Document, E> {
        Ok(Document(Value::String(v)))
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<Document, E> {
        Ok(Document(Value::String(v.to_owned())))
    }
    fn visit_bool<E: Error>(self, v: bool) -> Result<Document, E> {
        Ok(Document(Value::Bool(v)))
    }
    fn visit_unit<E: Error>(self) -> Result<Document, E> {
        Ok(Document(Value::Null))
    }
    fn visit_i64<E: Error>(self, v: i64) -> Result<Document, E> {
        Ok(Document(v.into()))
    }
    fn visit_u64<E: Error>(self, v: u64) -> Result<Document, E> {
        Ok(Document(v.into()))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<Document, E> {
        Number::from_f64(v)
            .map(|n| Document(Value::Number(n)))
            .ok_or_else(|| E::custom("non-finite configuration number"))
    }
}

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_any(Reader)
    }
}

pub(super) fn parse(text: &str) -> Result<Value, String> {
    let comments = super::config::check_depth(text)?;
    // Plain JSON selectors are frequent in generated policies. Use the
    // same duplicate-aware visitor without the JSON5 parse tree. Leave
    // escapes, non-ASCII text and numeric literals to the original reader.
    // With no backslashes, every second quote-delimited span is a string.
    if !comments
        && text.is_ascii()
        && !text.contains('\\')
        && text
            .split('"')
            .step_by(2)
            .all(|part| !part.bytes().any(|b| b.is_ascii_digit()))
        && let Some(value) = parse_json(text)
    {
        return Ok(value);
    }
    json5::from_str::<Document>(text)
        .map(|doc| doc.0)
        .map_err(|_| "invalid or ambiguous JSON5 configuration".into())
}

/// Parse a strict JSON manifest with the same duplicate-key checks as JSON5.
pub(super) fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str::<Document>(text).ok().map(|d| d.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_policy_documents_match_the_json5_reader() {
        let selectors = [
            r#"{"matchManagers":["npm"],"enabled":false}"#,
            r#"{"groupName":"1.2.3","minimumReleaseAge":"3 days","labels":[]}"#,
            r#"{"groupName":null,"enabled":true,"description":"[ ] { } //"}"#,
            r#"{"groupName":"quoted \"name\"","labels":["日本語"]}"#,
            r#"{"prHourlyLimit":2,"groupName":"tools"}"#,
            r#"{groupName:'tools', /* preserve JSON5 */ enabled:true,}"#,
        ];
        for rule in selectors {
            for n in [1, 2, 32] {
                let source = format!(r#"{{"packageRules":[{}]}}"#, vec![rule; n].join(","));
                let expected = json5::from_str::<Document>(&source).map(|v| v.0).unwrap();
                assert_eq!(parse(&source).unwrap(), expected);
            }
        }
        for bad in [
            r#"{"groupName":"a","groupName":"b"}"#,
            r#"{"packageRules":[{"enabled":false,"enabled":true}]}"#,
            r#"{"a":true,"\u0061":false}"#,
            r#"{"groupName":"tools"} {"enabled":true}"#,
        ] {
            assert!(parse(bad).is_err());
        }
        assert!(parse(&format!("{}null{}", "[".repeat(33), "]".repeat(33))).is_err());
    }
}
