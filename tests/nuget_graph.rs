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
        .env("PATH", std::env::var_os("PATH").unwrap())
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

const BRANCH_HOLD: &[u8] = b"renovo: NuGet graph branch publication failed\n";
const GRAPH_HOLD: &[u8] = b"renovo: invalid NuGet graph transaction\n";
const LEAF_HOLD: &[u8] = b"renovo: invalid NuGet leaf transaction\n";
const STAGE_HOLD: &[u8] = b"renovo: NuGet graph reviewed local stage check failed\n";
const RESTORE_HOLD: &[u8] = b"renovo: NuGet graph restoration failed\n";
const NESTED: &str = "src/app/App.csproj";
const INHERITED: &str = "locks/App.packages.lock.json";
const CENTRAL: &str = "<Project><PropertyGroup><RestorePackagesWithLockFile>true</RestorePackagesWithLockFile><NuGetLockFilePath>$(MSBuildThisFileDirectory)locks/$(MSBuildProjectName).packages.lock.json</NuGetLockFilePath></PropertyGroup></Project>";

fn git_bytes(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}");
    output.stdout
}

fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_bytes(root, args))
        .unwrap()
        .trim()
        .to_owned()
}

fn write(root: &Path, path: &str, source: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, source).unwrap();
}

fn no_input(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn init(root: &Path, data: &mut Value, object: &str) -> String {
    git(
        root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={object}"),
        ],
    );
    for (path, source) in data["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    write(root, "README.md", "fixture\n");
    write(root, "notes.txt", "fixture\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    data["revision"] = base.clone().into();
    base
}

fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn branch(root: &Path, data: &Value, base: &str) -> Output {
    invoke(root, &["branch-nuget-graph", "graph", base], data)
}

fn branch_held(root: &Path, data: &Value, base: &str, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = branch(root, data, base);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

fn typed_held(root: &Path, data: &Value, args: &[&str], diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = invoke(root, args, data);
    assert_eq!(out.status.code(), Some(1), "{args:?}");
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

fn custom_request() -> Value {
    let mut data = request(false);
    let source = data["files"][FILE].as_str().unwrap().replace(
        "</PropertyGroup>",
        "<NuGetLockFilePath>locks/App.lock.json</NuGetLockFilePath></PropertyGroup>",
    );
    let lock = data["files"][LOCK].clone();
    data["files"] = json!({(FILE):source,"locks/App.lock.json":lock});
    data
}

fn inherited_request() -> Value {
    let mut data = request(true);
    let source = data["files"][FILE].as_str().unwrap().replace(
        "<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>",
        "",
    );
    let lock = data["files"][LOCK].clone();
    data["files"] = json!({(NESTED):source,"Directory.Build.props":CENTRAL,(INHERITED):lock});
    data["group"]["updates"][0]["dep"]["file"] = NESTED.into();
    data["trusted"][0]["file"] = NESTED.into();
    data
}

#[test]
fn graph_local_branches_preserve_exact_graph_and_closed_props_and_dirty_state() {
    for (object, mut data, manifest, lock_path) in [
        ("sha1", request(false), FILE, LOCK),
        ("sha256", request(true), FILE, LOCK),
        ("sha1", custom_request(), FILE, "locks/App.lock.json"),
        ("sha256", inherited_request(), NESTED, INHERITED),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = init(root, &mut data, object);
        let expected = ok(invoke(root, &["verify-nuget-graph", "graph", &base], &data));
        let old_rows: Value =
            serde_json::from_str(data["files"][lock_path].as_str().unwrap()).unwrap();
        let new_rows: Value = serde_json::from_str(expected[lock_path].as_str().unwrap()).unwrap();
        for transitive_or_untouched in [MIDDLE, DEEP] {
            assert_eq!(
                old_rows["dependencies"]["net10.0"][transitive_or_untouched],
                new_rows["dependencies"]["net10.0"][transitive_or_untouched]
            );
        }
        write(root, manifest, "dirty manifest\n");
        write(root, lock_path, "dirty lock\n");
        if data["files"].get("Directory.Build.props").is_some() {
            write(
                root,
                "Directory.Build.props",
                "<Project><Import Project=\"dirty.props\"/></Project>",
            );
        }
        write(root, "README.md", "dirty readme\n");
        write(root, "notes.txt", "staged note\n");
        git(root, &["add", "notes.txt"]);
        let status = git(root, &["status", "--porcelain"]);
        let index = git(root, &["write-tree"]);
        let result = ok(branch(root, &data, &base));
        assert_eq!(result["created"], true);
        let commit = result["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert_eq!(git(root, &["show", "-s", "--format=%P", commit]), base);
        assert_eq!(result["branch"], format!("renovo/{base}/{tree}"));
        for (path, original) in data["files"].as_object().unwrap() {
            let actual = git_bytes(root, &["show", &format!("{commit}:{path}")]);
            assert_eq!(
                actual,
                expected
                    .get(path)
                    .unwrap_or(original)
                    .as_str()
                    .unwrap()
                    .as_bytes()
            );
        }
        let actual = git(root, &["diff", "--name-only", &base, commit]);
        let mut changed = vec![manifest, lock_path];
        changed.sort_unstable();
        assert_eq!(actual.lines().collect::<Vec<_>>(), changed);
        let again = ok(branch(root, &data, &base));
        assert_eq!(again["created"], false);
        assert_eq!(again["commit"], commit);
        // Even an explicit leaf assertion is not a way around the graph
        // receipt. It cannot publish this graph through the legacy mode.
        for leaf_assertion in [true, false] {
            let mut fake = data.clone();
            fake["trusted"] = json!([{"file":manifest,"package":TOP,"version":"1.1.0","content_hash":NEW_HASH,"leaf":leaf_assertion}]);
            let out = invoke(root, &["branch-nuget-lock", "graph", &base], &fake);
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(out.stderr, LEAF_HOLD);
            assert!(out.stdout.is_empty());
        }
        let reviewed = ["stage-check-nuget-graph", "graph", &base, &tree, commit];
        let recovery = ["restore-nuget-graph", "graph", &base, &tree, commit];
        let stage_value = json!({"files":2,"tree":tree,"commit":commit,"revision":base,
                                "reviewed_only":true,"remote_stage":false});
        let refs = git(root, &["show-ref"]);
        assert_eq!(ok(invoke(root, &reviewed, &data)), stage_value);
        assert_eq!(git(root, &["show-ref"]), refs);
        typed_held(root, &data, &recovery, RESTORE_HOLD);
        let stage = no_input(root, &["stage-check", &base, &tree, commit]);
        assert_eq!(stage.status.code(), Some(1));
        assert_eq!(
            stage.stderr,
            b"renovo: remote state differs from approval\n"
        );
        assert!(stage.stdout.is_empty());
        let withdrawn = ok(no_input(root, &["withdraw-local", &base, &tree, commit]));
        assert_eq!(withdrawn["restored"], false);
        typed_held(root, &data, &reviewed, STAGE_HOLD);
        let restored = no_input(root, &["restore-local", &base, &tree, commit]);
        assert_eq!(restored.status.code(), Some(1));
        assert_eq!(
            restored.stderr,
            b"renovo: NuGet lock verification required\n"
        );
        assert!(restored.stdout.is_empty());
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
            ),
            commit
        );
        branch_held(root, &data, &base, BRANCH_HOLD);
        assert_eq!(
            ok(invoke(root, &recovery, &data)),
            json!({"restored":true,"commit":commit})
        );
        assert_eq!(ok(invoke(root, &reviewed, &data)), stage_value);
        typed_held(root, &data, &recovery, RESTORE_HOLD);
        let again = ok(branch(root, &data, &base));
        assert_eq!(again["created"], false);
        assert_eq!(again["commit"], commit);
        let stage = no_input(root, &["stage-check", &base, &tree, commit]);
        assert_eq!(stage.status.code(), Some(1));
        assert_eq!(
            stage.stderr,
            b"renovo: remote state differs from approval\n"
        );
        assert!(stage.stdout.is_empty());
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
    }
}

#[test]
fn graph_branch_rejects_unreported_committed_controls_and_mismatched_graph_receipts() {
    for extra in [
        "Other.csproj",
        "sub/Other.fsproj",
        "Directory.Build.props",
        "sub/Directory.Build.targets",
        "NuGet.Config",
        "global.json",
        "other.packages.lock.json",
        "packages.config",
        "obj/project.assets.json",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut data = request(false);
        init(root, &mut data, "sha1");
        write(root, extra, "unreviewed tracked fixture\n");
        git(root, &["add", "--", extra]);
        git(root, &["commit", "-qm", "hidden"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        data["revision"] = base.clone().into();
        fs::remove_file(root.join(extra)).unwrap();
        ok(invoke(root, &["verify-nuget-graph", "graph", &base], &data));
        branch_held(root, &data, &base, BRANCH_HOLD);
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = request(true);
    let base = init(root, &mut data, "sha256");
    let mut independently_other = request(false);
    independently_other["revision"] = base.clone().into();
    ok(invoke(
        root,
        &["verify-nuget-graph", "graph", &base],
        &independently_other,
    ));
    branch_held(root, &independently_other, &base, BRANCH_HOLD);
    let mut bad = data.clone();
    bad["trusted"][0]["dependencies"][MIDDLE] = "[2.1.0]".into();
    branch_held(root, &bad, &base, GRAPH_HOLD);
    let mut incoming = data.clone();
    incoming["group"]["updates"] = json!([{"dep":{"file":FILE,"manager":"nuget","datasource":"nuget","name":MIDDLE,"current":"2.0.0"},"next":"2.1.0"}]);
    incoming["trusted"] = json!([{"file":FILE,"package":MIDDLE,"version":"2.1.0","content_hash":MID_NEW_HASH,"framework":"net10.0","dependencies":{(DEEP):"[3.0.0]"}}]);
    incoming["archives"] = json!([{"package":MIDDLE,"version":"2.1.0","nupkg_base64":MID_ARCHIVE}]);
    branch_held(root, &incoming, &base, GRAPH_HOLD);
    write(root, "README.md", "new HEAD\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "moved"]);
    branch_held(root, &data, &base, BRANCH_HOLD);
}

#[test]
fn graph_typed_stage_and_restore_require_exact_candidate_tree_and_current_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = inherited_request();
    let base = init(root, &mut data, "sha256");
    let patch = ok(invoke(root, &["verify-nuget-graph", "graph", &base], &data));
    // Each alternate committed candidate is in this disposable repository.
    // The original independently reviewed graph remains unchanged.
    for kind in [
        "extra",
        "missing",
        "stale",
        "mode",
        "wrong-path",
        "wrong-parent",
    ] {
        git(root, &["reset", "--hard", &base]);
        write(root, NESTED, patch[NESTED].as_str().unwrap());
        if !matches!(kind, "missing" | "wrong-path") {
            let content = patch[INHERITED].as_str().unwrap();
            if kind == "stale" {
                write(root, INHERITED, &content.replace("1.1.0", "1.0.0"));
            } else {
                write(root, INHERITED, content);
            }
        }
        if kind == "extra" {
            write(root, "Directory.Build.props", &format!("{CENTRAL}\n"));
        }
        if kind == "wrong-path" {
            write(
                root,
                "locks/Other.lock.json",
                patch[INHERITED].as_str().unwrap(),
            );
        }
        git(root, &["add", "."]);
        if kind == "mode" {
            git(root, &["update-index", "--chmod=+x", NESTED]);
        }
        let tree = git(root, &["write-tree"]);
        let commit = if kind == "wrong-parent" {
            git(root, &["commit-tree", &tree, "-m", "other parent"])
        } else {
            git(
                root,
                &["commit-tree", &tree, "-p", &base, "-m", "other fixture"],
            )
        };
        let live = format!("refs/heads/renovo/{base}/{tree}");
        let recovery = format!("refs/renovo/recovery/{base}/{tree}");
        git(root, &["update-ref", &live, &commit]);
        typed_held(
            root,
            &data,
            &["stage-check-nuget-graph", "graph", &base, &tree, &commit],
            STAGE_HOLD,
        );
        git(root, &["update-ref", "-d", &live, &commit]);
        git(root, &["update-ref", &recovery, &commit]);
        typed_held(
            root,
            &data,
            &["restore-nuget-graph", "graph", &base, &tree, &commit],
            RESTORE_HOLD,
        );
        git(root, &["update-ref", "-d", &recovery, &commit]);
    }
    git(root, &["reset", "--hard", &base]);
    let result = ok(branch(root, &data, &base));
    let commit = result["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let live = format!("refs/heads/renovo/{base}/{tree}");
    let recovery_ref = format!("refs/renovo/recovery/{base}/{tree}");
    let review = ["stage-check-nuget-graph", "graph", &base, &tree, commit];
    let recovery = ["restore-nuget-graph", "graph", &base, &tree, commit];
    // A separately valid graph transaction that changes the inherited
    // props bytes cannot match the actual committed original project.
    let mut stale = data.clone();
    stale["files"]["Directory.Build.props"] = format!("{CENTRAL}\n").into();
    ok(invoke(
        root,
        &["verify-nuget-graph", "graph", &base],
        &stale,
    ));
    typed_held(root, &stale, &review, STAGE_HOLD);
    for (pointer, value) in [
        ("/trusted/0/content_hash", json!("invalid")),
        ("/trusted/0/dependencies/Demo.Middle", json!("[2.1.0]")),
        ("/archives/0/nupkg_base64", json!("UEsDBA==")),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut invalid = data.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        typed_held(root, &invalid, &review, GRAPH_HOLD);
        typed_held(root, &invalid, &recovery, GRAPH_HOLD);
    }
    let mut leaf = data.clone();
    leaf["trusted"] = json!([{"file":NESTED,"package":TOP,"version":"1.1.0","content_hash":NEW_HASH,"leaf":true}]);
    typed_held(
        root,
        &leaf,
        &["stage-check-nuget-lock", "graph", &base, &tree, commit],
        LEAF_HOLD,
    );
    typed_held(
        root,
        &leaf,
        &["restore-nuget-lock", "graph", &base, &tree, commit],
        LEAF_HOLD,
    );
    for (bad_tree, bad_commit) in [
        ("HEAD", commit),
        (tree.as_str(), base.as_str()),
        (&base, commit),
    ] {
        typed_held(
            root,
            &data,
            &[
                "stage-check-nuget-graph",
                "graph",
                &base,
                bad_tree,
                bad_commit,
            ],
            STAGE_HOLD,
        );
    }
    // Resolving aliases and even dangling recovery aliases do not count
    // as a direct live candidate with no recovery.
    let alias = "refs/heads/fixture-graph-alias";
    git(root, &["update-ref", alias, commit]);
    git(root, &["update-ref", "-d", &live, commit]);
    git(root, &["symbolic-ref", &live, alias]);
    typed_held(root, &data, &review, STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &live]);
    git(root, &["update-ref", &live, commit]);
    git(
        root,
        &["symbolic-ref", &recovery_ref, "refs/heads/absent-graph"],
    );
    typed_held(root, &data, &review, STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &recovery_ref]);
    ok(invoke(root, &review, &data));
    ok(no_input(root, &["withdraw-local", &base, &tree, commit]));
    typed_held(root, &stale, &recovery, RESTORE_HOLD);
    // A different HEAD with unchanged proposal files makes the old
    // receipts insufficient for either local check or exact recovery.
    write(root, "README.md", "next base\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "next base"]);
    typed_held(root, &data, &review, STAGE_HOLD);
    typed_held(root, &data, &recovery, RESTORE_HOLD);
    assert_eq!(git(root, &["rev-parse", &recovery_ref]), commit);
}

#[cfg(unix)]
#[test]
fn graph_branch_rejects_nonregular_committed_tree_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = request(false);
    init(root, &mut data, "sha1");
    std::os::unix::fs::symlink("README.md", root.join("link")).unwrap();
    git(root, &["add", "link"]);
    git(root, &["commit", "-qm", "hidden link"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    data["revision"] = base.clone().into();
    fs::remove_file(root.join("link")).unwrap();
    branch_held(root, &data, &base, BRANCH_HOLD);
}
