//! Reject duplicate decoded keys at every depth in a single pass.
use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;

/// Derived structs accept positional arrays. Require an object while
/// retaining the target type's own duplicate and unknown field checks.
pub(crate) fn object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    use serde::de::value::MapAccessDeserializer;
    use std::marker::PhantomData;

    struct Object<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
        type Value = T;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a JSON object")
        }

        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    d.deserialize_map(Object(PhantomData))
}

/// Parse exactly one object, including a check for trailing input.
pub(crate) fn from_object<'de, T: Deserialize<'de>>(input: &'de [u8]) -> serde_json::Result<T> {
    let mut decoder = serde_json::Deserializer::from_slice(input);
    let value = object(&mut decoder)?;
    decoder.end()?;
    Ok(value)
}

/// Decode a single named record from a bounded stream. Read one extra
/// byte so the limit applies to all input, including trailing whitespace.
pub(crate) fn read_object<T: serde::de::DeserializeOwned>(
    reader: impl std::io::Read,
    limit: u64,
) -> Option<T> {
    let mut input = std::io::BufReader::new(reader.take(limit.checked_add(1)?));
    let mut decoder = serde_json::Deserializer::from_reader(&mut input);
    let record = object(&mut decoder).ok()?;
    decoder.end().ok()?;
    (input.into_inner().limit() > 0).then_some(record)
}

pub(crate) struct Unique<const FRACTIONS: bool>(pub(crate) Value);

struct Decoder<const FRACTIONS: bool>;

impl<'de, const F: bool> Deserialize<'de> for Unique<F> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(Decoder::<F>)
    }
}

impl<'de, const F: bool> Visitor<'de> for Decoder<F> {
    type Value = Unique<F>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unambiguous JSON")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(Unique(Value::Null))
    }
    fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
        Ok(Unique(v.into()))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
        Ok(Unique(v.into()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
        Ok(Unique(v.into()))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<Self::Value, E> {
        if !F || !v.is_finite() {
            return Err(E::custom("unsupported number"));
        }
        Ok(Unique(v.into()))
    }
    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
        Ok(Unique(v.into()))
    }
    fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
        Ok(Unique(v.into()))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut array = Vec::new();
        while let Some(Unique(value)) = seq.next_element::<Unique<F>>()? {
            array.push(value);
        }
        Ok(Unique(Value::Array(array)))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            // Reject ambiguity before allocating or descending into the
            // second value. The vacant entry also avoids a second lookup.
            let serde_json::map::Entry::Vacant(entry) = object.entry(key) else {
                return Err(A::Error::custom("duplicate key"));
            };
            entry.insert(map.next_value::<Unique<F>>()?.0);
        }
        Ok(Unique(Value::Object(object)))
    }
}

#[cfg(test)]
mod tests {
    use super::Unique;

    #[test]
    fn numeric_policy_is_recursive() {
        let row = r#"{"items":[{"weight":0.125}]}"#;
        assert!(serde_json::from_str::<Unique<false>>(row).is_err());
        assert!(serde_json::from_str::<Unique<true>>(row).is_ok());
        let row = r#"{"items":[{"id":1,"i\u0064":2}]}"#;
        assert!(serde_json::from_str::<Unique<false>>(row).is_err());
        assert!(serde_json::from_str::<Unique<true>>(row).is_err());
    }
}
