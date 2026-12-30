//! Strict JavaScript lock transaction decoding without copying lock or archive bodies.
use super::{Files, Group};
use crate::lockfile::review::{MAX_PATH, files, group, objects};
use crate::lockfile::{batch::Release, shared::Archive};
use serde::Deserialize;
use serde::de::{Deserializer, Error, SeqAccess, Visitor};
use std::{collections::BTreeSet, fmt};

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
