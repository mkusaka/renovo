//! Reviewed graph-preserving NuGet updates use synthetic NUPKG bytes.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const FILE: &str = "App.csproj";
const LOCK: &str = "packages.lock.json";
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TOP: &str = "Demo.Top";
const MIDDLE: &str = "Demo.Middle";
const DEEP: &str = "Demo.Deep";
const TOP_ARCHIVE: &str = "UEsDBBQAAAAIAAAAIVBpWgiXqwAAABABAAAPAAAARGVtby5Ub3AubnVzcGVjTZC9DoMwDIRfJcoDJNDZZKqQOnTrVnWwiAsRJYmM6c/bF1BRGc/67LszZGx6bMnBQIIeBR0E7440JHNJGews4Ek8hhRdaUpTgN0k4CRd4tHV4S0TE9htAJ7GhkOWBTtFYlEtY+7UfSP3wExnip5iE2jebTlNWQlyS1IzDvRK3Fc6kpSFKfQO/6jgK71mPQfvH6TVL1ulrwcz0zetrAO7nnSL697I/ivb7Q1fUEsDBBQAAAAIAAAAIVAAAAAAAgAAAAAAAAAPAAAAbGliL25ldDEwLjAvXy5fAwBQSwECFAMUAAAACAAAACFQaVoIl6sAAAAQAQAADwAAAAAAAAAAAAAAgAEAAAAARGVtby5Ub3AubnVzcGVjUEsBAhQDFAAAAAgAAAAhUAAAAAACAAAAAAAAAA8AAAAAAAAAAAAAAIAB2AAAAGxpYi9uZXQxMC4wL18uX1BLBQYAAAAAAgACAHoAAAAHAQAAAAA=";
const OLD_HASH: &str =
    "pyJhnkeJZfLahrUfyeUDC5BWUbFKoIFxDlLdCxneOM+fKDC/LMjvjKBKV1HQTV9nnhPuE3AlZDU/A3dWi0zv2A==";
const NEW_HASH: &str =
    "kOvVxY8zgGbMZZ5Ot9oywyYbyR0I1zKYx+4fnDF665Qwdikj2UqDMBrTDR++ETeYVAKWvSZRpOHkxVxStj0bkg==";
const MID_HASH: &str =
    "gNI1HPka/W6bPKrgk9n2yxGtFmvh3q3Oo6Zq7yQG3EC9FpXJnIDN42dO0c0HpVQ4RzYaU074Dr6x4nsm8/v9nA==";
const MID_ARCHIVE: &str = "UEsDBBQAAAAIAAAAIVBFTc4vrAAAABEBAAASAAAARGVtby5NaWRkbGUubnVzcGVjTZBLDsIwDESvEuUASYGtm1VViQUnQCysxrRRaRK5Lp/bExAVXY717JkxZOxG7MnBRIIeBR0E7xqakjkF728Etmi4E88hRbc3O1OBXSXgIkPi2bXhKQsXeB2Ap7njkOWDHSOxqJ4xD+q6klug0Jmip9gFKrs9pyUrQe5JWsaJHonHWkeSXWUqvcFfKvhaf+M2RFmrX7Janw+msBetrAP7Peg+nlsb++9s1z+8AVBLAwQUAAAACAAAACFQAAAAAAIAAAAAAAAADwAAAGxpYi9uZXQxMC4wL18uXwMAUEsBAhQDFAAAAAgAAAAhUEVNzi+sAAAAEQEAABIAAAAAAAAAAAAAAIABAAAAAERlbW8uTWlkZGxlLm51c3BlY1BLAQIUAxQAAAAIAAAAIVAAAAAAAgAAAAAAAAAPAAAAAAAAAAAAAACAAdwAAABsaWIvbmV0MTAuMC9fLl9QSwUGAAAAAAIAAgB9AAAACwEAAAAA";
const MID_NEW_HASH: &str =
    "ycMjdMCBRHqAU19QR3CcB+1CyrW2E7s1Pve/FBCvLh7ZBWrT/i1LIsRDMOABfbv73ibOLTuaUjZbtPTmPGbuAg==";
const DEEP_HASH: &str =
    "SEplsEbzR+IFMtwLfNNJrUhkPcUGyY5P+OfCrV61wgT24csSdz0JFfCjh1llMZTFjao2BKBOkv/9xHAGa/n3RQ==";

fn project(version: &str, middle: bool) -> String {
    let direct = if middle {
        r#"<PackageReference Include="Demo.Middle" Version="2.0.0" />"#
    } else {
        ""
    };
    format!(
        r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net10.0</TargetFramework><RestorePackagesWithLockFile>true</RestorePackagesWithLockFile></PropertyGroup>
  <ItemGroup>{direct}<PackageReference Include="Demo.Top" Version="{version}" /></ItemGroup>
</Project>
"#
    )
}

fn lock(version: &str, digest: &str, middle_direct: bool) -> String {
    let top = format!(
        r#"      "Demo.Top": {{
        "type": "Direct",
        "requested": "[{version}, )",
        "resolved": "{version}",
        "contentHash": "{digest}",
        "dependencies": {{
          "Demo.Middle": "[2.0.0]"
        }}
      }}"#
    );
    let deep = format!(
        r#"      "Demo.Deep": {{
        "type": "Transitive",
        "resolved": "3.0.0",
        "contentHash": "{DEEP_HASH}"
      }}"#
    );
    let kind = if middle_direct {
        "Direct"
    } else {
        "Transitive"
    };
    let requested = if middle_direct {
        concat!(r#"        "requested": "[2.0.0, )","#, "\n")
    } else {
        ""
    };
    let middle = format!(
        r#"      "Demo.Middle": {{
        "type": "{kind}",
{requested}        "resolved": "2.0.0",
        "contentHash": "{MID_HASH}",
        "dependencies": {{
          "Demo.Deep": "[3.0.0]"
        }}
      }}"#
    );
    let rows = if middle_direct {
        format!("{middle},\n{top},\n{deep}")
    } else {
        format!("{top},\n{deep},\n{middle}")
    };
    format!(
        r#"{{
  "version": 1,
  "dependencies": {{
    "net10.0": {{
{rows}
    }}
  }}
}}"#
    )
}

fn request(middle_direct: bool) -> Value {
    json!({
        "revision":BASE,
        "files":{(FILE):project("1.0.0",middle_direct),(LOCK):lock("1.0.0",OLD_HASH,middle_direct)},
        "group":{"name":"graph","updates":[{"dep":{"file":FILE,"manager":"nuget","datasource":"nuget","name":TOP,"current":"1.0.0"},"next":"1.1.0"}]},
        "trusted":[{"file":FILE,"package":TOP,"version":"1.1.0","content_hash":NEW_HASH,"framework":"net10.0","dependencies":{(MIDDLE):"[2.0.0]"}}],
        "archives":[{"package":TOP,"version":"1.1.0","nupkg_base64":TOP_ARCHIVE}]
    })
}

fn invoke(root: &Path, args: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        // Keep profiling artifacts out of the disposable project.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn verify(root: &Path, data: &Value) -> Output {
    invoke(root, &["verify-nuget-graph", "graph", BASE], data)
}

fn held(root: &Path, data: &Value) {
    let out = verify(root, data);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, b"renovo: invalid NuGet graph transaction\n");
}

#[test]
fn approved_direct_update_keeps_all_transitive_rows_and_leaf_guard() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for middle_direct in [false, true] {
        let data = request(middle_direct);
        let result = verify(root, &data);
        assert!(result.status.success() && result.stderr.is_empty());
        let patch: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            patch,
            json!({(FILE):project("1.1.0",middle_direct),(LOCK):lock("1.1.0",NEW_HASH,middle_direct)})
        );
        let plan = json!({"files":patch,"config":"{}","releases":{"nuget:Demo.Top":["1.1.0"],"nuget:Demo.Middle":["2.0.0"]}});
        let replan = invoke(root, &["plan"], &plan);
        assert!(replan.status.success() && replan.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&replan.stdout).unwrap()["groups"],
            json!([])
        );
        for asserted_leaf in [false, true] {
            let mut leaf = data.clone();
            leaf["trusted"] = json!([{"file":FILE,"package":TOP,"version":"1.1.0","content_hash":NEW_HASH,"leaf":asserted_leaf}]);
            let out = invoke(root, &["verify-nuget-lock", "graph", BASE], &leaf);
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(out.stderr, b"renovo: invalid NuGet leaf transaction\n");
        }
        let mut stale = data.clone();
        stale["files"] = patch;
        held(root, &stale);
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }
}

#[test]
fn receipt_and_incoming_constraints_must_preserve_the_graph() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = request(false);
    for case in 0..10 {
        let mut data = original.clone();
        match case {
            0 => data["trusted"][0]["dependencies"][MIDDLE] = "[2.1.0]".into(),
            1 => data["trusted"][0]["dependencies"] = json!({}),
            2 => data["trusted"][0]["framework"] = "net8.0".into(),
            3 => data["trusted"][0]["content_hash"] = OLD_HASH.into(),
            4 => data["trusted"][0]["leaf"] = false.into(),
            5 => data["archives"][0]["version"] = "1.2.0".into(),
            6 => data["archives"][0]["nupkg_base64"] = "wrong".into(),
            7 => data["revision"] = "b".repeat(40).into(),
            8 => data["group"]["updates"][0]["dep"]["name"] = "demo.top".into(),
            _ => data["trusted"][0]["file"] = "Other.csproj".into(),
        }
        held(root, &data);
    }
    let mut incoming = request(true);
    // Middle is a Direct reference, but Top's exact incoming dependency
    // would no longer match if Middle advanced. This must remain held.
    incoming["group"]["updates"] = json!([{"dep":{"file":FILE,"manager":"nuget","datasource":"nuget","name":MIDDLE,"current":"2.0.0"},"next":"2.1.0"}]);
    incoming["trusted"] = json!([{"file":FILE,"package":MIDDLE,"version":"2.1.0","content_hash":MID_NEW_HASH,"framework":"net10.0","dependencies":{(DEEP):"[3.0.0]"}}]);
    incoming["archives"] = json!([{"package":MIDDLE,"version":"2.1.0","nupkg_base64":MID_ARCHIVE}]);
    held(root, &incoming);
}

#[test]
fn lock_graph_must_be_complete_reachable_acyclic_and_canonical() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let original = request(false);
    let source = original["files"][LOCK].as_str().unwrap();
    let deep_line = format!(r#""contentHash": "{DEEP_HASH}""#);
    let cycle = format!(
        r#"{deep_line},
        "dependencies": {{
          "Demo.Top": "[1.0.0]"
        }}"#
    );
    let orphan = format!(
        r#",
      "Orphan": {{
        "type": "Transitive",
        "resolved": "1.0.0",
        "contentHash": "{DEEP_HASH}"
      }}"#
    );
    let orphaned =
        source.strip_suffix("\n    }\n  }\n}").unwrap().to_owned() + &orphan + "\n    }\n  }\n}";
    for altered in [
        source.replace(r#""Demo.Middle": "[2.0.0]""#, r#""Missing": "[2.0.0]""#),
        source.replace("[2.0.0]", "[2.1.0]"),
        source.replace("[2.0.0]", "2.*"),
        source.replace(&deep_line, &cycle),
        orphaned,
        source.replace(
            r#""Demo.Middle": "[2.0.0]""#,
            r#""Demo.Middle": "[2.0.0]", "demo.middle": "[2.0.0]""#,
        ),
        source.replace(r#""type": "Transitive""#, r#""type": "CentralTransitive""#),
        source.replace(
            r#""type": "Transitive""#,
            r#""type": "Transitive", "requested": "1.0.0""#,
        ),
        source.replace(r#""requested": "[1.0.0, )""#, r#""requested": "[1.0.0]""#),
    ] {
        let mut data = original.clone();
        data["files"][LOCK] = altered.into();
        held(root, &data);
    }
}
