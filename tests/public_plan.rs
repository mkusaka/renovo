use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn public_plan_preflights_every_permit_and_never_prints_rejected_names() {
    let base: Value = serde_json::from_str(include_str!("../fixtures/public-plan.json")).unwrap();
    for change in [
        "mixed",
        "unapproved",
        "duplicated",
        "wrong-manager",
        "url",
        "missing",
        "token",
    ] {
        let mut input = base.clone();
        match change {
            "mixed" => input["snapshot"]["releases"] = json!({"npm:picocolors":["1.1.1"]}),
            "unapproved" => input["permits"][0]["package"] = json!("other"),
            "duplicated" => input["permits"] = json!([base["permits"][0], base["permits"][0]]),
            "wrong-manager" => input["permits"][0]["manager"] = json!("dockerfile"),
            "url" => input["permits"][0]["url"] = json!("https://example.invalid"),
            "missing" => input["permits"] = json!([]),
            _ => input["bearer"] = json!("untrusted"),
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .arg("plan-public")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&input).unwrap())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let err = String::from_utf8(result.stderr).unwrap();
        assert!(matches!(
            err.trim(),
            "renovo: invalid public plan"
                | "renovo: public lookup not approved"
                | "renovo: public plan requires empty releases"
        ));
    }
}

#[test]
fn streamed_requests_keep_the_original_size_limit_before_any_lookup() {
    let mut request =
        serde_json::from_str::<Value>(include_str!("../fixtures/public-plan.json")).unwrap();
    request["snapshot"]["releases"] = json!({"npm:picocolors":["1.1.1"]});
    let mut bytes = serde_json::to_vec(&request).unwrap();
    for (length, expected) in [
        (1 << 20, "public plan requires empty releases"),
        (16 << 20, "public plan requires empty releases"),
        ((16 << 20) + 1, "snapshot exceeds 16 MiB"),
    ] {
        bytes.resize(length, b' ');
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .arg("plan-public")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert_eq!(
            String::from_utf8(result.stderr).unwrap().trim(),
            format!("renovo: {expected}")
        );
    }
}

#[test]
fn public_preflight_agrees_with_the_offline_planner_before_release_selection() -> Result<(), String>
{
    use renovo::{planner, providers};
    use std::collections::BTreeMap;

    let files = BTreeMap::from([
        (
            "ui/package.json".to_owned(),
            r#"{"dependencies":{"paint":"npm:picocolors@1.0.0"}}"#.to_owned(),
        ),
        (
            "web/package.json".to_owned(),
            r#"{"dependencies":{"picocolors":"1.0.0"}}"#.to_owned(),
        ),
    ]);
    let mut deps = Vec::new();
    for path in files.keys() {
        deps.extend(providers::extract_in_snapshot(path, &files)?);
    }
    assert_eq!(deps.len(), 2);
    let both = &["ui/package.json", "web/package.json"][..];
    let ui = &both[..1];
    let web = &both[1..];
    let none = &both[..0];
    let releases = BTreeMap::from([("npm:picocolors".into(), vec!["1.1.0".into()])]);
    let clock = planner::TimeContext {
        now: 0,
        published: BTreeMap::new(),
    };
    for (config, expected) in [
        ("{}", both),
        ("{enabled:false}", none),
        ("{enabledManagers:['cargo']}", none),
        ("{includePaths:['web/**']}", web),
        ("{ignorePaths:['web/**']}", ui),
        ("{npm:{ignorePaths:['ui/**']}}", web),
        ("{ignoreDeps:['paint']}", web),
        ("{npm:{ignoreDeps:['picocolors']}}", ui),
        (
            "{packageRules:[{matchManagers:['npm'],enabled:false},{matchDepNames:['paint'],matchUpdateTypes:['minor'],enabled:true}]}",
            ui,
        ),
        (
            "{packageRules:[{matchManagers:['npm'],ignoreDeps:['paint']},{matchDepNames:['paint'],enabled:true}]}",
            web,
        ),
        (
            "{packageRules:[{matchPackageNames:['picocolors'],enabled:false}]}",
            none,
        ),
        (
            "{packageRules:[{matchDepNames:['paint'],schedule:'* 1 * * *'}]}",
            web,
        ),
        (
            "{schedule:'* 1 * * *',packageRules:[{matchDepNames:['paint'],schedule:'* 0 * * *'}]}",
            ui,
        ),
        ("{minimumGroupSize:3}", both),
        ("{allowedVersions:'<1.1.0'}", both),
        (
            "{packageRules:[{matchCurrentVersion:'1.0.0',matchDepNames:['paint'],enabled:false}]}",
            web,
        ),
    ] {
        let prepare = || {
            let (policy, _) =
                planner::prepare(&["{groupName:'weekly'}", config], &BTreeMap::new())?;
            policy.workspace(deps.clone(), &files)
        };
        let scoped = prepare()?.public_scope(Some(&clock), None)?;
        let paths = scoped
            .dependencies()
            .iter()
            .map(|d| d.file.as_str())
            .collect::<Vec<_>>();
        assert_eq!(paths, expected, "{config}");
        let catalog = if expected.is_empty() {
            BTreeMap::new()
        } else {
            releases.clone()
        };
        let (public, graph) = scoped.plan(&catalog, Some(&clock), None)?;
        let (offline, original) = prepare()?.plan(&releases, Some(&clock), None)?;
        assert_eq!(graph, original, "{config}");
        assert_eq!(public.groups, offline.groups, "{config}");
        assert_eq!(public.display_names, offline.display_names);
        assert_eq!(public.warnings, offline.warnings, "{config}");
        assert!(public.warnings.is_empty(), "{config}");
    }
    Ok(())
}

#[test]
fn missing_context_is_an_error_before_public_collection() -> Result<(), String> {
    use renovo::{planner, providers};
    use std::collections::BTreeMap;

    let files = BTreeMap::from([(
        "web/package.json".into(),
        r#"{"dependencies":{"picocolors":"1.0.0"}}"#.into(),
    )]);
    for config in [
        "{schedule:'* 1 * * *'}",
        "{minimumReleaseAge:'1 day'}",
        "{packageRules:[{matchSourceUrls:['https://example.invalid/**'],enabled:false}]}",
    ] {
        let (policy, _) = planner::prepare(&[config], &BTreeMap::new())?;
        let deps = providers::extract_in_snapshot("web/package.json", &files)?;
        let scoped = policy.workspace(deps, &files)?;
        assert!(scoped.public_scope(None, None).is_err(), "{config}");
    }
    Ok(())
}
