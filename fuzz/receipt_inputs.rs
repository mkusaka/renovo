//! Fixed independent receipt fixtures with bounded in-memory field variation.
//! This exercises preview parsers only: no archive execution or file writes.
use serde_json::{Value, json};
use std::sync::OnceLock;

type Sample = (Value, Value);
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn fixture(selector: u8) -> &'static [Sample] {
    static SWIFT: OnceLock<Vec<Sample>> = OnceLock::new();
    static TERRAFORM: OnceLock<Vec<Sample>> = OnceLock::new();
    static PIP: OnceLock<Vec<Sample>> = OnceLock::new();
    match selector {
        b'S' => SWIFT.get_or_init(|| {
            let captured: Value =
                serde_json::from_str(include_str!("../tests/support/swift_exact_pins.json"))
                    .unwrap();
            captured["cases"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| c["expected"].is_object())
                .map(|c| (c["request"].clone(), c["expected"].clone()))
                .collect()
        }),
        b'T' => TERRAFORM.get_or_init(|| {
            let captured: Value =
                serde_json::from_str(include_str!("../tests/support/terraform_mirror_lock.json"))
                    .unwrap();
            captured["cases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| (c["payload"].clone(), c["expected"].clone()))
                .collect()
        }),
        b'F' => PIP.get_or_init(|| {
            let captured: Value =
                serde_json::from_str(include_str!("../tests/support/pip_hash_set.json")).unwrap();
            vec![(captured["request"].clone(), captured["expected"].clone())]
        }),
        _ => unreachable!(),
    }
}

fn verify(selector: u8, bytes: &[u8], name: &str, base: &str) -> Result<Value, &'static str> {
    match selector {
        b'S' => renovo::lockfile::swift::verify(bytes, name, base)
            .map(|v| serde_json::to_value(v).unwrap()),
        b'T' => renovo::lockfile::terraform::verify(bytes, name, base),
        b'F' => renovo::lockfile::pip::hash_set::verify(bytes, name, base)
            .map(|v| serde_json::to_value(v).unwrap()),
        _ => unreachable!(),
    }
}

fn replace_string(field: &mut Value, text: &str) -> bool {
    let unchanged = field.as_str() == Some(text);
    *field = json!(text);
    unchanged
}

fn digit(byte: u8) -> usize {
    if byte.is_ascii_digit() {
        usize::from(byte - b'0')
    } else {
        usize::from(byte)
    }
}

pub fn check(selector: u8, input: &[u8]) {
    let [case, mode, slot, tail @ ..] = input else {
        return;
    };
    let Ok(value) = std::str::from_utf8(tail) else {
        return;
    };
    let samples = fixture(selector);
    let (original, expected) = &samples[digit(*case) % samples.len()];
    let mut request = original.clone();
    let name = original["group"]["name"].as_str().unwrap();
    let paths: Vec<_> = original["files"].as_object().unwrap().keys().collect();
    let path = paths[digit(*slot) % paths.len()];
    let receipt_count = original["trusted"].as_array().unwrap().len();
    let receipt = digit(*slot) % receipt_count;
    // Mutate only a selected exact byte-bound field or closed roster;
    // leave all other independent receipt bindings frozen. Thus accepting
    // an alternate representation is not inferred from the implementation.
    let unchanged = match digit(*mode) % 10 {
        0 => true,
        1 => replace_string(&mut request["revision"], value),
        2 => replace_string(&mut request["group"]["name"], value),
        3 => {
            request["files"].as_object_mut().unwrap().remove(path);
            false
        }
        4 => {
            request["files"]["extra.fixture.txt"] = json!("untouched");
            false
        }
        5 => {
            request["trusted"].as_array_mut().unwrap().remove(receipt);
            false
        }
        6 => {
            let duplicate = request["trusted"][receipt].clone();
            request["trusted"].as_array_mut().unwrap().push(duplicate);
            false
        }
        7 => {
            if selector == b'T' {
                replace_string(&mut request["trusted"][receipt]["zip_sha256"], value)
            } else {
                replace_string(&mut request["files"][path.as_str()], value)
            }
        }
        8 => match selector {
            b'T' => replace_string(&mut request["trusted"][receipt]["content_hash"], value),
            b'S' => replace_string(&mut request["source_sha256"][path.as_str()], value),
            b'F' => replace_string(&mut request["source_sha256"], value),
            _ => unreachable!(),
        },
        _ => {
            match selector {
                b'T' => {
                    // Omit exactly one originally required platform, leaving
                    // original old/new rectangle receipts otherwise intact.
                    let platforms = request["platforms"].as_array_mut().unwrap();
                    let i = digit(*slot) % platforms.len();
                    platforms.remove(i);
                    false
                }
                b'S' => replace_string(&mut request["replacement_sha256"][path.as_str()], value),
                b'F' => replace_string(&mut request["replacement_sha256"], value),
                _ => unreachable!(),
            }
        }
    };
    let bytes = serde_json::to_vec(&request).unwrap();
    let outcome = verify(selector, &bytes, name, BASE);
    assert_eq!(outcome.is_ok(), unchanged);
    assert_eq!(outcome, verify(selector, &bytes, name, BASE));
    if let Ok(proposal) = outcome {
        // The independent SDK-derived projection pins all original and
        // untouched lines, not merely the values specifically mutated.
        assert_eq!(proposal, *expected);
        let replacement = proposal.as_object().unwrap();
        assert_eq!(replacement.len(), paths.len());
        for (file, output) in replacement {
            assert!(paths.iter().any(|p| p.as_str() == file.as_str()));
            assert!(output.is_string());
            assert_ne!(output, &original["files"][file.as_str()]);
        }
        assert!(verify(selector, &bytes, "unapproved-group", BASE).is_err());
        assert!(verify(selector, &bytes, name, OTHER_BASE).is_err());
        for (file, output) in replacement {
            request["files"][file.as_str()] = output.clone();
        }
        assert!(verify(selector, &serde_json::to_vec(&request).unwrap(), name, BASE).is_err());
    }
}

#[cfg(test)]
#[test]
fn exact_field_replays_keep_all_independent_projection_bytes() {
    for selector in [b'S', b'T', b'F'] {
        for (case, (request, _)) in fixture(selector).iter().enumerate() {
            let files = request["files"].as_object().unwrap();
            let paths: Vec<_> = files.keys().collect();
            for slot in 0..request["trusted"].as_array().unwrap().len() {
                let path = paths[slot % paths.len()].as_str();
                let mut controls = vec![(1, &request["revision"]), (2, &request["group"]["name"])];
                match selector {
                    b'T' => controls.extend([
                        (7, &request["trusted"][slot]["zip_sha256"]),
                        (8, &request["trusted"][slot]["content_hash"]),
                    ]),
                    b'S' => controls.extend([
                        (7, &request["files"][path]),
                        (8, &request["source_sha256"][path]),
                        (9, &request["replacement_sha256"][path]),
                    ]),
                    b'F' => controls.extend([
                        (7, &request["files"][path]),
                        (8, &request["source_sha256"]),
                        (9, &request["replacement_sha256"]),
                    ]),
                    _ => unreachable!(),
                }
                for (mode, field) in controls {
                    let mut data = vec![case as u8, mode, slot as u8];
                    data.extend_from_slice(field.as_str().unwrap().as_bytes());
                    check(selector, &data);
                }
            }
        }
    }
}
