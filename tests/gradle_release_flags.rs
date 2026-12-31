//! Keep raw release inventory separate from Gradle planning metadata.
use renovo::registry::{planning_releases_for, releases_for};
use std::io::Write;
use std::process::{Command, Stdio};

const SOURCE: &str = "gradle-version";
const PACKAGE: &str = "gradle";
const CHANNELS: &[u8] = br#"[
    {"version":"8.5.0"},
    {"version":"8.5.1","snapshot":true},
    {"version":"8.5.2","nightly":true},
    {"version":"8.5.3","snapshot":true,"nightly":true,"broken":true},
    {"version":"8.5.4","snapshot":false,"nightly":false,"broken":false},
    {"version":"8.5.4"}
]"#;
const BROKEN: &[u8] = br#"[
    {"version":"8.5.0"},{"version":"8.5.1","broken":true},{"version":"8.5.2"}
]"#;

#[test]
fn inventory_keeps_raw_names_while_planning_excludes_channels() -> Result<(), String> {
    assert_eq!(
        releases_for(SOURCE, PACKAGE, CHANNELS)?,
        ["8.5.0", "8.5.1", "8.5.2", "8.5.3", "8.5.4"]
    );
    assert_eq!(
        planning_releases_for(SOURCE, PACKAGE, CHANNELS)?,
        ["8.5.0", "8.5.4"]
    );
    assert!(
        planning_releases_for(
            SOURCE,
            PACKAGE,
            br#"[{"version":"9.0.0","snapshot":true},{"version":"9.0.1","nightly":true}]"#,
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn broken_release_is_not_a_yanked_name_and_requires_absent_context() -> Result<(), String> {
    assert_eq!(
        releases_for(SOURCE, PACKAGE, BROKEN)?,
        ["8.5.0", "8.5.1", "8.5.2"]
    );
    assert_eq!(
        planning_releases_for(SOURCE, PACKAGE, BROKEN).unwrap_err(),
        "Gradle broken release requires deprecation context"
    );
    Ok(())
}

#[test]
fn malformed_or_conflicting_flags_never_return_partial_plans() {
    for data in [
        r#"[{"version":"8.5.0"},{"version":"8.5.1","snapshot":"false"}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","nightly":null}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","snapshot":true,"broken":0}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.0","snapshot":true}]"#,
        r#"[{"version":"8.5.0","nightly":true},{"version":"8.5.0","snapshot":true}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","snapshot":true,"snapshot":false}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","yanked":true}]"#,
        r#"[{"version":"8.5.0"},{"version":"","snapshot":true}]"#,
    ] {
        assert!(planning_releases_for(SOURCE, PACKAGE, data.as_bytes()).is_err());
    }
}

#[test]
fn cli_name_only_planning_never_falls_back_to_raw_inventory()
-> Result<(), Box<dyn std::error::Error>> {
    let invoke = |command: &str, data: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .args([command, SOURCE, PACKAGE])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child.stdin.take().unwrap().write_all(data)?;
        child.wait_with_output()
    };
    let success = invoke("releases-for-plan", CHANNELS)?;
    assert!(success.status.success());
    assert!(success.stderr.is_empty());
    let versions: Vec<String> = serde_json::from_slice(&success.stdout)?;
    assert_eq!(versions, ["8.5.0", "8.5.4"]);
    let held = invoke("releases-for-plan", BROKEN)?;
    assert!(!held.status.success());
    assert!(held.stdout.is_empty());
    let inventory = invoke("releases-for", BROKEN)?;
    assert!(inventory.status.success());
    let versions: Vec<String> = serde_json::from_slice(&inventory.stdout)?;
    assert_eq!(versions, ["8.5.0", "8.5.1", "8.5.2"]);
    Ok(())
}
