//! Versioned one-message provider interface. A provider has no authority to publish.
pub mod audit;
pub mod client;
#[cfg(unix)]
pub mod process;
use crate::{Dependency, Update, providers, registry};
use serde::{Deserialize, Serialize};

pub trait Provider {
    fn extract(&self, file: &str, contents: &str) -> Result<Vec<Dependency>, String>;
    fn edit(&self, contents: &str, update: &Update) -> Result<String, String>;
    fn releases(&self, datasource: &str, body: &[u8]) -> Result<Vec<String>, String>;
}

pub struct Native;

impl Provider for Native {
    fn extract(&self, file: &str, contents: &str) -> Result<Vec<Dependency>, String> {
        providers::extract(file, contents)
    }
    fn edit(&self, contents: &str, update: &Update) -> Result<String, String> {
        providers::edit(contents, update)
    }
    fn releases(&self, datasource: &str, body: &[u8]) -> Result<Vec<String>, String> {
        registry::releases(datasource, body)
    }
}

// Serde struct derives also accept positional arrays. The v1 contract
// requires named fields at each record boundary on both transports.
#[derive(Deserialize)]
#[serde(transparent)]
struct Input(#[serde(deserialize_with = "crate::unique_json::object")] Envelope);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    min_schema: u16,
    max_schema: u16,
    id: u64,
    #[serde(deserialize_with = "crate::unique_json::object")]
    request: Request,
}

#[derive(Deserialize, PartialEq)]
#[serde(variant_identifier, rename_all = "snake_case")]
enum Operation {
    Describe,
    Extract,
    Edit,
    Releases,
}

// Internally tagged enums retain untyped values until the entire map is
// read. Decode each field directly, including when "op" appears last.
// Explicit null never stands in for a missing field.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestFields {
    op: Operation,
    #[serde(default, deserialize_with = "present_string")]
    file: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    contents: Option<String>,
    #[serde(default, deserialize_with = "present_update")]
    update: Option<WireEdit>,
    #[serde(default, deserialize_with = "present_string")]
    datasource: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    body: Option<String>,
}

fn present_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

fn present_update<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<WireEdit>, D::Error> {
    crate::unique_json::object(d).map(Some)
}

#[derive(Deserialize)]
#[serde(try_from = "RequestFields")]
enum Request {
    Describe {},
    Extract { file: String, contents: String },
    Edit { contents: String, update: WireEdit },
    Releases { datasource: String, body: String },
}

impl TryFrom<RequestFields> for Request {
    type Error = &'static str;

    fn try_from(r: RequestFields) -> Result<Self, Self::Error> {
        match (r.op, r.file, r.contents, r.update, r.datasource, r.body) {
            (Operation::Describe, None, None, None, None, None) => Ok(Self::Describe {}),
            (Operation::Extract, Some(file), Some(contents), None, None, None) => {
                Ok(Self::Extract { file, contents })
            }
            (Operation::Edit, None, Some(contents), Some(update), None, None) => {
                Ok(Self::Edit { contents, update })
            }
            (Operation::Releases, None, None, None, Some(datasource), Some(body)) => {
                Ok(Self::Releases { datasource, body })
            }
            _ => Err("invalid provider request"),
        }
    }
}

// Keep the wire grammar closed without changing repository snapshot
// compatibility. Remote derives construct the domain values directly.
#[derive(Deserialize)]
#[serde(remote = "Dependency", deny_unknown_fields)]
struct WireDependency {
    current: String,
    datasource: String,
    file: String,
    manager: String,
    name: String,
}

fn dependency_object<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Dependency, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Record(#[serde(deserialize_with = "WireDependency::deserialize")] Dependency);
    crate::unique_json::object(d).map(|Record(dep)| dep)
}

#[derive(Deserialize)]
#[serde(transparent)]
struct WireEdit(#[serde(deserialize_with = "WireUpdate::deserialize")] Update);

#[derive(Deserialize)]
#[serde(remote = "Update", deny_unknown_fields)]
struct WireUpdate {
    #[serde(deserialize_with = "dependency_object")]
    dep: Dependency,
    next: String,
}

#[derive(Serialize)]
pub struct Response {
    schema: u16,
    id: u64,
    result: Result<Reply, Failure>,
}

#[derive(Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Reply {
    Describe {
        operations: [&'static str; 4],
        max_bytes: usize,
    },
    Extract {
        dependencies: Vec<Dependency>,
    },
    Edit {
        contents: String,
    },
    Releases {
        versions: Vec<String>,
    },
}

// Unit enum deserialization also accepts {"rejected": null}. Protocol
// failures are string codes, including when carried inside Result::Err.
#[derive(Deserialize, Debug, PartialEq)]
#[serde(variant_identifier, rename_all = "snake_case")]
enum Failure {
    UnsupportedSchema,
    InvalidPath,
    Rejected,
}

impl Serialize for Failure {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
            Self::UnsupportedSchema => "unsupported_schema",
            Self::InvalidPath => "invalid_path",
            Self::Rejected => "rejected",
        })
    }
}

const MAX: usize = 16 * 1024 * 1024;

// The v1 releases operation exposes a sorted inventory. Planner-specific
// ordering and selection remain outside the provider protocol.
fn valid_version(name: &str, previous: Option<&str>) -> bool {
    name.len() <= 512
        && previous.is_none_or(|prev| prev < name)
        && !name.trim().is_empty()
        && !name.chars().any(char::is_control)
}

fn valid_versions(versions: &[String]) -> bool {
    let mut previous = None;
    for name in versions {
        if !valid_version(name, previous) {
            return false;
        }
        previous = Some(name.as_str());
    }
    true
}

fn serve(provider: &impl Provider, envelope: Envelope) -> Result<Reply, Failure> {
    if !(envelope.min_schema..=envelope.max_schema).contains(&1) {
        return Err(Failure::UnsupportedSchema);
    }
    match envelope.request {
        Request::Describe {} => Ok(Reply::Describe {
            operations: ["describe", "extract", "edit", "releases"],
            max_bytes: MAX,
        }),
        Request::Extract { file, contents } => {
            if !crate::git::valid_path(&file) {
                return Err(Failure::InvalidPath);
            }
            let dependencies = provider
                .extract(&file, &contents)
                .map_err(|_| Failure::Rejected)?;
            if dependencies.iter().any(|d| d.file != file) {
                return Err(Failure::Rejected);
            }
            Ok(Reply::Extract { dependencies })
        }
        Request::Edit {
            contents,
            update: WireEdit(update),
        } => {
            if !crate::git::valid_path(&update.dep.file) {
                return Err(Failure::InvalidPath);
            }
            let contents = provider
                .edit(&contents, &update)
                .map_err(|_| Failure::Rejected)?;
            if contents.len() > MAX {
                return Err(Failure::Rejected);
            }
            Ok(Reply::Edit { contents })
        }
        Request::Releases { datasource, body } => {
            let versions = provider
                .releases(&datasource, body.as_bytes())
                .map_err(|_| Failure::Rejected)?;
            if !valid_versions(&versions) {
                return Err(Failure::Rejected);
            }
            Ok(Reply::Releases { versions })
        }
    }
}

/// Encode the complete reply before writing anything to a transport.
/// An extraction can expand a small file into many repeated file paths.
pub fn respond(
    provider: &impl Provider,
    bytes: &[u8],
    out: impl std::io::Write,
) -> Result<(), &'static str> {
    encode(handle(provider, bytes)?, out)
}

/// Read exactly one EOF-delimited v1 request. A second message, a read error
/// after valid JSON or excess trailing whitespace must prevent dispatch.
pub fn respond_reader(
    provider: &impl Provider,
    input: impl std::io::Read,
    out: impl std::io::Write,
) -> Result<(), &'static str> {
    use std::io::{self, BufReader};

    let mut limited = input.take(MAX as u64 + 1);
    let parsed = serde_json::from_reader(BufReader::with_capacity(64 * 1024, &mut limited));
    if let Err(error) = &parsed {
        if error.is_io() {
            return Err("snapshot read failed");
        }
        // Preserve the size error even when parsing failed near the start.
        io::copy(&mut limited, &mut io::sink()).map_err(|_| "snapshot read failed")?;
    }
    if limited.limit() == 0 {
        return Err("snapshot exceeds 16 MiB");
    }
    drop(limited);
    let Input(envelope) = parsed.map_err(|_| "invalid provider request")?;
    encode(dispatch(provider, envelope), out)
}

fn encode(response: Response, mut out: impl std::io::Write) -> Result<(), &'static str> {
    let mut frame = client::Frame::default();
    if serde_json::to_writer(&mut frame, &response).is_err() {
        let rejected = Response {
            schema: response.schema,
            id: response.id,
            result: Err(Failure::Rejected),
        };
        drop(response);
        drop(frame);
        serde_json::to_writer(&mut out, &rejected).map_err(|_| "provider output failed")?;
    } else {
        out.write_all(frame.bytes())
            .map_err(|_| "provider output failed")?;
    }
    out.flush().map_err(|_| "provider output failed")
}

/// Decode once. Domain errors retain the correlation ID and omit provider diagnostics.
pub fn handle(provider: &impl Provider, bytes: &[u8]) -> Result<Response, &'static str> {
    if bytes.len() > MAX {
        return Err("provider input too large");
    }
    let Input(envelope) = serde_json::from_slice(bytes).map_err(|_| "invalid provider request")?;
    Ok(dispatch(provider, envelope))
}

fn dispatch(provider: &impl Provider, envelope: Envelope) -> Response {
    Response {
        schema: 1,
        id: envelope.id,
        result: serve(provider, envelope),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_decoder_rejects_arrays_before_reading_their_elements() {
        for field in ["op", "contents", "file", "update", "body", "datasource"] {
            let tail = "0,".repeat(10_000);
            let raw = format!(
                r#"{{"id":1,"min_schema":1,"max_schema":1,"request":{{"{field}":[{tail}0]}}}}"#
            );
            let mut unread = raw.as_bytes();
            assert!(serde_json::from_reader::<_, Input>(&mut unread).is_err());
            assert!(unread.len() >= tail.len());
        }
    }

    #[test]
    fn stable_failure_names_round_trip() {
        for (failure, code) in [
            (Failure::UnsupportedSchema, "unsupported_schema"),
            (Failure::InvalidPath, "invalid_path"),
            (Failure::Rejected, "rejected"),
        ] {
            let encoded = serde_json::to_string(&failure).unwrap();
            assert_eq!(encoded, format!(r#""{code}""#));
            assert_eq!(serde_json::from_str::<Failure>(&encoded).unwrap(), failure);
        }
    }

    #[test]
    fn reader_requires_one_envelope_and_clean_eof_within_the_budget() {
        use std::io::{self, Read};

        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("private"))
            }
        }
        let request = br#"{"id":7,"min_schema":1,"max_schema":1,"request":{"op":"describe"}}"#;
        let input = request.as_slice();
        let padding = MAX as u64 - input.len() as u64;
        let padded = |n| input.chain(io::repeat(b' ').take(n));
        let mut out = Vec::new();
        respond_reader(&Native, padded(padding), &mut out).unwrap();
        let mut expected = Vec::new();
        respond(&Native, input, &mut expected).unwrap();
        assert_eq!(out, expected);
        out.clear();
        let mut oversized = padded(padding + 10);
        assert_eq!(
            respond_reader(&Native, &mut oversized, &mut out),
            Err("snapshot exceeds 16 MiB")
        );
        assert_eq!(oversized.into_inner().1.limit(), 9);
        assert_eq!(
            respond_reader(&Native, input.chain(Failed), &mut out),
            Err("snapshot read failed")
        );
        assert_eq!(
            respond_reader(&Native, input.chain(input), &mut out),
            Err("invalid provider request")
        );
        assert!(out.is_empty());
    }

    #[test]
    fn negotiation_precedes_extraction_and_errors_are_opaque() {
        let request = |min, max, file: &str| {
            let data = json!({"id":42,"min_schema":min,"max_schema":max,"request":{
                "op":"extract","file":file,"contents":"private-marker"}});
            let response = handle(&Native, &serde_json::to_vec(&data).unwrap()).unwrap();
            assert_eq!(response.id, 42);
            assert!(
                !serde_json::to_string(&response)
                    .unwrap()
                    .contains("private-marker")
            );
            response.result.err()
        };
        assert_eq!(request(2, 3, "../a"), Some(Failure::UnsupportedSchema));
        assert_eq!(request(2, 1, "../a"), Some(Failure::UnsupportedSchema));
        assert_eq!(request(1, 2, "../a"), Some(Failure::InvalidPath));
        assert_eq!(request(1, 1, "package.json"), Some(Failure::Rejected));
        assert_eq!(request(1, 1, "readme.txt"), None);
    }
}
