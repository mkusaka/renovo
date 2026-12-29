use renovo::lockfile::{NpmRelease, batch::Release, native, validate_npm};
use std::collections::BTreeMap;

const LOCK: &str = "web/package-lock.json";
const BASE: &str = include_str!("../fixtures/npm/base.json");
const EXPECTED: &str = include_str!("../fixtures/npm/expected.json");
const RECORD: &str = include_str!("../fixtures/npm/release.json");

#[test]
fn npm_cli_output_matches_byte_for_byte() {
    let old = r#"{"name":"probe","version":"0.1.0","dependencies":{"picocolors":"1.1.0"}}"#;
    let new = old.replace("1.1.0", "1.1.1");
    let release: Release = serde_json::from_str(RECORD).unwrap();
    let Release::Npm {
        package,
        version,
        resolved,
        integrity,
        ..
    } = &release
    else {
        panic!()
    };
    for newline in ["\n", "\r\n"] {
        let base = BASE.replace('\n', newline);
        let files = BTreeMap::from([(LOCK.into(), base.clone())]);
        let output = native::npm(&files, std::slice::from_ref(&release)).unwrap();
        assert_eq!(output[LOCK], EXPECTED.replace('\n', newline));
        validate_npm(
            old,
            &new,
            &base,
            &output[LOCK],
            &[NpmRelease {
                package,
                version,
                resolved,
                integrity,
            }],
        )
        .unwrap();
        assert!(native::npm(&files, &[release.clone(), release.clone()]).is_err());
    }
}

#[test]
fn rejects_unknown_or_ambiguous_spans() {
    let release: Release = serde_json::from_str(RECORD).unwrap();
    for base in [
        BASE.replace("picocolors", "different"),
        BASE.replacen("1.1.0", "1.0.0", 1),
        BASE.replace("1.1.0", r#"\u0031.1.0"#),
        BASE.replacen('{', r#"{"version":0,"#, 1),
    ] {
        let files = BTreeMap::from([(LOCK.into(), base)]);
        assert!(native::npm(&files, std::slice::from_ref(&release)).is_err());
    }
}
