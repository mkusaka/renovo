//! Typed decoding shared by supervisor-approved lock transactions.
use crate::{Group, unique_json::object};
use serde::Deserialize;
use serde::de::{Deserializer, Error, MapAccess, SeqAccess, Visitor};
use std::{collections::BTreeMap, fmt, marker::PhantomData};

type Files = BTreeMap<String, String>;

// The shared validator admits member directories of up to 512 bytes.
pub(crate) const MAX_PATH: usize = 512 + "/package.json".len();

pub(crate) fn files<'de, const LIMIT: usize, D: Deserializer<'de>>(
    d: D,
) -> Result<Files, D::Error> {
    struct Paths<const N: usize>;
    impl<'de, const N: usize> Visitor<'de> for Paths<N> {
        type Value = Files;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a bounded review file map")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Files, M::Error> {
            let mut result = Files::new();
            while let Some(path) = map.next_key::<String>()? {
                if result.len() >= N || path.len() > MAX_PATH {
                    return Err(M::Error::custom("invalid review inventory"));
                }
                let std::collections::btree_map::Entry::Vacant(slot) = result.entry(path) else {
                    return Err(M::Error::custom("duplicate review path"));
                };
                slot.insert(map.next_value()?);
            }
            Ok(result)
        }
    }
    d.deserialize_map(Paths::<LIMIT>)
}

// serde's derived struct decoders also accept positional arrays. Constrain
// the envelope and its records without changing other callers' wire types.
#[derive(Deserialize)]
#[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
pub(crate) struct Object<T>(#[serde(deserialize_with = "object")] pub(crate) T);

pub(crate) fn objects<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct Rows<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bounded review records")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            while let Some(Object(row)) = rows.next_element()? {
                if result.len() >= 256 {
                    return Err(A::Error::custom("too many review records"));
                }
                result.push(row);
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Rows(PhantomData))
}

pub(crate) fn group<'de, D: Deserializer<'de>>(d: D) -> Result<Group, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Plan {
        name: String,
        #[serde(deserialize_with = "objects")]
        updates: Vec<Change>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Change {
        #[serde(deserialize_with = "object")]
        dep: Pin,
        next: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Pin {
        current: String,
        datasource: String,
        file: String,
        manager: String,
        name: String,
    }

    let Plan { name, updates } = object(d)?;
    let updates = updates
        .into_iter()
        .map(|Change { dep, next }| crate::Update {
            dep: crate::Dependency {
                current: dep.current,
                datasource: dep.datasource,
                file: dep.file,
                manager: dep.manager,
                name: dep.name,
            },
            next,
        })
        .collect();
    Ok(Group { name, updates })
}
