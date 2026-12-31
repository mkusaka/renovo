//! Offline, byte-backed mixed-manager branch transaction. Synthetic fixture
//! hashes were generated independently using Python's hashlib. npm and Cargo
//! use minimal gzip archives. The gem input is an opaque byte sample.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const NPM: &str = "H4sIAAAAAAACA+3NMQoCMRBG4dSeQqaWOAlhC28TNCwqmywbtRHvbtRiwVpE8H3NG/5mxrg9xj6tx1ftoZZsPkybLoRnm/eqBj/fj925znuzVPMF53qKU3tv/tNVchySbGSXhiIruaSp7ktug7POqtwWBgAAAAAAAAAAAAAAAADwg+6O1l+LACgAAA==";
const CRATE: &str = "H4sIAAAAAAACA+3TsQ6CMBSF4c48BWG3tATcnHwM41ChIUSgpkWf38JCwuJiGPT/lntzlrvc09jBHbTUUuVn41snJzf04rtUdCzLZUbbqVRVrPuca11UWqRK7OAZJuPjefGfLg9T301rr8loBpue0qyJH5ElL+tD58Y5WL4jSwR+ULP2P/g677ub9GHv/m/32H9d0X8AAAAAAAAAAAAAAADgkzcXSQfNACgAAA==";
const GEM: &str = "c3ludGhldGljIFJ1YnlHZW1zIHBheWxvYWQgZm9yIGRlbW8gMS4xLjAK";
const INTEGRITY: &str = "sha512-NXc0H8SWdpgwVJyacB/KpZEe2Ejxl296LOBrCK7z9uT6mgSip1nyNxU1g755n8h325//NVEUQcikT3xnZKiU7w==";
const CARGO_SHA: &str = "5d804d5fe4345280e26eae84f324ad481e229df5972fcd22823a6fd7bef4393b";
const GEM_SHA: &str = "9628589c5d9f541923600fd89b254405273855fd3f6570ad597c6133a7c30c38";

fn locks(version: &str, integrity: &str, checksum: &str, gem: &str) -> Value {
    let npm = json!({"lockfileVersion":3,"packages":{
        "":{"dependencies":{"demo":version}},
        "node_modules/demo":{"version":version,"resolved":format!("https://registry.npmjs.org/demo/-/demo-{version}.tgz"),"integrity":integrity}
    }});
    let cargo = format!(
        r#"version = 4
[[package]]
name = "app"
version = "0.1.0"
dependencies = ["demo"]
[[package]]
name = "demo"
version = "{version}"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "{checksum}"
"#
    );
    let bundler = format!(
        "GEM
  remote: https://rubygems.org/
  specs:
    demo ({version})

PLATFORMS
  ruby

DEPENDENCIES
  demo (= {version})

CHECKSUMS
  demo ({version}) sha256={gem}

BUNDLED WITH
   2.6.1
"
    );
    json!({"web/package-lock.json":npm.to_string(),"cli/Cargo.lock":cargo,"api/Gemfile.lock":bundler})
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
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
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

fn setup(dir: &Path) -> Value {
    setup_format(dir, "sha1")
}

fn setup_format(dir: &Path, format: &str) -> Value {
    git(
        dir,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ],
    );
    let mut files = locks(
        "1.0.0",
        &format!("sha512-{}==", "A".repeat(86)),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    files["cli/Cargo.toml"] =
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\ndemo = \"=1.0.0\"\n"
            .into();
    files["web/package.json"] = r#"{"dependencies":{"demo":"1.0.0"}}"#.into();
    files["api/Gemfile"] = "source 'https://rubygems.org'\ngem 'demo', '1.0.0'\n".into();
    for (path, text) in files.as_object().unwrap() {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, text.as_str().unwrap()).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "baseline"]);
    let base = git(dir, &["rev-parse", "HEAD"]);
    let payload = |manager: &str, file: &str, data: &str| json!({"manager":manager,"file":file,"package":"demo","version":"1.1.0","data_base64":data});
    // Deliberately vary ordering. Scope keys, not array positions, bind evidence.
    json!({
        "snapshot":{"revision":base.trim(),"files":files,"config":"{packageRules:[{matchManagers:['cargo','bundler','npm'],groupName:'weekly'}]}",
            "releases":{"crate:demo":["1.1.0"],"rubygems:demo":["1.1.0"],"npm:demo":["1.1.0"]}},
        "trusted":[
            {"manager":"cargo","file":"cli/Cargo.toml","package":"demo","version":"1.1.0","checksum":CARGO_SHA},
            {"manager":"npm","file":"web/package.json","package":"demo","version":"1.1.0","resolved":"https://registry.npmjs.org/demo/-/demo-1.1.0.tgz","integrity":INTEGRITY},
            {"manager":"bundler","file":"api/Gemfile","package":"demo","version":"1.1.0","checksum":GEM_SHA}
        ],
        "payloads":[payload("npm","web/package.json",NPM),payload("bundler","api/Gemfile",GEM),payload("cargo","cli/Cargo.toml",CRATE)],
        "candidates":locks("1.1.0",INTEGRITY,CARGO_SHA,GEM_SHA)
    })
}

fn invoke(dir: &Path, request: &Value) -> Output {
    cli(
        dir,
        &[
            "branch-verified",
            "weekly",
            request["snapshot"]["revision"].as_str().unwrap(),
        ],
        Some(request),
    )
}

fn cli(dir: &Path, args: &[&str], input: Option<&Value>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(request) = input {
        cmd.stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(request).unwrap())
            .unwrap();
    }
    let output = cmd.wait_with_output().unwrap();
    for data in [NPM, GEM, CRATE] {
        assert!(!String::from_utf8_lossy(&output.stdout).contains(data));
        assert!(!String::from_utf8_lossy(&output.stderr).contains(data));
    }
    output
}

fn refs(dir: &Path) -> String {
    git(dir, &["for-each-ref", "--format=%(objectname) %(refname)"])
}

#[test]
fn one_verified_group_updates_six_files_atomically() {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    let request = setup(dir);
    let base = request["snapshot"]["revision"].as_str().unwrap();
    let first = invoke(dir, &request);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let report: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(report["created"], true);
    let commit = report["commit"].as_str().unwrap();
    assert_eq!(git(dir, &["rev-parse", &format!("{commit}^")]).trim(), base);
    assert_eq!(
        git(dir, &["diff", "--name-only", base, commit])
            .lines()
            .count(),
        6
    );
    for (file, original) in request["snapshot"]["files"].as_object().unwrap() {
        let actual = git(dir, &["show", &format!("{commit}:{file}")]);
        let expected = request["candidates"][file]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| original.as_str().unwrap().replace("1.0.0", "1.1.0"));
        assert_eq!(actual, expected);
    }
    assert_eq!(git(dir, &["rev-parse", "HEAD"]).trim(), base);
    assert!(git(dir, &["status", "--porcelain"]).is_empty());
    let before = refs(dir);
    let mut swapped = request.clone();
    swapped["payloads"][1]["data_base64"] = CRATE.into();
    swapped["payloads"][2]["data_base64"] = GEM.into();
    assert!(!invoke(dir, &swapped).status.success());
    assert_eq!(refs(dir), before);
    let retry = invoke(dir, &request);
    assert!(retry.status.success());
    let replay: Value = serde_json::from_slice(&retry.stdout).unwrap();
    assert_eq!(replay["created"], false);
    assert_eq!(replay["commit"], commit);
    assert_eq!(refs(dir), before);
}

#[test]
fn wrong_scope_or_evidence_never_creates_any_ref() {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path();
    let request = setup(dir);
    let initial = refs(dir);
    let reject = |bad: &Value| {
        assert!(!invoke(dir, bad).status.success());
        assert_eq!(refs(dir), initial);
    };
    for (path, value) in [
        ("/payloads/0/file", "other/package.json"),
        ("/payloads/1/package", "other"),
        ("/payloads/2/manager", "bundler"),
        ("/payloads/2/version", "1.1.1"),
        ("/payloads/0/data_base64", CRATE),
        ("/payloads/1/data_base64", NPM),
        ("/payloads/2/data_base64", GEM),
        ("/trusted/0/file", "other/Cargo.toml"),
        ("/trusted/2/checksum", CARGO_SHA),
    ] {
        let mut bad = request.clone();
        *bad.pointer_mut(path).unwrap() = value.into();
        reject(&bad);
    }
    let mut duplicate = request.clone();
    duplicate["payloads"][1] = request["payloads"][0].clone();
    reject(&duplicate);
    duplicate["payloads"].as_array_mut().unwrap().remove(1);
    reject(&duplicate);
    let mut absent = request;
    absent.as_object_mut().unwrap().remove("payloads");
    reject(&absent);
}

fn success(output: Output) -> Value {
    assert!(output.status.success() && output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn reject(output: Output) {
    assert!(!output.status.success() && output.stdout.is_empty());
}

#[test]
fn mixed_plan_rejects_partial_candidates_and_recovers_one_exact_tree() {
    for format in ["sha1", "sha256"] {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        let request = setup_format(dir, format);
        let snapshot = &request["snapshot"];
        let base = snapshot["revision"].as_str().unwrap();
        let plan = success(cli(dir, &["plan"], Some(snapshot)));
        assert_eq!(plan["warnings"], json!([]));
        assert_eq!(plan["dependencies"], 3);
        assert_eq!(plan["groups"].as_array().unwrap().len(), 1);
        let group = &plan["groups"][0];
        assert_eq!(group["name"], "weekly");
        assert_eq!(
            group["checked_files"],
            json!(["api/Gemfile", "cli/Cargo.toml", "web/package.json"])
        );
        let jobs = group["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), 3);
        // The read-only plan still describes all three manifests, but a plain
        // patch must not expose a mixed stale-lock update without its actual
        // Cargo/Bundler owner lock approvals. The explicit branch transaction
        // below must still produce the exact six expected files.
        let patch = cli(dir, &["patch", "weekly"], Some(snapshot));
        assert_eq!(patch.status.code(), Some(1));
        assert!(patch.stdout.is_empty());
        assert_eq!(
            patch.stderr,
            b"renovo: Cargo or Bundler lock requires paired verification\n"
        );
        let mut expected = serde_json::Map::new();
        for (job, (manager, workspace, file, datasource)) in jobs.iter().zip([
            ("bundler", "api", "api/Gemfile", "rubygems"),
            ("cargo", "cli", "cli/Cargo.toml", "crate"),
            ("npm", "web", "web/package.json", "npm"),
        ]) {
            assert_eq!(job["manager"], manager);
            assert_eq!(job["workspace"], workspace);
            assert_eq!(job["updates"].as_array().unwrap().len(), 1);
            let dep = &job["updates"][0]["dep"];
            assert_eq!(dep["manager"], manager);
            assert_eq!(dep["datasource"], datasource);
            assert_eq!(dep["file"], file);
            assert_eq!(dep["name"], "demo");
            expected.insert(
                file.to_owned(),
                snapshot["files"][file]
                    .as_str()
                    .unwrap()
                    .replace("1.0.0", "1.1.0")
                    .into(),
            );
        }
        assert_eq!(expected.len(), 3);
        for (path, body) in request["candidates"].as_object().unwrap() {
            assert!(expected.insert(path.clone(), body.clone()).is_none());
        }
        assert_eq!(expected.len(), 6);

        // The operator's index and checkout are intentionally different from
        // the immutable snapshot. No transition may replace either version.
        let file = "api/Gemfile.lock";
        fs::write(dir.join(file), "local index").unwrap();
        git(dir, &["add", file]);
        fs::write(dir.join(file), "local edits").unwrap();
        let index = fs::read(dir.join(".git/index")).unwrap();
        let preserved = || {
            assert_eq!(git(dir, &["rev-parse", "HEAD"]).trim(), base);
            assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
            assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), "local edits");
        };
        let initial = refs(dir);
        for path in request["candidates"].as_object().unwrap().keys() {
            let mut partial = request.clone();
            partial["candidates"].as_object_mut().unwrap().remove(path);
            reject(invoke(dir, &partial));
            partial["candidates"][path] = snapshot["files"][path].clone();
            reject(invoke(dir, &partial));
            assert_eq!(refs(dir), initial);
            preserved();
        }
        let created = success(invoke(dir, &request));
        let commit = created["commit"].as_str().unwrap();
        let changed = git(dir, &["diff", "--name-only", base, commit]);
        assert_eq!(
            changed.lines().collect::<std::collections::BTreeSet<_>>(),
            expected
                .keys()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>()
        );
        for (path, body) in &expected {
            assert_eq!(
                git(dir, &["show", &format!("{commit}:{path}")]),
                body.as_str().unwrap()
            );
        }
        let tree = git(dir, &["rev-parse", &format!("{commit}^{{tree}}")]);
        let tree = tree.trim();
        let change =
            |command: &str, expected: &str| cli(dir, &[command, base, expected, commit], None);
        let checked = success(change("stage-check", tree));
        assert_eq!(checked["files"], 6);
        assert_eq!(checked["tree"], tree);
        let published = refs(dir);
        reject(change("withdraw-local", base));
        assert_eq!(refs(dir), published);
        assert_eq!(success(change("withdraw-local", tree))["restored"], false);
        let held = refs(dir);
        assert_eq!(
            git(
                dir,
                &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
            )
            .trim(),
            commit
        );
        assert!(git(dir, &["branch", "--list", "renovo/*"]).is_empty());
        reject(change("stage-check", tree));
        reject(invoke(dir, &request));
        reject(change("restore-local", base));
        assert_eq!(refs(dir), held);
        preserved();
        assert_eq!(success(change("restore-local", tree))["restored"], true);
        assert_eq!(success(change("stage-check", tree)), checked);
        let retry = success(invoke(dir, &request));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        assert_eq!(refs(dir), published);
        preserved();
    }
}
