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
    super::config::check_depth(text)?;
    json5::from_str::<Document>(text)
        .map(|doc| doc.0)
        .map_err(|_| "invalid or ambiguous JSON5 configuration".into())
}

/// Parse a strict JSON manifest with the same duplicate-key checks as JSON5.
pub(super) fn parse_json(text: &str) -> Option<Value> {
    serde_json::from_str::<Document>(text).ok().map(|d| d.0)
}
