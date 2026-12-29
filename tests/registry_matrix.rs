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
    assert_eq!(pages.len(), 78);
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

#[test]
fn reject_mixed_packages_and_incomplete_pages() {
    for (source, body) in [
        (
            "deb",
            "Package: one\nVersion: 1.0.0\n\nPackage: two\nVersion: 2.0.0\n",
        ),
        ("apk", "P:one\nV:1.0.0\n\nP:one\n"),
        (
            "rpm",
            r#"<metadata><package type="rpm"><name>foo</name><version epoch="1" ver="1.0.0"/></package></metadata>"#,
        ),
        (
            "jenkins-plugins",
            r#"{"plugins":{"x":{"1.0.0":{"version":"1.2.3"}}}}"#,
        ),
        (
            "typst",
            r#"[{"name":"one","version":"1.0.0"},{"name":"two","version":"2.0.0"}]"#,
        ),
        (
            "cpan",
            r#"{"hits":{"hits":[{"_source":{"version":"1.0.0"}}]}}"#,
        ),
        (
            "azure-pipelines-tasks",
            r#"{"value":[{"id":"widget","version":{"major":1,"minor":0}}]}"#,
        ),
        ("unpkg", r#"{"version":"1.0.0"}"#),
    ] {
        assert!(releases(source, body.as_bytes()).is_err(), "{source}");
    }
}

#[test]
fn package_aware_response_parsing_rejects_conflicting_metadata() -> Result<(), String> {
    use renovo::registry::releases_for;
    for (source, expected, body) in [
        (
            "npm",
            "widget",
            r#"{"name":"private","versions":{"1.2.3":{}}}"#,
        ),
        (
            "npm",
            "widget",
            r#"{"name":"widget","versions":{"1.2.3":{"name":"private"}}}"#,
        ),
        (
            "pypi",
            "widget",
            r#"{"info":{"name":"private"},"releases":{"1.2.3":[{}]}}"#,
        ),
        (
            "crate",
            "widget",
            r#"{"crate":{"id":"widget"},"versions":[{"crate":"private","num":"1.2.3","yanked":false}]}"#,
        ),
        ("docker", "widget", r#"{"name":"private","tags":["1.2.3"]}"#),
        (
            "maven",
            "org:widget",
            "<metadata><groupId>org</groupId><artifactId>private</artifactId><versioning><versions><version>1.2.3</version></versions></versioning></metadata>",
        ),
        (
            "packagist",
            "org/widget",
            r#"{"packages":{"org/private":[{"version":"1.2.3"}]}}"#,
        ),
        ("conan", "widget", r#"{"results":["private/1.2.3"]}"#),
        (
            "typst",
            "widget",
            r#"[{"name":"private","version":"1.2.3"}]"#,
        ),
    ] {
        assert_eq!(releases(source, body.as_bytes())?, ["1.2.3"]);
        let error = releases_for(source, expected, body.as_bytes()).expect_err("package confusion");
        assert!(!error.contains("private"), "{source}");
    }
    assert_eq!(
        releases_for(
            "pypi",
            "My_Package",
            br#"{"info":{"name":"my-package"},"releases":{"1.2.3":[{}]}}"#
        )?,
        ["1.2.3"]
    );
    assert_eq!(
        releases_for(
            "docker",
            "redis",
            br#"{"name":"library/redis","tags":["1.2.3"]}"#
        )?,
        ["1.2.3"]
    );
    Ok(())
}

#[test]
fn variants_are_checked_before_planning() {
    for (source, page) in [
        (
            "sbt-plugin",
            r#"<ivy-module><info organisation="org" module="plugin" revision="1.4.5"/></ivy-module>"#,
        ),
        (
            "sbt-package",
            "<metadata><groupId>wrong</groupId><artifactId>foo</artifactId><versioning><versions><version>1.4.5</version></versions></versioning></metadata>",
        ),
        (
            "custom",
            r#"{"packageName":"org:other","releases":[{"version":"1.4.5"}]}"#,
        ),
        (
            "nextcloud",
            r#"{"id":"another","releases":[{"version":"1.4.5"}]}"#,
        ),
    ] {
        assert!(renovo::registry::releases_for(source, "org:widget", page.as_bytes()).is_err());
    }
    assert!(
        releases(
            "artifactory",
            br#"{"results":[{"version":"1.4.5","integration":"no"}]}"#
        )
        .is_err()
    );
}

#[test]
fn identity_checks_extend_to_package_indexes_and_search_pages() -> Result<(), String> {
    use renovo::registry::releases_for;
    for (source, name, page) in [
        ("apk", "widget", "P:widget\nV:1.2.3\n"),
        ("deb", "widget", "Package: widget\nVersion: 1.2.3\n"),
        (
            "rpm",
            "widget",
            r#"<metadata><package type="rpm"><name>widget</name><version ver="1.2.3"/></package></metadata>"#,
        ),
        (
            "cpan",
            "Org::Widget",
            r#"{"hits":{"hits":[{"_source":{"distribution":"Org-Widget","version":"1.2.3"}}]}}"#,
        ),
        (
            "puppet-forge",
            "org-widget",
            r#"{"results":[{"module":{"slug":"org-widget"},"version":"1.2.3"}]}"#,
        ),
        (
            "galaxy-collection",
            "org.widget",
            r#"{"data":[{"namespace":"org","name":"widget","version":"1.2.3"}]}"#,
        ),
        (
            "aws-rds",
            "widget",
            r#"{"DBEngineVersions":[{"Engine":"widget","EngineVersion":"1.2.3"}]}"#,
        ),
        (
            "aws-eks-addon",
            "widget",
            r#"{"addons":[{"addonName":"widget","addonVersions":[{"addonVersion":"1.2.3"}]}]}"#,
        ),
    ] {
        assert_eq!(releases_for(source, name, page.as_bytes())?, ["1.2.3"]);
        assert!(
            releases_for(source, "different", page.as_bytes()).is_err(),
            "{source}"
        );
    }
    assert!(releases_for("maven","org:widget",b"<metadata><groupId>org</groupId><artifactId>widget</artifactId><artifactId>other</artifactId><versioning><versions/></versioning></metadata>").is_err());
    Ok(())
}
