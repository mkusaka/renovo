use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn source(manager: &str, current: &str) -> String {
    if manager == "mix" {
        format!(
            "defmodule Fixture do\n  defp deps do\n    [\n      {{:widget, \"{current}\"}}\n    ]\n  end\nend\n"
        )
    } else {
        format!("{{deps, [\n  {{widget, \"{current}\"}}\n]}}.\n")
    }
}
fn cli(args: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}
fn hold(output: Output) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}

#[test]
fn explicit_and_projected_hex_requirements_emit_observed_equality() {
    for (manager, file) in [("mix", "mix.exs"), ("rebar", "rebar.config")] {
        for current in ["1.2.3", "== 1.2.3"] {
            let body = source(manager, current);
            let mut input = json!({"files":{(file):body},"config":"{versioning:'hex'}",
                "releases":{"hex:widget":["1.2.3","1.2.4","1.3.0","2.0.0"]}});
            let report = ok(cli(&["plan-evidence"], &input));
            let mut values = Vec::new();
            for group in report["groups"].as_array().unwrap() {
                let update = &group["jobs"][0]["updates"][0];
                values.push(update["next"].as_str().unwrap());
                assert_eq!(update["dep"]["current"], current);
                assert_eq!(update["dep"]["name"], "widget");
                assert_eq!(update["dep"]["manager"], manager);
                assert_eq!(update["dep"]["datasource"], "hex");
                let changed = ok(cli(&["patch", group["name"].as_str().unwrap()], &input));
                assert_eq!(
                    changed[file],
                    body.replace(current, update["next"].as_str().unwrap())
                );
            }
            values.sort_unstable();
            assert_eq!(values, ["== 1.3.0", "== 2.0.0"]);
            input["config"] = json!("{}");
            let projected = ok(cli(&["plan-renovate-defaults"], &input));
            assert_eq!(report["groups"], projected["groups"]);
        }
    }
}

#[test]
fn explicit_hex_range_alias_and_existing_lock_inputs_are_held() {
    for (manager, file, lock) in [
        ("mix", "mix.exs", "mix.lock"),
        ("rebar", "rebar.config", "rebar.lock"),
    ] {
        let mut input = json!({"files":{(file):source(manager,"~> 1.2")},"config":"{versioning:'hex'}",
            "releases":{"hex:widget":["1.2.3","1.3.0","2.0.0"]}});
        hold(cli(&["plan-evidence"], &input));
        input["files"][file] = json!(source(manager, "1.2.3"));
        input["files"][lock] = json!("{}");
        hold(cli(&["plan-evidence"], &input));
        input["files"].as_object_mut().unwrap().remove(lock);
        let alias = if manager == "mix" {
            ", hex: :other"
        } else {
            ", {pkg, other}"
        };
        input["files"][file] =
            json!(source(manager, "1.2.3").replace("\"1.2.3\"}", &format!("\"1.2.3\"{alias}}}")));
        hold(cli(&["extract"], &input));
    }
    let input = json!({"files":{"mix.exs":"defmodule Fixture do\n  defp other do\n    [\n      {:widget, \"1.2.3\"}\n    ]\n  end\nend\n"},
        "config":"{}","releases":{}});
    assert_eq!(ok(cli(&["extract"], &input)), json!([]));
}
