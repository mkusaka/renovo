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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    min_schema: u16,
    max_schema: u16,
    id: u64,
    request: Request,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Describe,
    Extract { file: String, contents: String },
    Edit { contents: String, update: Update },
    Releases { datasource: String, body: String },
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

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Failure {
    UnsupportedSchema,
    InvalidPath,
    Rejected,
}

const MAX: usize = 16 * 1024 * 1024;

fn serve(provider: &impl Provider, envelope: Envelope) -> Result<Reply, Failure> {
    if !(envelope.min_schema..=envelope.max_schema).contains(&1) {
        return Err(Failure::UnsupportedSchema);
    }
    match envelope.request {
        Request::Describe => Ok(Reply::Describe {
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
        Request::Edit { contents, update } => {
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
            Ok(Reply::Releases { versions })
        }
    }
}

/// Encode the complete reply before writing anything to a transport.
/// An extraction can expand a small file into many repeated file paths.
pub fn respond(
    provider: &impl Provider,
    bytes: &[u8],
    mut out: impl std::io::Write,
) -> Result<(), &'static str> {
    let response = handle(provider, bytes)?;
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
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|_| "invalid provider request")?;
    Ok(Response {
        schema: 1,
        id: envelope.id,
        result: serve(provider, envelope),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
