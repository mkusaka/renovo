//! Retain only the requested npm declarations and their direct install records.
//! Skipped values still undergo the same JSON checks as selected fields.
use super::Target;
use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::{borrow::Cow, collections::BTreeSet, fmt};

#[derive(Clone, Copy)]
enum Shape {
    Lock,
    Packages,
    Root,
    Section,
    Node,
    Archive,
    Scalar,
    Skip,
}

#[derive(Clone, Copy)]
struct Projection<'a> {
    targets: &'a [Target<'a>],
    shape: Shape,
}

impl Projection<'_> {
    fn select(self, key: &str) -> Shape {
        use Shape::*;
        let wanted = |name: &str| {
            self.targets
                .binary_search_by(|target| target.local.as_ref().cmp(name))
                .is_ok()
        };
        match (self.shape, key) {
            (Lock, "lockfileVersion") => Scalar,
            (Lock, "packages") => Packages,
            (Packages, "") => Root,
            (Packages, path) if path.strip_prefix("node_modules/").is_some_and(wanted) => Node,
            (Root, name) if super::section(name) => Section,
            (Section, name) if wanted(name) => Scalar,
            (Node, "name" | "version" | "link") => Scalar,
            (Node, "resolved") => Archive,
            _ => Skip,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Projection<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(self)
    }
}

// Borrow ordinary object keys. Only escaped keys need decoded strings.
#[derive(serde::Deserialize)]
struct Key<'a>(#[serde(borrow)] Cow<'a, str>);

impl<'de> Visitor<'de> for Projection<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unambiguous npm JSON")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Value, M::Error> {
        let mut seen = BTreeSet::new();
        let mut result = Map::new();
        while let Some(Key(key)) = map.next_key()? {
            let shape = self.select(&key);
            let value = map.next_value_seed(Self { shape, ..self })?;
            if !matches!(shape, Shape::Skip) {
                result.insert(key.to_string(), value);
            }
            if !seen.insert(key) {
                return Err(M::Error::custom("duplicate npm key"));
            }
        }
        Ok(Value::Object(result))
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Value, S::Error> {
        let skip = Self {
            shape: Shape::Skip,
            ..self
        };
        while seq.next_element_seed(skip)?.is_some() {}
        Ok(Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(match self.shape {
            Shape::Scalar => value.into(),
            // Keep only the verdict, never a second copy of the locator.
            Shape::Archive => Value::Bool(crate::lockfile::archive_url(value)),
            _ => Value::Null,
        })
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }
}

pub(super) fn read(content: &str, targets: &[Target<'_>]) -> serde_json::Result<Value> {
    let seed = Projection {
        targets,
        shape: Shape::Lock,
    };
    let mut reader = serde_json::Deserializer::from_str(content);
    let result = seed.deserialize(&mut reader)?;
    reader.end()?;
    Ok(result)
}
