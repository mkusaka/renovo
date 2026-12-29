use renovo::planner::{
    maintenance::{Window, inspect},
    plan,
};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

const MONDAY: u64 = 1_704_067_200;

#[test]
fn maintenance_is_a_window_only_and_cannot_enable_planning() -> Result<(), &'static str> {
    let input = "{extends:['config:best-practices'],automerge:true,packageRules:[{matchManagers:['npm'],automerge:true}]}";
    assert_eq!(inspect("{}", MONDAY)?.maintenance_window, Window::Disabled);
    assert_eq!(inspect(input, MONDAY)?.other_root_fields, 2);
    assert_eq!(
        inspect(input, MONDAY + 14399)?.maintenance_window,
        Window::InsideWindow
    );
    assert_eq!(
        inspect(input, MONDAY + 14400)?.maintenance_window,
        Window::OutsideWindow
    );
    for unsupported in [
        input,
        "{lockFileMaintenance:{enabled:true}}",
        "{extends:[':maintainLockFilesWeekly']}",
    ] {
        assert!(plan(unsupported, &[], &BTreeMap::new()).is_err());
    }
    Ok(())
}

#[test]
fn ordered_maintenance_settings_keep_local_calendar_boundaries() -> Result<(), &'static str> {
    let monthly = "{extends:[':maintainLockFilesWeekly',':maintainLockFilesMonthly',':maintainLockFilesDisabled'],lockFileMaintenance:{enabled:true}}";
    assert_eq!(
        inspect(monthly, MONDAY + 7 * 86400)?.maintenance_window,
        Window::OutsideWindow
    );
    assert_eq!(
        inspect(monthly, MONDAY + 31 * 86400)?.maintenance_window,
        Window::InsideWindow
    );
    let weekly =
        "{extends:[':maintainLockFilesMonthly',':maintainLockFilesWeekly'], timezone:'Asia/Tokyo'}";
    assert_eq!(
        inspect(weekly, MONDAY - 9 * 3600)?.maintenance_window,
        Window::InsideWindow
    );
    assert_eq!(
        inspect(weekly, MONDAY - 5 * 3600)?.maintenance_window,
        Window::OutsideWindow
    );
    let nested = "{lockFileMaintenance:{enabled:true,extends:['schedule:monthly']}}";
    let inherited =
        "{extends:[':maintainLockFilesWeekly'],lockFileMaintenance:{extends:['schedule:monthly']}}";
    assert_eq!(
        inspect(nested, MONDAY + 7 * 86400)?.maintenance_window,
        Window::OutsideWindow
    );
    assert_eq!(
        inspect(inherited, MONDAY + 7 * 86400)?.maintenance_window,
        Window::InsideWindow
    );
    let disabled = "{extends:['config:best-practices'],lockFileMaintenance:{enabled:false}}";
    assert_eq!(
        inspect(disabled, MONDAY)?.maintenance_window,
        Window::Disabled
    );
    let reset = "{lockFileMaintenance:{enabled:true,extends:['schedule:weekly'],schedule:[]}}";
    assert_eq!(
        inspect(reset, MONDAY + 86400)?.maintenance_window,
        Window::InsideWindow
    );
    Ok(())
}

#[test]
fn unclear_maintenance_policies_do_not_produce_an_open_window() {
    for input in [
        "{extends:['local:private']}",
        "{extends:['config:best-practices'],extends:[]}",
        "{lockFileMaintenance:null}",
        "{lockFileMaintenance:{enabled:'true'}}",
        "{lockFileMaintenance:{enabled:false,schedule:['whenever']}}",
        "{lockFileMaintenance:{extends:[':maintainLockFilesWeekly']}}",
        "{lockFileMaintenance:{enabled:true,postUpgradeTasks:[]}}",
        "{packageRules:[{extends:[':maintainLockFilesWeekly']}]}",
        "{packageRules:[{lockFileMaintenance:{enabled:true}}]}",
        "{packageRules:[{schedule:[]}]}",
        "{npm:{lockFileMaintenance:{enabled:true}}}",
        "{timezone:'invalid'}",
    ] {
        assert!(inspect(input, MONDAY).is_err());
    }
    assert!(inspect(&" ".repeat(1024 * 1024 + 1), MONDAY).is_err());
}

#[test]
fn maintenance_cli_never_returns_input_values() -> std::io::Result<()> {
    for (input, ok) in [
        (
            "{extends:['config:best-practices'],$schema:'sensitive'}",
            true,
        ),
        ("{extends:['sensitive']}", false),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
        cmd.env_clear();
        if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", path);
        }
        let mut child = cmd
            .args(["inspect-maintenance", "1704067200"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .expect("piped")
            .write_all(input.as_bytes())?;
        let result = child.wait_with_output()?;
        assert_eq!(result.status.success(), ok);
        assert!(!String::from_utf8_lossy(&result.stderr).contains("sensitive"));
        if ok {
            let value: serde_json::Value = serde_json::from_slice(&result.stdout)?;
            assert_eq!(
                value,
                serde_json::json!({"maintenance_window":"inside_window","other_root_fields":1})
            );
        } else {
            assert!(result.stdout.is_empty());
        }
    }
    Ok(())
}
