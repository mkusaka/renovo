//! Typed v1 client. Transport selection and deadlines belong to the supervisor.
use super::{Failure, MAX, Provider};
use crate::{Dependency, Update};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    sync::atomic::{AtomicU64, Ordering},
};

const INVALID: &str = "invalid provider response";
const TRANSPORT: &str = "provider unavailable";

/// A transport streams the peer's reply here. An overflow poisons the entire frame.
#[derive(Default)]
pub struct Frame {
    bytes: Vec<u8>,
    rejected: bool,
}

impl Frame {
    pub(super) fn is_fresh(&self) -> bool {
        !self.rejected && self.bytes.is_empty()
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(super) fn reject(&mut self) {
        self.bytes = Vec::new();
        self.rejected = true;
    }
}

impl Write for Frame {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.rejected || data.len() > MAX - self.bytes.len() {
            self.reject();
            return Err(io::Error::other("provider frame too large"));
        }
        let needed = self.bytes.len() + data.len();
        let capacity = self.bytes.capacity();
        if needed > capacity {
            // An irregular first chunk can make automatic doubling exceed MAX.
            let target = needed.max((capacity * 2).clamp(8, MAX));
            let additional = target - self.bytes.len();
            if self.bytes.try_reserve_exact(additional).is_err() {
                self.reject();
                return Err(io::ErrorKind::OutOfMemory.into());
            }
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Serialize)]
struct Message<'a> {
    min_schema: u16,
    max_schema: u16,
    id: u64,
    request: Call<'a>,
}

#[derive(Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Call<'a> {
    Describe,
    Extract {
        file: &'a str,
        contents: &'a str,
    },
    Edit {
        contents: &'a str,
        update: &'a Update,
    },
    Releases {
        datasource: &'a str,
        body: &'a str,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response<R> {
    schema: u16,
    id: u64,
    result: Result<ReplyObject<R>, Failure>,
}

// The caller knows the expected payload. Decoding it directly avoids
// buffering an internally tagged enum until all fields have been read.
#[derive(Deserialize)]
#[serde(transparent, bound(deserialize = "R: Deserialize<'de>"))]
struct ReplyObject<R>(#[serde(deserialize_with = "crate::unique_json::object")] R);

#[derive(Deserialize, PartialEq)]
#[serde(variant_identifier, rename_all = "snake_case")]
enum Operation {
    Describe,
    Extract,
    Edit,
    Releases,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    op: Operation,
    operations: [String; 4],
    max_bytes: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Extraction {
    op: Operation,
    dependencies: Vec<Extracted>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    op: Operation,
    contents: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Releases {
    op: Operation,
    #[serde(deserialize_with = "read_versions")]
    versions: Vec<String>,
}

fn read_versions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    struct Versions;

    impl<'de> serde::de::Visitor<'de> for Versions {
        type Value = Vec<String>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a strictly increasing list of release names")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut versions = Vec::new();
            while let Some(name) = seq.next_element::<String>()? {
                if !super::valid_version(&name, versions.last().map(String::as_str)) {
                    return Err(serde::de::Error::custom(INVALID));
                }
                versions.push(name);
            }
            Ok(versions)
        }
    }

    d.deserialize_seq(Versions)
}

#[derive(Deserialize)]
#[serde(transparent)]
struct Extracted(#[serde(deserialize_with = "super::dependency_object")] Dependency);

/// One client per transport session. Uses static dispatch and never launches a process.
pub struct Client<T> {
    send: T,
    next: AtomicU64,
}

impl<T: Fn(&[u8], &mut Frame) -> io::Result<()>> Client<T> {
    pub fn connect(send: T) -> Result<Self, String> {
        let client = Self {
            send,
            next: AtomicU64::new(1),
        };
        let Description {
            op,
            operations,
            max_bytes,
        } = client.call(Call::Describe)?;
        if op != Operation::Describe
            || max_bytes != MAX
            || !["describe", "extract", "edit", "releases"]
                .iter()
                .all(|op| operations.iter().any(|s| s == op))
        {
            return Err(INVALID.into());
        }
        Ok(client)
    }

    fn call<R: serde::de::DeserializeOwned>(&self, request: Call<'_>) -> Result<R, String> {
        let id = self
            .next
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |i| i.checked_add(1))
            .map_err(|_| TRANSPORT)?;
        let mut frame = Frame::default();
        serde_json::to_writer(
            &mut frame,
            &Message {
                min_schema: 1,
                max_schema: 1,
                id,
                request,
            },
        )
        .map_err(|_| "invalid provider request")?;
        let mut reply = Frame::default();
        (self.send)(&frame.bytes, &mut reply).map_err(|_| TRANSPORT)?;
        drop(frame);
        if reply.rejected {
            return Err(INVALID.into());
        }
        let response: Response<R> =
            crate::unique_json::from_object(&reply.bytes).map_err(|_| INVALID)?;
        if response.schema != 1 || response.id != id {
            return Err(INVALID.into());
        }
        response
            .result
            .map(|ReplyObject(reply)| reply)
            .map_err(|f| {
                match f {
                    Failure::UnsupportedSchema => "unsupported schema",
                    Failure::InvalidPath => "invalid path",
                    Failure::Rejected => "provider rejected operation",
                }
                .into()
            })
    }
}

impl<T: Fn(&[u8], &mut Frame) -> io::Result<()>> Provider for Client<T> {
    fn extract(&self, file: &str, contents: &str) -> Result<Vec<Dependency>, String> {
        if !crate::git::valid_path(file) {
            return Err("invalid path".into());
        }
        let Extraction { op, dependencies } = self.call(Call::Extract { file, contents })?;
        if op != Operation::Extract {
            return Err(INVALID.into());
        }
        dependencies
            .into_iter()
            .map(|Extracted(dep)| {
                if dep.file != file
                    || [&dep.manager, &dep.datasource, &dep.name, &dep.current]
                        .iter()
                        .any(|s| s.trim().is_empty() || s.chars().any(char::is_control))
                {
                    return Err(INVALID.into());
                }
                Ok(dep)
            })
            .collect()
    }

    fn edit(&self, contents: &str, update: &Update) -> Result<String, String> {
        if !crate::git::valid_path(&update.dep.file) {
            return Err("invalid path".into());
        }
        let Edit { op, contents } = self.call(Call::Edit { contents, update })?;
        if op != Operation::Edit {
            return Err(INVALID.into());
        }
        Ok(contents)
    }

    fn releases(&self, datasource: &str, body: &[u8]) -> Result<Vec<String>, String> {
        let body = std::str::from_utf8(body).map_err(|_| "invalid metadata")?;
        let Releases { op, versions } = self.call(Call::Releases { datasource, body })?;
        if op != Operation::Releases {
            return Err(INVALID.into());
        }
        Ok(versions)
    }
}

#[test]
fn invalid_inventory_stops_before_the_next_row_even_when_op_is_last() {
    let tail = r#","z""#.repeat(10_000);
    for prefix in [
        r#""b","a""#.to_owned(),
        r#""a","a""#.to_owned(),
        r#"" ""#.to_owned(),
        format!(r#""{}""#, "x".repeat(513)),
    ] {
        let raw = format!(
            r#"{{"schema":1,"id":2,"result":{{"Ok":{{"versions":[{prefix}{tail}],"op":"releases"}}}}}}"#
        );
        let mut unread = raw.as_bytes();
        assert!(serde_json::from_reader::<_, Response<Releases>>(&mut unread).is_err());
        assert!(unread.len() >= tail.len());
    }
}

#[test]
fn irregular_writes_bound_capacity_and_release_rejected_frames() {
    let mut frame = Frame::default();
    let chunk = vec![0; MAX / 2 + 1];
    frame.write_all(&chunk).unwrap();
    frame.write_all(&chunk[..MAX / 2 - 1]).unwrap();
    assert_eq!(frame.bytes.len(), MAX);
    assert_eq!(frame.bytes.capacity(), MAX);
    assert!(frame.write_all(&[0]).is_err());
    assert_eq!(frame.bytes.capacity(), 0);
    assert!(frame.write_all(b"{}").is_err());
}
