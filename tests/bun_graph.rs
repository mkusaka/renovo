use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::lockfile::bun::{read_report, verify};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn sample() -> (Value, Value) {
    let deps = json!({"tool":"1.0.0","@org/a":"2.0.0"});
    let sri = format!("sha512-{}", STANDARD.encode([7_u8; 64]));
    let root = json!({"name":"demo","devDependencies":deps,"peerDependencies":{"tool":"*"}});
    let mut manifest = root.clone();
    manifest["peerDependenciesMeta"] = json!({"tool":{"optional":true}});
    manifest["packageManager"] = json!("bun@1.4.0");
    let mut workspace = root;
    workspace["optionalPeers"] = json!(["tool"]);
    let lock = json!({"lockfileVersion":2,"configVersion":1,"workspaces":{"":workspace},"packages":{
        "tool":["tool@1.0.0","",{"dependencies":{"@org/a":"^1.0.0"},"optionalDependencies":{"bin-linux":"1.0.0"}},sri],
        "@org/a":["@org/a@2.0.0","",{},sri],
        "tool/@org/a":["@org/a@1.5.0","",{"dependencies":{"dep":"2"},"peerDependencies":{"extra":"^2.1 || ^3.2","tool":">=1 <2"},"optionalPeers":["extra"]},sri],
        "dep":["dep@2.0.1","",{"dependencies":{"tool":"~1.0.0"}},sri],
        "bin-linux":["bin-linux@1.0.0","",{"hasInstallScript":true,"os":"linux","cpu":"x64","bin":{"test":"./test,}"}},sri]
    }});
    (manifest, lock)
}

#[test]
fn scoped_shadow_cycle_optional_peers_and_trailing_commas() {
    let (manifest, lock) = sample();
    let text = lock.to_string().replacen("]", " , ]", 1);
    let report = verify(&manifest.to_string(), &text).unwrap();
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        json!({
            "schema":1,"direct":2,"root_peers":1,"records":5,"nested":1,"edges":3,
            "optional_edges":1,"peer_edges":2,"absent_optional_peers":1,"install_script_flags":1,"sha512_fields":5
        })
    );
}

#[test]
fn missing_wrong_or_unreachable_dependencies_fail_closed() {
    let (manifest, lock) = sample();
    let raw = manifest.to_string();
    for (path, value) in [
        ("/lockfileVersion", json!(1)),
        ("/configVersion", json!(2)),
        ("/workspaces//name", json!("unrelated")),
        ("/workspaces//devDependencies/tool", json!("1.0.1")),
        ("/workspaces//optionalPeers", json!([])),
        ("/packages/tool/0", json!("other@1.0.0")),
        ("/packages/tool/1", json!("https://example.invalid")),
        ("/packages/tool/2/dependencies/@org~1a", json!("^2.0.0")),
        (
            "/packages/tool/2/optionalDependencies/bin-linux",
            json!("2.0.0"),
        ),
        ("/packages/tool/3", json!("sha512-AA==")),
        ("/packages/tool~1@org~1a/2/optionalPeers", json!([])),
        (
            "/packages/tool~1@org~1a/2/peerDependencies/tool",
            json!(">=1 <1"),
        ),
        (
            "/packages/tool~1@org~1a/2/peerDependencies/extra",
            json!("^1.0.0 || not-a-range"),
        ),
        ("/packages/bin-linux/2/hasInstallScript", json!("false")),
    ] {
        let mut altered = lock.clone();
        *altered.pointer_mut(path).unwrap() = value;
        assert!(verify(&raw, &altered.to_string()).is_err(), "{path}");
    }
    for name in ["tool/@org/a", "dep", "bin-linux"] {
        let mut altered = lock.clone();
        altered["packages"].as_object_mut().unwrap().remove(name);
        assert!(verify(&raw, &altered.to_string()).is_err());
    }
    let mut extra = lock.clone();
    extra["packages"]["stale"] = json!(["stale@1.0.0", "", {}, lock["packages"]["tool"][3]]);
    assert!(verify(&raw, &extra.to_string()).is_err());
}

#[test]
fn duplicates_binary_and_unrecognized_syntax_never_produce_counts() {
    let (manifest, lock) = sample();
    let text = lock.to_string();
    for bad in [
        text.replacen("{}", "{,}", 1),
        text.replacen("{}", r#"{"dependencies":{},"dependencies":{}}"#, 1),
        text.replacen("{}", r#"{"patch":1}"#, 1),
        text.replacen("{}", r#"{"optionalPeers":[,]}"#, 1),
        text.replacen("{}", r#"{"bin":{"tool":"./tool",,}}"#, 1),
        "bun.lockb".into(),
    ] {
        assert!(verify(&manifest.to_string(), &bad).is_err());
    }
    for field in [
        "workspaces",
        "overrides",
        "trustedDependencies",
        "optionalDependencies",
    ] {
        let mut extra = manifest.clone();
        extra[field] = json!({});
        assert!(verify(&extra.to_string(), &text).is_err());
    }
    assert!(
        read_report(br#"{"schema":1,"manifest":"{}","lock":"{}","extra":1}"#.as_slice()).is_err()
    );
}

#[test]
fn cli_reports_only_counts() {
    let (manifest, lock) = sample();
    for ok in [true, false] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("verify-bun-graph")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let body = json!({"schema":1,"manifest":manifest.to_string(),"lock":if ok{lock.to_string()}else{"private-marker".to_owned()}});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.to_string().as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.success(), ok);
        if ok {
            assert_eq!(
                serde_json::from_slice::<Value>(&result.stdout).unwrap(),
                serde_json::to_value(verify(&manifest.to_string(), &lock.to_string()).unwrap())
                    .unwrap()
            );
            assert!(result.stderr.is_empty());
        } else {
            assert!(result.stdout.is_empty());
            assert_eq!(result.stderr, b"renovo: invalid or unsupported Bun graph\n");
        }
    }
}
