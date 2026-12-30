use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::{
    Update,
    lockfile::homebrew::{Approval, edit, extract},
    providers,
};

const FILE: &str = "Formula/widget.rb";
const URL: &str = "https://github.com/org/widget/archive/refs/tags/v1.2.3.tar.gz";
const NEXT: &str = "https://github.com/org/widget/archive/refs/tags/v1.2.4.tar.gz";
const OLD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const DIGEST: &str = "e82142534c081ca732a5eb52404c63ca66c1e2c0ef343daddab0b14a6579427e";

fn archive() -> Vec<u8> {
    // A synthetic gzip-compressed USTAR with a single widget-1.2.4/widget text file.
    STANDARD.decode("H4sIAAAAAAACA+3NQQrCMBCF4Vl7ilzAOKlRzxNIWgrFiI2U3r5pN4JrkYL/t3nz3mamPnapHJ1trD9NW5Fv0+rq/ZbVZ6o2l/e97s7p7SxG5QdeYwnP+l7+U27bob8nU9JYzCPMQw7xIAAAAAAAAAAAAAAAAACAvVsA6M8tQwAoAAA=").unwrap()
}

fn formula(url: &str, digest: &str) -> String {
    format!(
        r#"class Widget < Formula
  desc "Offline 1.2.3"
  homepage "https://github.com/org/widget"
  url "{url}"
  sha256 "{digest}"
  license "MIT"

  def install
    bin.install "widget"
  end
end
"#
    )
}

fn approval() -> Approval<'static> {
    Approval {
        file: FILE,
        current_url: URL,
        current_sha256: OLD,
        next_url: NEXT,
        next_sha256: DIGEST,
    }
}

#[test]
fn edits_only_the_reviewed_pair_and_preserves_line_endings() {
    for (old, new) in [
        (URL, NEXT),
        (
            "https://github.com/org/widget/releases/download/v1.2.3/widget-1.2.3.tar.gz",
            "https://github.com/org/widget/releases/download/v1.2.4/widget-1.2.4.tar.gz",
        ),
    ] {
        for eol in ["\n", "\r\n"] {
            let before = formula(old, OLD).replace('\n', eol);
            let dep = extract(FILE, &before).unwrap();
            assert_eq!(dep.current, "1.2.3");
            assert_eq!(dep.name, "org/widget");
            assert_eq!(dep.manager, "homebrew");
            assert_eq!(dep.datasource, "github-releases");
            let update = Update {
                dep,
                next: "1.2.4".into(),
            };
            assert!(providers::edit(&before, &update).is_err());
            let grant = Approval {
                current_url: old,
                next_url: new,
                ..approval()
            };
            let after = edit(&before, &update, &grant, &archive()).unwrap();
            assert_eq!(after, formula(new, DIGEST).replace('\n', eol));
            assert_eq!(extract(FILE, &after).unwrap().current, "1.2.4");
            assert!(edit(&after, &update, &grant, &archive()).is_err());
        }
    }
}

#[test]
fn rejects_dynamic_duplicate_nested_or_ambiguous_inputs() {
    let source = formula(URL, OLD);
    for (from, to) in [
        ("class Widget", "class Other"),
        ("widget/archive", "other/archive"),
        ("org/widget", "../widget"),
        ("github.com", "github.com.invalid"),
        ("widget/archive", "widget/archive/../archive"),
        ("tags/v1.2.3", "tags/v1.2.3-beta"),
        ("tags/v1.2.3", "tags/v#{version}"),
        ("  url", "  url \"other\"\n  url"),
        ("  sha256", "  sha256 \"other\"\n  sha256"),
        ("  sha256", "  resource \"asset\" do\n  sha256"),
        ("  def install", "  bottle do\n  end\n  def install"),
        ("  desc", "  version \"4.0.0\"\n  desc"),
        ("  desc", "  mirror \"other\"\n  desc"),
        ("  desc", "  # desc"),
        ("bin.install", "system"),
        (OLD, "placeholder"),
        ("Offline", "#{value}"),
    ] {
        assert!(extract(FILE, &source.replace(from, to)).is_err(), "{from}");
    }
    for path in ["widget.rb", "Formula/other.rb", "Formula/../widget.rb"] {
        assert!(extract(path, &source).is_err());
    }
    let mismatched = formula(
        "https://github.com/org/widget/releases/download/v1.2.3/widget-1.2.4.tar.gz",
        OLD,
    );
    assert!(extract(FILE, &mismatched).is_err());
}

#[test]
fn checks_archive_bytes_approval_and_update_identity() {
    let source = formula(URL, OLD);
    let mut update = Update {
        dep: extract(FILE, &source).unwrap(),
        next: "1.2.4".into(),
    };
    let mut bytes = archive();
    for grant in [
        Approval {
            file: "Formula/other.rb",
            ..approval()
        },
        Approval {
            current_url: NEXT,
            ..approval()
        },
        Approval {
            current_sha256: DIGEST,
            ..approval()
        },
        Approval {
            next_url: URL,
            ..approval()
        },
        Approval {
            next_url: "https://github.com/other/widget/archive/refs/tags/v1.2.4.tar.gz",
            ..approval()
        },
        Approval {
            next_sha256: OLD,
            ..approval()
        },
    ] {
        assert!(edit(&source, &update, &grant, &bytes).is_err());
    }
    for version in [
        "1.2.2",
        "1.2.3",
        "1.2.4-beta",
        "1.2.4+build",
        "v1.2.4",
        "1.x",
    ] {
        update.next = version.into();
        let next = NEXT.replace("1.2.4", version);
        assert!(
            edit(
                &source,
                &update,
                &Approval {
                    next_url: &next,
                    ..approval()
                },
                &bytes
            )
            .is_err()
        );
    }
    update.next = "1.2.4".into();
    let mut forged = update.clone();
    forged.dep.name = "other/widget".into();
    assert!(edit(&source, &forged, &approval(), &bytes).is_err());
    update.dep.current = "1.2.2".into();
    assert!(edit(&source, &update, &approval(), &bytes).is_err());
    update.dep.current = "1.2.3".into();
    bytes[23] ^= 1;
    assert!(edit(&source, &update, &approval(), &bytes).is_err());
    assert!(edit(&source, &update, &approval(), &[]).is_err());
}

fn transaction(base: &str, source: &str) -> serde_json::Value {
    use sha2::{Digest, Sha256};
    serde_json::json!({
        "revision":base,
        "group":{"name":"weekly","updates":[{"dep":extract(FILE,source).unwrap(),"next":"1.2.4"}]},
        "source":source,
        "manifest_sha256":format!("{:x}",Sha256::digest(source.as_bytes())),
        "approval":{"file":FILE,"current_url":URL,"current_sha256":OLD,"next_url":NEXT,"next_sha256":DIGEST},
        "archive_base64":STANDARD.encode(archive())
    })
}

#[test]
fn proposal_rejects_wrong_base_source_and_ambiguous_transactions() {
    use renovo::publish::homebrew_proposal;
    use serde_json::json;
    let base = "a".repeat(40);
    let request = transaction(&base, &formula(URL, OLD));
    let body = serde_json::to_vec(&request).unwrap();
    let patch = homebrew_proposal(&body, "weekly", &base).unwrap();
    assert_eq!(patch.revision(), base);
    assert_eq!(patch.files().len(), 1);
    assert_eq!(patch.files()[FILE], formula(NEXT, DIGEST));
    assert!(homebrew_proposal(&body, "other", &base).is_err());
    assert!(homebrew_proposal(&body, "weekly", &"b".repeat(40)).is_err());
    for (path, value) in [
        ("/manifest_sha256", json!(OLD)),
        (
            "/source",
            json!(formula(URL, OLD).replace("Offline", "Changed")),
        ),
        ("/archive_base64", json!("not base64")),
        ("/approval/file", json!("other.rb")),
        ("/approval", json!([FILE, URL, OLD, NEXT, DIGEST])),
        ("/group", json!(["weekly", request["group"]["updates"]])),
        (
            "/group/updates/0",
            json!([request["group"]["updates"][0]["dep"], "1.2.4"]),
        ),
        ("/group/updates", json!([])),
        (
            "/group/updates",
            json!([
                request["group"]["updates"][0],
                request["group"]["updates"][0]
            ]),
        ),
        ("/approval/next_sha256", json!(OLD)),
    ] {
        let mut changed = request.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(
            homebrew_proposal(&serde_json::to_vec(&changed).unwrap(), "weekly", &base).is_err(),
            "{path}"
        );
    }
    let mut extra_field = request.clone();
    extra_field["group"]["updates"][0]["dep"]["unexpected"] = json!(true);
    assert!(
        homebrew_proposal(&serde_json::to_vec(&extra_field).unwrap(), "weekly", &base).is_err()
    );
    let mut with_extra = request;
    with_extra["proposed"] = json!("ignored");
    assert!(homebrew_proposal(&serde_json::to_vec(&with_extra).unwrap(), "weekly", &base).is_err());
    assert!(homebrew_proposal(&vec![0; 16 * 1024 * 1024 + 1], "weekly", &base).is_err());
}

#[test]
fn homebrew_cli_verifies_and_creates_one_branch_without_touching_checkout() {
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(repo.path())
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
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-q", "-b", "main"]);
    let source = formula(URL, OLD);
    fs::create_dir(repo.path().join("Formula")).unwrap();
    let path = repo.path().join(FILE);
    fs::write(&path, &source).unwrap();
    git(&["add", FILE]);
    git(&["commit", "-qm", "base"]);
    let base = git(&["rev-parse", "HEAD"]).trim().to_owned();
    fs::write(&path, "staged").unwrap();
    git(&["add", FILE]);
    fs::write(&path, "dirty").unwrap();
    let request = transaction(&base, &source);
    let run = |command: &str, request: &serde_json::Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(repo.path())
            .args([command, "weekly", &base])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(request).unwrap())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        for output in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(output).contains(&STANDARD.encode(archive())));
        }
        out
    };
    let verified = run("verify-homebrew", &request);
    assert!(verified.status.success());
    let proposal: serde_json::Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(proposal[FILE], formula(NEXT, DIGEST));
    let divergent = transaction(&base, &source.replace("Offline", "Different"));
    assert!(!run("branch-homebrew", &divergent).status.success());
    assert!(git(&["branch", "--list", "renovo/*"]).is_empty());
    for created in [true, false] {
        let published = run("branch-homebrew", &request);
        assert!(published.status.success());
        let report: serde_json::Value = serde_json::from_slice(&published.stdout).unwrap();
        assert_eq!(report["created"], created);
        let commit = report["commit"].as_str().unwrap();
        assert_eq!(
            git(&["show", &format!("{commit}:{FILE}")]),
            formula(NEXT, DIGEST)
        );
    }
    assert_eq!(git(&["branch", "--list", "renovo/*"]).lines().count(), 1);
    assert_eq!(git(&["rev-parse", "HEAD"]).trim(), base);
    assert_eq!(git(&["show", &format!(":{FILE}")]), "staged");
    assert_eq!(fs::read_to_string(path).unwrap(), "dirty");
    git(&["commit", "-qm", "new base"]);
    assert!(!run("branch-homebrew", &request).status.success());
}
