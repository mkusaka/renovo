//! Compare the v1 provider process to native calls. Reconciliation remains a
//! separate supervisor command and cannot be requested over provider RPC.
#![cfg(unix)]

use renovo::protocol::{
    Native, Provider,
    client::{Client, Frame},
    process::exchange,
};
use renovo::{planner, scm};
use std::{collections::BTreeMap, path::Path, time::Duration};

const EXECUTABLE: &str = env!("CARGO_BIN_EXE_renovo");
const TIMEOUT: Duration = Duration::from_secs(10);

#[test]
fn process_replays_actions_and_runner_plans_without_touching_scripts() -> Result<(), String> {
    let child = Client::connect(|msg, out| exchange(Path::new(EXECUTABLE), TIMEOUT, msg, out))?;
    let file = ".github/workflows/check.yml";
    let source = "jobs:\r\n  build:\r\n    runs-on: ubuntu-22.04-arm\r\n    steps:\r\n      - uses: example/build@v1.2.3\r\n      - uses: example/build@v1.2.3\r\n      - run: |\r\n          uses: example/build@v1.2.3\r\n      - uses: example/build@aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa # v1.2.3\r\n";
    let deps = child.extract(file, source)?;
    assert_eq!(deps, Native.extract(file, source)?);
    assert_eq!(deps.len(), 2);
    let mut releases = BTreeMap::new();
    for (name, source, page) in [
        ("example/build", "github-tags", r#"[{"name":"v1.3.0"}]"#),
        (
            "ubuntu-arm",
            "github-runners",
            r#"{"name":"ubuntu-arm","releases":[{"version":"24.04"},{"version":"26.04","isStable":false}]}"#,
        ),
    ] {
        let versions = child.releases(source, page.as_bytes())?;
        assert_eq!(versions, Native.releases(source, page.as_bytes())?);
        releases.insert(format!("{source}:{name}"), versions);
    }
    let config = "{groupName:'workflow',separateMajorMinor:false}";
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one workflow plan".into());
    };
    assert_eq!(group.updates.len(), 2);
    let mut body = source.to_owned();
    for update in &group.updates {
        let changed = child.edit(&body, update)?;
        assert_eq!(changed, Native.edit(&body, update)?);
        assert!(child.edit(&changed, update).is_err());
        body = changed;
    }
    assert_eq!(
        body,
        source
            .replace(
                "- uses: example/build@v1.2.3",
                "- uses: example/build@v1.3.0"
            )
            .replace("ubuntu-22.04-arm", "ubuntu-24.04-arm")
    );
    assert!(planner::plan(config, &child.extract(file, &body)?, &releases)?.is_empty());
    Ok(())
}

#[test]
fn offline_gitlab_replay_cannot_become_a_provider_operation()
-> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let evidence = include_bytes!("../fixtures/gitlab-replay.json");
    let expected = serde_json::to_value(scm::decisions(evidence)?)?;
    let mut supervisor = Command::new(EXECUTABLE)
        .arg("scm")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    supervisor
        .stdin
        .take()
        .ok_or("missing stdin")?
        .write_all(evidence)?;
    let result = supervisor.wait_with_output()?;
    assert!(result.status.success() && result.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&result.stdout)?,
        expected
    );
    assert!(
        exchange(
            Path::new(EXECUTABLE),
            TIMEOUT,
            evidence,
            &mut Frame::default()
        )
        .is_err()
    );
    Ok(())
}
