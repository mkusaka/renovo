//! Replay two ordered GET traces. No credentials, network access or live output envelope.
use super::{Approval, Result, inspect};
use crate::unique_json::Unique;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
use zeroize::Zeroizing;

const INVALID: &str = "invalid GitLab status replay";
const LIMIT: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replay {
    schema: u8,
    scope: Unique<false>,
    responses: [Entry; 10],
}

#[derive(Deserialize)]
#[serde(transparent)]
struct Entry(#[serde(deserialize_with = "crate::unique_json::object")] Response);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    path: String,
    body: Unique<true>,
}

/// Evaluate the live inspector against a credential-free supervisor fixture.
pub fn replay(input: impl Read) -> Result<Value> {
    let mut data = Zeroizing::new(Vec::with_capacity(LIMIT + 1));
    input
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() > LIMIT {
        return Err(INVALID);
    }
    let replay: Replay = crate::unique_json::from_object(&data).map_err(|_| INVALID)?;
    let Unique(mut scope) = replay.scope;
    let fields = scope.as_object_mut().ok_or(INVALID)?;
    if replay.schema != 1 || fields.contains_key("bearer") {
        return Err(INVALID);
    }
    // The shared approval decoder requires a nonempty token. This sentinel
    // exists only in this function, whose reader consumes local values.
    fields.insert("bearer".into(), json!("offline"));
    let bytes = serde_json::to_vec(&scope).map_err(|_| INVALID)?;
    if bytes.len() > 16384 {
        return Err(INVALID);
    }
    let approval: Approval<'_> = crate::unique_json::from_object(&bytes).map_err(|_| INVALID)?;
    let mut responses = replay.responses.into_iter();
    let observed = inspect(&approval, |path| {
        let Entry(response) = responses.next().ok_or(INVALID)?;
        if response.path != path {
            return Err(INVALID);
        }
        let bytes = serde_json::to_vec(&response.body.0).map_err(|_| INVALID)?;
        Ok(Zeroizing::new(bytes))
    })?;
    if responses.next().is_some() {
        return Err(INVALID);
    }
    Ok(json!({"offline":true,"observation":observed}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitlab::STALE;

    const FIXTURE: &str = include_str!("../../fixtures/public-gitlab-status.json");

    #[test]
    fn trace_is_exact_and_cannot_call_live_status() {
        let report = replay(FIXTURE.as_bytes()).unwrap();
        assert_eq!(report["offline"], true);
        assert_eq!(report["observation"]["merge_request"]["iid"], 42);
        assert!(serde_json::from_str::<Approval<'_>>(FIXTURE).is_err());
        assert_eq!(replay(std::io::repeat(0)), Err(INVALID));
        let mut capture: Value = serde_json::from_str(FIXTURE).unwrap();
        capture["responses"][5]["path"] = json!("other");
        assert_eq!(replay(capture.to_string().as_bytes()), Err(INVALID));
    }

    #[test]
    fn duplicate_scope_or_body_keys_are_rejected_before_projection() {
        for field in ["project_id", "state"] {
            let key = format!(r#""{field}":"#);
            let duplicate = FIXTURE.replace(&key, &format!("{key}null,{key}"));
            assert_ne!(duplicate, FIXTURE);
            assert_eq!(replay(duplicate.as_bytes()), Err(INVALID));
        }
        let mut capture: Value = serde_json::from_str(FIXTURE).unwrap();
        capture["scope"]["bearer"] = json!("unused");
        assert_eq!(replay(capture.to_string().as_bytes()), Err(INVALID));
        capture["scope"].as_object_mut().unwrap().remove("bearer");
        capture["responses"][6]["body"][0]["draft"] = json!(false);
        assert_eq!(replay(capture.to_string().as_bytes()), Err(STALE));
    }
}
