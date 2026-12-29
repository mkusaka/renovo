//! Read-only Cargo graph inputs. Decode maps explicitly to reject positional
//! arrays, duplicate (even escaped) keys and mixed forms before graph review.
use super::{BAD, Files, LOCK, MANIFEST, Report, audit, parse, verify, workspace_sha256};
use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};
use std::{
    fmt,
    io::{BufReader, Read},
};

const LIMIT: u64 = 16 * 1024 * 1024;

struct Workspace(Files);
struct Members;
impl<'de> Deserialize<'de> for Workspace {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_map(Members)
    }
}

impl<'de> Visitor<'de> for Members {
    type Value = Workspace;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cargo workspace files")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Workspace, M::Error> {
        let mut files = Files::new();
        while let Some(path) = map.next_key::<String>()? {
            if files.len() >= 66 || files.contains_key(&path) {
                return Err(M::Error::custom(BAD));
            }
            let max = match path.as_str() {
                LOCK => 8 * 1024 * 1024,
                MANIFEST => 1024 * 1024,
                _ if path.len() <= 256 + 1 + MANIFEST.len() && path.ends_with("/Cargo.toml") => {
                    256 * 1024
                }
                _ => return Err(M::Error::custom(BAD)),
            };
            let body = map.next_value::<String>()?;
            if body.len() > max {
                return Err(M::Error::custom(BAD));
            }
            files.insert(path, body);
        }
        Ok(Workspace(files))
    }
}

enum Input {
    Single(String, String),
    Virtual(Files),
}
struct Envelope;
impl<'de> Visitor<'de> for Envelope {
    type Value = Input;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Cargo graph request")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Input, M::Error> {
        let (mut schema, mut manifest, mut lock, mut files) = (None, None, None, None);
        while let Some(field) = map.next_key::<String>()? {
            match field.as_str() {
                "schema" if schema.is_none() => schema = Some(map.next_value::<u8>()?),
                "manifest" if manifest.is_none() && files.is_none() => {
                    manifest = Some(map.next_value::<String>()?)
                }
                "lock" if lock.is_none() && files.is_none() => {
                    lock = Some(map.next_value::<String>()?)
                }
                "files" if files.is_none() && manifest.is_none() && lock.is_none() => {
                    files = Some(map.next_value::<Workspace>()?.0)
                }
                _ => return Err(M::Error::custom(BAD)),
            }
        }
        match (schema, manifest, lock, files) {
            (Some(1), Some(manifest), Some(lock), None) => Ok(Input::Single(manifest, lock)),
            (Some(1), None, None, Some(files)) => Ok(Input::Virtual(files)),
            _ => Err(M::Error::custom(BAD)),
        }
    }
}

fn read(input: impl Read) -> Option<Input> {
    let mut reader = BufReader::new(input.take(LIMIT + 1));
    let mut decoder = serde_json::Deserializer::from_reader(&mut reader);
    let request = decoder.deserialize_map(Envelope).ok()?;
    decoder.end().ok()?;
    (reader.into_inner().limit() > 0).then_some(request)
}

/// Emit counts and, for a complete virtual workspace only, the digest of
/// the original reviewed bytes. No filesystem access or authorization.
pub fn read_report(input: impl Read) -> Result<Report, &'static str> {
    match read(input).ok_or(BAD)? {
        Input::Single(manifest, lock) => verify(&manifest, &lock),
        Input::Virtual(files) => {
            let manifest = parse(files.get(MANIFEST).ok_or(BAD)?).map_err(|_| BAD)?;
            if !manifest.contains_key("workspace") {
                return Err(BAD);
            }
            let lock = parse(files.get(LOCK).ok_or(BAD)?).map_err(|_| BAD)?;
            let graph = audit(manifest.as_table(), lock.as_table(), Some(&files)).ok_or(BAD)?;
            let mut report = graph.report;
            report.workspace_sha256 = Some(workspace_sha256(&files));
            report.workspace_binding_required = Some(graph.inherited_options);
            Ok(report)
        }
    }
}
