//! Synthetic four-target transactions. No release downloads or Ruby execution.
use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::{
    Update,
    lockfile::homebrew::{
        Approval,
        platforms::{MAX_ARCHIVE, TARGETS, edit, extract},
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    array::from_fn,
    io::Write,
    process::{Command, Output, Stdio},
};

const FILE: &str = "Formula/widget.rb";
const BASE: &str = "aaaaaaaabbbbbbbbccccccccddddddddeeeeeeee";
const OLD: &str = "1.0.0";
const NEXT: &str = "1.12.2";

fn link(i: usize, version: &str) -> String {
    format!(
        "https://github.com/example/widget/releases/download/v{version}/widget_{version}_{}.tar.gz",
        TARGETS[i]
    )
}

fn bytes(i: usize) -> Vec<u8> {
    // A gzip stream containing a synthetic text marker, with distinct MTIME.
    let mut data = STANDARD
        .decode("H4sIAAAAAAACAyuuzCvJSC3JTFZILErOyCxLVUjOzytJzSsBAAM/mewZAAAA")
        .unwrap();
    data[4] = i as u8;
    data
}

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

fn formula(version: &str) -> String {
    let mut output = format!(
        "class Widget < Formula\n  desc \"Preserve 1.0.0\"\n  homepage \"https://github.com/example/widget\"\n  version \"{version}\"\n  license \"MIT\"\n"
    );
    for (n, platform) in ["macos", "linux"].iter().enumerate() {
        output.push_str(&format!(
            "\n  on_{platform} do\n    if Hardware::CPU.arm?\n"
        ));
        for i in [2 * n, 2 * n + 1] {
            if i % 2 == 1 {
                output.push_str("    else\n");
            }
            let url = link(i, version);
            let sha = digest(&bytes(if version == OLD { i } else { i + 4 }));
            output.push_str(&format!("      url \"{url}\"\n      sha256 \"{sha}\"\n"));
        }
        output.push_str("    end\n  end\n");
    }
    output.push_str(
        r##"
  def install
    bin.install "widget"
  end

  def caveats
    <<~EOS
      Installation at #{opt_bin}
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/widget version")
  end
end
"##,
    );
    output
}

fn envelope() -> Value {
    let source = formula(OLD);
    let update = Update {
        dep: extract(FILE, &source).unwrap(),
        next: NEXT.into(),
    };
    let approvals: [Value; 4] = from_fn(|i| {
        json!({
            "file":FILE, "current_url":link(i,OLD),"current_sha256":digest(&bytes(i)),
            "next_url":link(i,NEXT),"next_sha256":digest(&bytes(i+4))
        })
    });
    let archives: [String; 4] = from_fn(|i| STANDARD.encode(bytes(i + 4)));
    json!({"revision":BASE,"group":{"name":"weekly","updates":[update]},
        "source":source,"manifest_sha256":digest(source.as_bytes()),
        "approvals":approvals,"archive_base64":archives})
}

fn approvals(body: &[u8]) -> [Approval<'_>; 4] {
    serde_json::from_slice(body).unwrap()
}

#[test]
fn preserves_every_non_release_byte_and_checks_each_approval() {
    let encoded = serde_json::to_vec(&envelope()["approvals"]).unwrap();
    let data: [Vec<u8>; 4] = from_fn(|i| bytes(i + 4));
    let archives = data.each_ref().map(Vec::as_slice);
    for ending in ["\n", "\r\n"] {
        let source = formula(OLD).replace('\n', ending);
        let update = Update {
            dep: extract(FILE, &source).unwrap(),
            next: NEXT.into(),
        };
        let approved = approvals(&encoded);
        let out = edit(&source, &update, &approved, archives).unwrap();
        assert_eq!(out, formula(NEXT).replace('\n', ending));
        assert_eq!(extract(FILE, &out).unwrap().current, NEXT);
        assert!(edit(&out, &update, &approved, archives).is_err());
        for i in 0..4 {
            let mut bad = approvals(&encoded);
            bad[i].next_url = approved[(i + 1) % 4].next_url;
            assert!(edit(&source, &update, &bad, archives).is_err());
            let mut corrupt = archives;
            corrupt[i] = b"partial";
            assert!(edit(&source, &update, &approved, corrupt).is_err());
        }
        let mut swapped = archives;
        swapped.swap(0, 3);
        let mut bad = approvals(&encoded);
        bad.swap(0, 3);
        assert!(edit(&source, &update, &bad, swapped).is_err());
        let mut duplicate = archives;
        duplicate[3] = archives[0];
        let mut bad = approvals(&encoded);
        bad[3].next_sha256 = approved[0].next_sha256;
        assert!(edit(&source, &update, &bad, duplicate).is_err());
    }
}

#[test]
fn rejects_structural_changes_and_untrusted_substitutions() {
    let source = formula(OLD);
    for invalid in [
        source.replace("on_macos", "on_linux"),
        source.replace("CPU.arm?", "CPU.intel?"),
        source.replace("darwin_arm64", "darwin_amd64"),
        source.replace("linux_amd64", "linux_arm64"),
        source
            .replace("example/widget", "different/widget")
            .replacen("different/widget", "example/widget", 1),
        source.replace("#{opt_bin}", "#{unapproved}"),
        source.replace("Installation", "EOS\n      Installation"),
        source.replace("bin.install \"widget\"", "bin.install \"other\""),
        source.replace("version \"1.0.0\"", "version \"1.0.1\""),
        format!("{source}# trailing data"),
    ] {
        assert!(extract(FILE, &invalid).is_err());
    }
    assert!(extract("Formula/other.rb", &source).is_err());
    let body = serde_json::to_vec(&envelope()["approvals"]).unwrap();
    let mut approved = approvals(&body);
    let mut update = Update {
        dep: extract(FILE, &source).unwrap(),
        next: NEXT.into(),
    };
    let data: [Vec<u8>; 4] = from_fn(|i| bytes(i + 4));
    let mut archives = data.each_ref().map(Vec::as_slice);
    update.dep.name = "other/widget".into();
    assert!(edit(&source, &update, &approved, archives).is_err());
    update.dep = extract(FILE, &source).unwrap();
    let mut oversized = bytes(7);
    oversized.resize(MAX_ARCHIVE + 1, 0);
    archives[3] = &oversized;
    let hash = digest(&oversized);
    approved[3].next_sha256 = &hash;
    assert!(edit(&source, &update, &approved, archives).is_err());
}

fn verify(body: &Value) -> Output {
    invoke(
        body,
        "verify-homebrew-platforms",
        BASE,
        std::path::Path::new("."),
    )
}

fn invoke(body: &Value, command: &str, base: &str, directory: &std::path::Path) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .args([command, "weekly", base])
        .current_dir(directory)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(body).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn verify_cli_binds_revision_manifest_and_all_four_artifacts() {
    let request = envelope();
    let output = verify(&request);
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({(FILE):formula(NEXT)})
    );
    for index in 0..4 {
        let mut positional = request.clone();
        let row = &request["approvals"][index];
        positional["approvals"][index] = json!([
            row["file"],
            row["current_url"],
            row["current_sha256"],
            row["next_url"],
            row["next_sha256"]
        ]);
        let output = verify(&positional);
        assert!(!output.status.success() && output.stdout.is_empty());
    }
    let mut extra = request.clone();
    extra["group"]["updates"][0]["dep"]["unexpected"] = json!(true);
    assert!(!verify(&extra).status.success());
    for field in ["approvals", "archive_base64"] {
        let mut swapped = request.clone();
        swapped[field].as_array_mut().unwrap().swap(1, 2);
        let mut partial = request.clone();
        partial[field].as_array_mut().unwrap().pop();
        for invalid in [swapped, partial] {
            let rejected = verify(&invalid);
            assert!(!rejected.status.success());
            assert!(rejected.stdout.is_empty());
        }
    }
    for field in ["revision", "manifest_sha256", "source"] {
        let mut stale = request.clone();
        stale[field] = json!("private-marker");
        let result = verify(&stale);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("private-marker"));
    }
}

#[test]
fn output_stays_within_the_same_formula_limit() {
    let original = formula(OLD);
    let source = original.replace(
        "Installation",
        &"x".repeat(16 * 1024 - original.len() + "Installation".len()),
    );
    assert_eq!(source.len(), 16 * 1024);
    let dep = extract(FILE, &source).unwrap();
    let approval_bytes = serde_json::to_vec(&envelope()["approvals"]).unwrap();
    let data: [Vec<u8>; 4] = from_fn(|i| bytes(i + 4));
    let archives = data.each_ref().map(Vec::as_slice);
    let update = Update {
        dep,
        next: NEXT.into(),
    };
    assert!(edit(&source, &update, &approvals(&approval_bytes), archives).is_err());
}

#[test]
fn platform_branch_is_atomic_idempotent_and_bound_to_committed_bytes() {
    use std::fs;
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    let git = |args: &[&str]| {
        let result = Command::new("git")
            .current_dir(root)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1")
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
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    git(&["init", "-q", "-b", "main"]);
    fs::create_dir(root.join("Formula")).unwrap();
    let path = root.join(FILE);
    fs::write(&path, formula(OLD)).unwrap();
    git(&["add", FILE]);
    git(&["commit", "-qm", "base"]);
    let base = git(&["rev-parse", "HEAD"]).trim().to_owned();
    let mut request = envelope();
    request["revision"] = json!(base);
    let run = |body: &Value| invoke(body, "branch-homebrew-platforms", &base, root);
    let branches = || git(&["branch", "--list", "renovo/*"]);
    let mut changed = request.clone();
    let alternative = formula(OLD).replace("Preserve", "Different");
    changed["source"] = json!(alternative);
    changed["manifest_sha256"] = json!(digest(alternative.as_bytes()));
    assert!(!run(&changed).status.success());
    let mut swapped = request.clone();
    swapped["archive_base64"].as_array_mut().unwrap().swap(1, 2);
    assert!(!run(&swapped).status.success());
    assert!(branches().is_empty());
    fs::write(&path, "staged").unwrap();
    git(&["add", FILE]);
    fs::write(&path, "dirty").unwrap();
    let mut commits = Vec::new();
    for created in [true, false] {
        let result = run(&request);
        assert!(result.status.success());
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["created"], created);
        let commit = report["commit"].as_str().unwrap();
        assert_eq!(git(&["show", &format!("{commit}:{FILE}")]), formula(NEXT));
        commits.push(commit.to_owned());
    }
    assert_eq!(commits[0], commits[1]);
    assert_eq!(branches().lines().count(), 1);
    assert_eq!(git(&["rev-parse", "HEAD"]).trim(), base);
    assert_eq!(git(&["show", &format!(":{FILE}")]), "staged");
    assert_eq!(fs::read_to_string(path).unwrap(), "dirty");
    git(&["commit", "-qm", "advanced"]);
    let refs = git(&["show-ref"]);
    assert!(!run(&request).status.success());
    assert_eq!(git(&["show-ref"]), refs);
}
