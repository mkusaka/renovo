use renovo::registry::{releases, releases_for};

const INDEX: &str = r#"apiVersion: v1
entries:
  empty: []
  cache:
  - apiVersion: v2
    annotations:
      example.org/channel: primary
    appVersion: 9.9.9
    dependencies:
    - name: other
      repository: https://example.invalid/charts
      version: 7.0.1
    description: Cache with a long
      description
    name: cache
    urls:
    - charts/cache-2.0.0.tgz
    version: "2.0.0"
  - name: cache
    urls:
    - charts/cache-1.1.0.tgz
    version: '1.1.0'
  other:
    - name: other
      urls:
        - charts/other-8.1.0.tgz
      version: 8.1.0
generated: '2026-01-01T00:00:00Z'
"#;

#[test]
fn only_the_approved_chart_contributes_releases() {
    let read = |package| releases_for("helm", package, INDEX.as_bytes());
    assert_eq!(read("cache").unwrap(), ["1.1.0", "2.0.0"]);
    assert_eq!(read("other").unwrap(), ["8.1.0"]);
    assert!(read("empty").unwrap().is_empty());
    for package in ["unknown", "Cache", "repo/cache", "*"] {
        assert!(read(package).is_err());
    }
    assert!(releases("helm", INDEX.as_bytes()).is_err());
    assert!(releases_for("npm", "cache", INDEX.as_bytes()).is_err());
    let wrapped = format!("---\n# repository index\n{INDEX}").replace('\n', "\r\n");
    assert_eq!(
        releases_for("helm", "cache", wrapped.as_bytes()).unwrap(),
        read("cache").unwrap()
    );
}

#[test]
fn no_partial_results_from_malformed_or_ambiguous_indexes() {
    for bad in [
        INDEX.replace("apiVersion: v1", "apiVersion: v2"),
        INDEX.replace("empty: []", "cache: []"),
        INDEX.replace("8.1.0\ngenerated", "bogus\ngenerated"),
        INDEX.replace("    version: '1.1.0'", ""),
        INDEX.replace("    version: '1.1.0'", "    version: 2.0.0"),
        INDEX.replace("    name: cache", "    name: other"),
        INDEX.replace("    name: cache", "    name: cache\n    name: cache"),
        INDEX.replace("    urls:", "    unused:"),
        INDEX.replace(
            "      version: 8.1.0",
            "      version: 8.1.0\n      version: 9.2.1",
        ),
        INDEX.replace("    name: cache", "    name: *alias"),
        INDEX.replace("    name: cache", "    <<: *alias"),
        INDEX.replace("  cache:", "  cache: &versions"),
        INDEX.replace("  cache:", "  cache:\t"),
        INDEX.replace("    description: Cache", "    description: |"),
        format!("{INDEX}---\n{INDEX}"),
        format!("{INDEX}next: private-value\n"),
        format!("{INDEX}{}", "#".repeat(16_385)),
    ] {
        let error = releases_for("helm", "cache", bad.as_bytes()).unwrap_err();
        assert!(!error.contains("private-value"));
    }
}

#[test]
fn artifact_hub_json_keeps_its_single_package_contract() {
    let details = br#"{"name":"cache","available_versions":[{"version":"1.0.0"}]}"#;
    assert_eq!(releases("helm", details).unwrap(), ["1.0.0"]);
    assert_eq!(releases_for("helm", "cache", details).unwrap(), ["1.0.0"]);
    assert!(releases_for("helm", "other", details).is_err());
}
