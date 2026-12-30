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
    objects_up_to::<256, _, _>(d)
}

pub(crate) fn objects_up_to<'de, const LIMIT: usize, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    rows(d, LIMIT, LIMIT, |Object(row)| (1, row))
}

// Limit row count and aggregate cost separately. The caller can unwrap
// named records and charge a nested list against the enclosing budget.
pub(crate) fn rows<'de, D, T, V, F>(
    d: D,
    limit: usize,
    remaining: usize,
    decode: F,
) -> Result<Vec<V>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
    F: Fn(T) -> (usize, V),
{
    struct Rows<T, F> {
        limit: usize,
        remaining: usize,
        decode: F,
        marker: PhantomData<T>,
    }
    impl<'de, T: Deserialize<'de>, V, F: Fn(T) -> (usize, V)> Visitor<'de> for Rows<T, F> {
        type Value = Vec<V>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bounded review records")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            let mut remaining = self.remaining;
            while let Some(value) = rows.next_element()? {
                if result.len() >= self.limit {
                    return Err(A::Error::custom("too many review records"));
                }
                let (cost, row) = (self.decode)(value);
                remaining = remaining
                    .checked_sub(cost)
                    .ok_or_else(|| A::Error::custom("review budget exceeded"))?;
                result.push(row);
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Rows {
        limit,
        remaining,
        decode,
        marker: PhantomData,
    })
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

impl From<Change> for crate::Update {
    fn from(Change { dep, next }: Change) -> Self {
        Self {
            dep: crate::Dependency {
                current: dep.current,
                datasource: dep.datasource,
                file: dep.file,
                manager: dep.manager,
                name: dep.name,
            },
            next,
        }
    }
}

// Preserve exact single-update and fixed-width archive contracts without a Vec.
pub(crate) fn fixed<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    d: D,
) -> Result<[T; N], D::Error>
where
    [Object<T>; N]: Deserialize<'de>,
{
    <[Object<T>; N]>::deserialize(d).map(|rows| rows.map(|Object(value)| value))
}

pub(crate) fn single_update<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<[crate::Update; 1], D::Error> {
    let [change]: [Change; 1] = fixed(d)?;
    Ok([change.into()])
}

pub(crate) fn group<'de, D: Deserializer<'de>>(d: D) -> Result<Group, D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Plan {
        name: String,
        #[serde(deserialize_with = "objects")]
        updates: Vec<Change>,
    }

    let Plan { name, updates } = object(d)?;
    let updates = updates.into_iter().map(crate::Update::from).collect();
    Ok(Group { name, updates })
}
