#[path = "support/leaf.rs"]
mod transaction;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const CATALOG: &str = "gradle/libs.versions.toml";
const XML: &str = "gradle/verification-metadata.xml";

fn sample() -> Value {
    serde_json::from_str(include_str!("support/gradle_verification.json")).unwrap()
}
fn request() -> Value {
    sample()["request"].take()
}
fn verify(v: &Value) -> Result<Value, &'static str> {
    renovo::publish::gradle(
        &serde_json::to_vec(v).unwrap(),
        "weekly",
        &"a".repeat(40),
        false,
    )
}
#[test]
fn approved_pairs_preserve_unrelated_metadata_and_require_a_dedicated_transaction() {
    let req = request();
    assert_eq!(verify(&req).unwrap(), sample()["expected"]);
    let group = serde_json::from_value(req["group"].clone()).unwrap();
    let files = serde_json::from_value(req["files"].clone()).unwrap();
    assert!(renovo::publish::reconstruct(&group, &files).is_err());
}
#[test]
fn ambiguous_catalog_aliases_cannot_edit_shared_versions() {
    let source = "[versions]\nalpha-ver='1.0.0'\n[libraries]\nalpha={module='org.example:alpha',version.ref='alpha-ver'}\n";
    assert_eq!(
        renovo::providers::extract(CATALOG, source).unwrap().len(),
        1
    );
    for ambiguous in [
        format!("{source}other={{module='org.example:other',version.ref='alpha-ver'}}\n"),
        format!("{source}[plugins]\nother={{id='other',version.ref='alpha_ver'}}\n"),
        source.replace("[libraries]", "alpha_ver='1.1.0'\n[libraries]"),
        source.replace(
            "version.ref='alpha-ver'",
            "version={ref='alpha-ver',strictly='1.0.0'}",
        ),
    ] {
        assert!(
            renovo::providers::extract(CATALOG, &ambiguous)
                .unwrap()
                .is_empty()
        );
    }
}
#[test]
fn untrusted_xml_and_unsupported_verification_modes_are_held() {
    let req = request();
    for (original, altered) in [
        ("<configuration>", "<configuration trust='all'>"),
        ("<components>", "<components><trusted-keys/>"),
        ("<verify-metadata>true", "<verify-metadata>false"),
        ("<verify-signatures>false", "<verify-signatures>true"),
        (
            "<verification-metadata ",
            "<!DOCTYPE verification-metadata [<!ELEMENT verification-metadata ANY>]><verification-metadata ",
        ),
        ("<sha256 ", "<sha512 "),
        ("</artifact>", "<sha256 value='bad'/></artifact>"),
        ("alpha-1.0.0.jar", "alpha-1.0.0.pom"),
        ("name=\"other\"", "name=\"widget\""),
        ("<components>", "<?unsupported instruction?><components>"),
    ] {
        let mut bad = req.clone();
        let xml = bad["files"][XML]
            .as_str()
            .unwrap()
            .replacen(original, altered, 1);
        assert_ne!(xml, bad["files"][XML]);
        bad["before"][XML] = format!("{:x}", Sha256::digest(xml.as_bytes())).into();
        bad["files"][XML] = xml.into();
        let result = sample()["expected"][XML]
            .as_str()
            .unwrap()
            .replacen(original, altered, 1);
        bad["after"][XML] = format!("{:x}", Sha256::digest(result.as_bytes())).into();
        assert!(verify(&bad).is_err(), "{original}");
    }
}
#[test]
fn mismatched_archive_evidence_and_incomplete_groups_are_held() {
    let req = request();
    for pointer in [
        "/before/gradle~1libs.versions.toml",
        "/after/gradle~1verification-metadata.xml",
        "/trusted/0/new/0/data_base64",
        "/trusted/1/old/1/sha256",
        "/trusted/0/package",
        "/revision",
        "/group/updates/0/dep/manager",
    ] {
        let mut bad = req.clone();
        *bad.pointer_mut(pointer).unwrap() = "unreviewed".into();
        assert!(verify(&bad).is_err());
    }
    let mut bad = req.clone();
    bad["trusted"][0]["new"].as_array_mut().unwrap().reverse();
    assert!(verify(&bad).is_err());
    for pointer in [
        "/trusted",
        "/group/updates",
        "/trusted/1/new",
        "/trusted/0/old",
    ] {
        let mut bad = req.clone();
        let list = bad.pointer_mut(pointer).unwrap().as_array_mut().unwrap();
        list.pop();
        assert!(verify(&bad).is_err());
        let list = bad.pointer_mut(pointer).unwrap().as_array_mut().unwrap();
        list.push(list[0].clone());
        assert!(verify(&bad).is_err());
    }
}
#[test]
fn recomputed_hash_cannot_substitute_another_pom_or_plain_text_for_a_jar() {
    let req = request();
    for (index, data) in [
        (
            1,
            STANDARD
                .decode(req["trusted"][1]["new"][1]["data_base64"].as_str().unwrap())
                .unwrap(),
        ),
        (0, b"not a zip archive".to_vec()),
    ] {
        let mut bad = req.clone();
        let digest = format!("{:x}", Sha256::digest(&data));
        let item = &mut bad["trusted"][0]["new"][index];
        let xml = sample()["expected"][XML]
            .as_str()
            .unwrap()
            .replace(item["sha256"].as_str().unwrap(), &digest);
        item["data_base64"] = STANDARD.encode(data).into();
        item["sha256"] = digest.into();
        bad["after"][XML] = format!("{:x}", Sha256::digest(xml.as_bytes())).into();
        assert!(verify(&bad).is_err());
    }
}
#[test]
fn paired_branch_is_create_only_and_holds_unmodeled_locks() {
    transaction::commit(
        request(),
        sample()["expected"].take(),
        "verify-gradle",
        "branch-gradle",
    );
    transaction::reject(request(), "branch-gradle", "gradle.lockfile");
    transaction::reject(
        request(),
        "branch-gradle",
        "nested/gradle/verification-metadata.xml",
    );
}
#[test]
fn omitted_verification_metadata_still_blocks_an_ordinary_branch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let req = transaction::baseline(path, request());
    let before = transaction::git(path, &["show-ref"]);
    let snapshot = json!({"revision":req["revision"],"files":{(CATALOG):req["files"][CATALOG]},"config":"{groupName:'weekly'}","releases":{"maven:org.example:alpha":["1.1.0"],"maven:org.example:widget":["1.1.0"]}});
    assert!(
        !transaction::cli(path, "branch", "weekly", &snapshot)
            .status
            .success()
    );
    assert_eq!(transaction::git(path, &["show-ref"]), before);
}
