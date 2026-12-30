//! Strict JavaScript lock transaction decoding without copying lock or archive bodies.
use super::{Files, Group};
use crate::lockfile::{batch::Release, shared::Archive};
use crate::unique_json::object;
use serde::Deserialize;
use serde::de::{Deserializer, Error, MapAccess, SeqAccess, Visitor};
use std::{collections::BTreeSet, fmt, marker::PhantomData};

// The shared validator admits member directories of up to 512 bytes.
const MAX_PATH: usize = 512 + "/package.json".len();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    pub revision: String,
    #[serde(deserialize_with = "group")]
    pub group: Group,
    #[serde(deserialize_with = "files::<66, _>")]
    pub files: Files,
    #[serde(deserialize_with = "members")]
    pub members: BTreeSet<String>,
    #[serde(deserialize_with = "files::<1, _>")]
    pub candidates: Files,
    #[serde(deserialize_with = "objects")]
    pub trusted: Vec<Release>,
    #[serde(deserialize_with = "objects")]
    pub archives: Vec<Archive>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PnpmInput {
    pub revision: String,
    #[serde(deserialize_with = "group")]
    pub group: Group,
    // 64 members, root manifest, roster and shared lock.
    #[serde(deserialize_with = "files::<67, _>")]
    pub files: Files,
    #[serde(deserialize_with = "objects")]
    pub trusted: Vec<Release>,
    #[serde(deserialize_with = "objects")]
    pub archives: Vec<Archive>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LeafInput {
    pub revision: String,
    #[serde(deserialize_with = "group")]
    pub group: Group,
    #[serde(deserialize_with = "files::<2, _>")]
    pub files: Files,
    #[serde(deserialize_with = "objects")]
    pub trusted: Vec<crate::lockfile::yarn::leaf::Pair>,
}

fn files<'de, const LIMIT: usize, D: Deserializer<'de>>(d: D) -> Result<Files, D::Error> {
    struct Paths<const N: usize>;
    impl<'de, const N: usize> Visitor<'de> for Paths<N> {
        type Value = Files;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a bounded workspace file map")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Files, M::Error> {
            let mut result = Files::new();
            while let Some(path) = map.next_key::<String>()? {
                if result.len() >= N || path.len() > MAX_PATH {
                    return Err(M::Error::custom("invalid workspace inventory"));
                }
                let std::collections::btree_map::Entry::Vacant(slot) = result.entry(path) else {
                    return Err(M::Error::custom("duplicate workspace path"));
                };
                slot.insert(map.next_value()?);
            }
            Ok(result)
        }
    }
    d.deserialize_map(Paths::<LIMIT>)
}

fn members<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<String>, D::Error> {
    struct Members;
    impl<'de> Visitor<'de> for Members {
        type Value = BTreeSet<String>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("distinct workspace members")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
            let mut paths = BTreeSet::new();
            while let Some(path) = rows.next_element::<String>()? {
                if paths.len() >= 64 || path.len() > MAX_PATH || !paths.insert(path) {
                    return Err(A::Error::custom("invalid workspace member"));
                }
            }
            Ok(paths)
        }
    }
    d.deserialize_seq(Members)
}

// serde's derived struct decoders also accept positional arrays. Constrain
// the envelope and its records without changing other callers' wire types.
fn objects<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
    struct Object<T>(#[serde(deserialize_with = "object")] T);

    struct Rows<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bounded workspace records")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
            let mut result = Vec::new();
            while let Some(Object(row)) = rows.next_element()? {
                if result.len() >= 256 {
                    return Err(A::Error::custom("too many workspace records"));
                }
                result.push(row);
            }
            Ok(result)
        }
    }
    d.deserialize_seq(Rows(PhantomData))
}

fn group<'de, D: Deserializer<'de>>(d: D) -> Result<Group, D::Error> {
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
