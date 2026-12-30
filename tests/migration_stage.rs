//! A correctly named branch and single-parent commit are insufficient to
//! approve an administrative change. Exercise the CLI without credentials.
use std::{fs, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn migration_staging_reconstructs_exactly_one_config() -> Result<()> {
    for format in ["sha1", "sha256"] {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let git = |args: &[&str]| -> Result<String> {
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
                .output()?;
            assert!(out.status.success());
            Ok(String::from_utf8(out.stdout)?.trim().to_owned())
        };
        git(&[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ])?;
        let config = ".github/renovate.json5";
        fs::create_dir(dir.join(".github"))?;
        fs::write(
            dir.join(config),
            "{// keep\n separateMajorReleases:true,\n}\n",
        )?;
        fs::write(dir.join("package.json"), "{}")?;
        git(&["add", "."])?;
        git(&["commit", "-qm", "base"])?;
        let base = git(&["rev-parse", "HEAD"])?;
        let run = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_renovo"))
                .current_dir(dir)
                .args(args)
                .output()
        };
        let branch = run(&["migrate-branch", config, &base])?;
        assert!(branch.status.success());
        let local: serde_json::Value = serde_json::from_slice(&branch.stdout)?;
        let commit = local["commit"].as_str().ok_or("missing commit")?;
        let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")])?;
        let check = |tree: &str, commit: &str, allowed: bool| -> Result<()> {
            let out = run(&["stage-check", &base, tree, commit])?;
            assert_eq!(out.status.success(), allowed);
            if allowed {
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&out.stdout)?["files"],
                    1
                );
            } else {
                assert!(out.stdout.is_empty());
            }
            Ok(())
        };
        let expected = "{// keep\n separateMajorMinor:true,\n}\n";
        for (config_text, package) in [
            ("{// changed\n separateMajorMinor:true,\n}\n", "{}"),
            ("{// keep\n separateMajorMinor:false,\n}\n", "{}"),
            (expected, "{\"name\":\"extra\"}"),
        ] {
            fs::write(dir.join(config), config_text)?;
            fs::write(dir.join("package.json"), package)?;
            git(&["add", "."])?;
            let other_tree = git(&["write-tree"])?;
            let other_commit = git(&["commit-tree", &other_tree, "-p", &base, "-m", "migration"])?;
            git(&[
                "branch",
                &format!("renovo/{base}/{other_tree}"),
                &other_commit,
            ])?;
            check(&other_tree, &other_commit, false)?;
            // Index and checkout modifications must not affect the approved migration.
            check(&tree, commit, true)?;
        }
        git(&["commit", "-qm", "move HEAD"])?;
        check(&tree, commit, false)?;
    }
    Ok(())
}
