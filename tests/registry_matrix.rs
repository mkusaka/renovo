//! One hand-authored page per supported offline datasource. Each page should
//! yield one stable candidate suitable for the manifest matrix.
use renovo::registry::releases;
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn registry_pages_cover_every_matrix_lookup() -> Result<(), String> {
    let pages: BTreeMap<String, Value> =
        serde_json::from_str(include_str!("../fixtures/registry-matrix.json"))
            .map_err(|e| e.to_string())?;
    assert_eq!(pages.len(), 60);
    let matrix: Value = serde_json::from_str(include_str!("../fixtures/provider-matrix.json"))
        .map_err(|e| e.to_string())?;
    for key in matrix["releases"]
        .as_object()
        .ok_or("missing lookups")?
        .keys()
    {
        let (source, _) = key.split_once(':').ok_or("invalid lookup")?;
        assert!(pages.contains_key(source), "missing {source}");
    }
    for (source, page) in pages {
        let raw = page
            .as_str()
            .map_or_else(|| page.to_string(), str::to_owned);
        let pins = releases(&source, raw.as_bytes()).map_err(|e| format!("{source}: {e}"))?;
        assert_eq!(pins.len(), 1, "{source}");
        assert_eq!(
            pins[0].strip_prefix('v').unwrap_or(&pins[0]),
            "1.4.5",
            "{source}"
        );
        let error =
            releases(&source, br#"{"error":"private diagnostic"}"#).expect_err("invalid input");
        assert!(!error.contains("private"), "{source}");
    }
    Ok(())
}

#[test]
fn mixed_pages_and_invalid_runtime_tags() -> Result<(), String> {
    for source in ["python-version", "rust", "ruby-version"] {
        assert!(releases(source, br#"[{"name":"nightly"},{"name":"1.0.0-rc.2"}]"#)?.is_empty());
        assert!(releases(source, br#"[{"name":"1.2.3"},{}]"#).is_err());
    }
    assert!(releases("conan", br#"{"results":["widget/1.0.0","other/1.2.3"]}"#).is_err());
    assert!(releases("conan", br#"{"results":["widget/1.0.0@org/other"]}"#).is_err());
    assert!(releases("git-tags", b"not-an-object\trefs/tags/v1.0.0\n").is_err());
    Ok(())
}

#[test]
fn preserve_registry_scope_and_availability() -> Result<(), String> {
    for (source, page) in [
        ("aws-eks-addon", r#"{"addons":[{},{}]}"#),
        (
            "aws-rds",
            r#"{"DBEngineVersions":[{"Engine":"a","EngineVersion":"1.0.0"},{"Engine":"b","EngineVersion":"2.0.0"}]}"#,
        ),
        ("azure-tags", r#"{"value":[{"name":"refs/heads/main"}]}"#),
        ("julia-general-metadata", r#"["1.2.3"]"#),
    ] {
        assert!(releases(source, page.as_bytes()).is_err(), "{source}");
    }
    let yanked = br#"["1.2.3"]
git-tree-sha1="0000000000000000000000000000000000000001"
yanked=true
"#;
    assert!(releases("julia-general-metadata", yanked)?.is_empty());
    Ok(())
}
