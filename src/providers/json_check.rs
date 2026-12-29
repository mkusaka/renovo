//! Preserve serde_json's number, string and nesting validation without
//! retaining a second representation of the manifest during token scanning.
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

#[derive(Clone, Copy)]
struct Check;

impl<'de> DeserializeSeed<'de> for Check {
    type Value = bool;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<bool, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Check {
    type Value = bool;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<bool, M::Error> {
        while map.next_key_seed(self)?.is_some() {
            map.next_value_seed(self)?;
        }
        Ok(true)
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<bool, S::Error> {
        while seq.next_element_seed(self)?.is_some() {}
        Ok(false)
    }
    fn visit_i64<E>(self, _: i64) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_u64<E>(self, _: u64) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_f64<E>(self, _: f64) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_bool<E>(self, _: bool) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_str<E>(self, _: &str) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_unit<E>(self) -> Result<bool, E> {
        Ok(false)
    }
}

pub(super) fn object(content: &str) -> serde_json::Result<bool> {
    let mut reader = serde_json::Deserializer::from_str(content);
    let object = Check.deserialize(&mut reader)?;
    reader.end()?;
    Ok(object)
}

#[cfg(test)]
mod tests {
    use super::object;
    #[test]
    fn retain_value_parser_validation_for_skipped_fields() {
        for value in [
            r#"{"x":1e9999}"#,
            r#"{"x":"\udfff"}"#,
            r#"{"\ud800":null}"#,
            r#"{"ok":true}false"#,
            r#"[{"a":false}]"#,
            "null",
            "{}",
            r#"{"a":[-1,1234567890123456,0.1,true,false,null,"α",{"b":"\u2603"}]}"#,
            &format!("{{\"nested\":{}0{}}}", "[".repeat(130), "]".repeat(130)),
        ] {
            let original = serde_json::from_str::<serde_json::Value>(value).map(|v| v.is_object());
            assert_eq!(object(value).ok(), original.ok());
        }
    }
}
