//! Cross-check a single manifest against three *independent* synthetic projects.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{Seek, Write},
    process::Command,
};

const MANIFEST: &str =
    r#"{"name":"demo","version":"1.0.0","devDependencies":{"alpha":"^1.0.0","extra":"~1.2.0"}}"#;

fn locks() -> [(&'static str, String); 3] {
    let integrity = format!("sha512-{}", STANDARD.encode([1; 64]));
    let registry = "https://registry.npmjs.org";
    let mut packages = json!({"":serde_json::from_str::<Value>(MANIFEST).unwrap()});
    for name in ["alpha", "extra"] {
        packages[format!("node_modules/{name}")] = json!({"version":"1.2.3","resolved":format!("{registry}/{name}/-/{name}-1.2.3.tgz"),"integrity":integrity,"dev":true});
    }
    let npm=json!({"name":"demo","version":"1.0.0","packages":packages,"lockfileVersion":3,"requires":true}).to_string();
    let pnpm = format!(
        "lockfileVersion: '9.0'

settings:
  autoInstallPeers: true
  excludeLinksFromLockfile: false

importers:

  .:
    devDependencies:
      alpha:
        specifier: ^1.0.0
        version: 1.2.3
      extra:
        specifier: ~1.2.0
        version: 1.2.3

packages:

  alpha@1.2.3:
    resolution: {{integrity: {integrity}}}

  extra@1.2.3:
    resolution: {{integrity: {integrity}}}

snapshots:

  alpha@1.2.3: {{}}

  extra@1.2.3: {{}}
"
    );
    let digest = "aa".repeat(20);
    let yarn = format!(
        r#"# Example lockfile
# yarn lockfile v1

alpha@^1.0.0:
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/alpha/-/alpha-1.2.3.tgz#{digest}"
  integrity {integrity}

extra@~1.2.0:
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/extra/-/extra-1.2.3.tgz#{digest}"
  integrity {integrity}
"#
    );
    [("npm", npm), ("pnpm", pnpm), ("yarn", yarn)]
}

fn run(command: &str, mode: &str, input: &Value) -> Option<Value> {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(input.to_string().as_bytes()).unwrap();
    file.rewind().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args([command, mode])
        .stdin(file)
        .output()
        .unwrap();
    if out.status.success() {
        assert!(out.stderr.is_empty());
        Some(serde_json::from_slice(&out.stdout).unwrap())
    } else {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        None
    }
}

#[test]
fn manager_boundaries_preserve_the_same_selected_manifest() {
    let graphs = locks();
    let config = r#"{extends:['config:best-practices'],npm:{rangeStrategy:'replace'},packageRules:[{matchDepTypes:['devDependencies'],matchDepNames:['extra'],rangeStrategy:'bump'}]}"#;
    for (manager, lock) in &graphs {
        let mut req = json!({"schema":1,"manifest":MANIFEST,"lock":lock,"config":config});
        let preview = format!("preview-{manager}-dev-pins");
        assert!(run(&preview, "--policy", &req).is_none());
        let selected = run(&preview, "--selected", &req).unwrap();
        assert_eq!(selected["manifest"], MANIFEST.replace("^1.0.0", "1.2.3"));
        assert_eq!(selected["excluded_declarations"], 1);
        req["candidate_manifest"] = selected["manifest"].clone();
        req["candidate_lock"] = selected["lock"].clone();
        for (target, _) in &graphs {
            let result = run(&format!("verify-{target}-dev-pins"), "--selected", &req);
            if manager == target {
                assert_eq!(
                    result.unwrap(),
                    json!({"schema":1,"pins":1,"repeat_pins":0,"full_config_supported":false,"excluded_declarations":1})
                );
            } else {
                assert!(result.is_none());
            }
        }
    }
}
