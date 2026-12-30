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
struct Response {
    schema: u16,
    id: u64,
    result: Result<ReplyObject, Failure>,
}

// Internally tagged enums also accept arrays beginning with a variant
// tag. Only an object can represent a v1 operation.
#[derive(Deserialize)]
#[serde(transparent)]
struct ReplyObject(#[serde(deserialize_with = "crate::unique_json::object")] Reply);

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Reply {
    Describe {
        operations: Vec<String>,
        max_bytes: usize,
    },
    Extract {
        dependencies: Vec<Extracted>,
    },
    Edit {
        contents: String,
    },
    Releases {
        versions: Vec<String>,
    },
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
        let Reply::Describe {
            operations,
            max_bytes,
        } = client.call(Call::Describe)?
        else {
            return Err(INVALID.into());
        };
        if max_bytes != MAX
            || operations.len() != 4
            || !["describe", "extract", "edit", "releases"]
                .iter()
                .all(|op| operations.iter().any(|s| s == op))
        {
            return Err(INVALID.into());
        }
        Ok(client)
    }

    fn call(&self, request: Call<'_>) -> Result<Reply, String> {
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
        let response: Response =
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
        let Reply::Extract { dependencies } = self.call(Call::Extract { file, contents })? else {
            return Err(INVALID.into());
        };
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
        let Reply::Edit { contents } = self.call(Call::Edit { contents, update })? else {
            return Err(INVALID.into());
        };
        Ok(contents)
    }

    fn releases(&self, datasource: &str, body: &[u8]) -> Result<Vec<String>, String> {
        let body = std::str::from_utf8(body).map_err(|_| "invalid metadata")?;
        let Reply::Releases { versions } = self.call(Call::Releases { datasource, body })? else {
            return Err(INVALID.into());
        };
        if !versions.windows(2).all(|w| w[0] < w[1])
            || versions
                .iter()
                .any(|v| v.trim().is_empty() || v.chars().any(char::is_control))
        {
            return Err(INVALID.into());
        }
        Ok(versions)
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
