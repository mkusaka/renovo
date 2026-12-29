//! An inventory is a set of directory entries, never executable content.
use renovo::providers::hermit::{Approval, Snapshot, inventory, plan};

const FILE: &str = "tools/bin/hermit";
const ENTRIES: &[(&str, Option<&str>)] = &[
    ("hermit", None),
    ("hermit.hcl", None),
    ("gofmt", Some(".go-1.17.9.pkg")),
    (".go-1.17.9.pkg", Some("hermit")),
    ("go", Some(".go-1.17.9.pkg")),
    (".jq@stable.pkg", Some("hermit")),
    ("jq", Some(".jq@stable.pkg")),
    (".golangci-lint-1.40.0.pkg", Some("hermit")),
    ("golangci-lint", Some(".golangci-lint-1.40.0.pkg")),
];

fn approval() -> Approval<'static> {
    Approval {
        launcher: FILE,
        name: "go",
        current: "1.17.9",
        next: "1.18.2",
        commands: &["go", "gofmt"],
    }
}

#[test]
fn only_the_reviewed_link_chain_rotates() -> Result<(), String> {
    let snapshot = Snapshot {
        launcher: FILE,
        entries: ENTRIES,
    };
    let packages = inventory(&snapshot)?;
    assert_eq!(packages.len(), 3);
    assert_eq!(packages[0].commands, ["go", "gofmt"]);
    assert_eq!(packages[1].name, "golangci-lint");
    assert_eq!(packages[2].current, "@stable");
    let changes = plan(&snapshot, &approval())?;
    let mut after = ENTRIES.to_vec();
    assert_eq!(changes.len(), 4);
    for change in &changes {
        let name = change.path.strip_prefix("tools/bin/").ok_or("wrong root")?;
        if let Some(old) = &change.old {
            let pos = after
                .iter()
                .position(|&e| e == (name, Some(old.as_str())))
                .ok_or("unexpected removal")?;
            after.remove(pos);
        }
        assert!(!after.iter().any(|(n, _)| *n == name));
        if let Some(new) = &change.new {
            after.push((name, Some(new.as_str())));
        }
    }
    let updated = Snapshot {
        launcher: FILE,
        entries: &after,
    };
    let packages = inventory(&updated)?;
    assert_eq!(packages[0].current, "1.18.2");
    assert_eq!(packages[0].commands, ["go", "gofmt"]);
    assert!(plan(&updated, &approval()).is_err());
    Ok(())
}

#[test]
fn broken_aliases_foreign_targets_and_duplicate_markers_are_held() {
    for extra in [
        ("GO", None),
        (".go-1.18.2.pkg", Some("hermit")),
        (".go-1.18.2.pkg", None),
        (".tool-1.0.0.pkg", Some("../hermit")),
        ("extra", Some("/bin/hermit")),
        ("other", Some(".missing-1.2.3.pkg")),
        ("../go", Some(".go-1.17.9.pkg")),
        ("hermit", Some(".go-1.17.9.pkg")),
    ] {
        let mut entries = ENTRIES.to_vec();
        entries.push(extra);
        assert!(
            inventory(&Snapshot {
                launcher: FILE,
                entries: &entries
            })
            .is_err()
        );
    }
    for launcher in [
        "../bin/hermit",
        "/bin/hermit",
        "tools/bin/hermit.sh",
        ".git/bin/hermit",
    ] {
        assert!(
            inventory(&Snapshot {
                launcher,
                entries: ENTRIES
            })
            .is_err()
        );
    }
    assert!(
        inventory(&Snapshot {
            launcher: FILE,
            entries: &ENTRIES[1..]
        })
        .is_err()
    );
}

#[test]
fn approval_is_bound_to_current_marker_and_all_commands() {
    let snapshot = Snapshot {
        launcher: FILE,
        entries: ENTRIES,
    };
    for review in [
        Approval {
            commands: &["go"],
            ..approval()
        },
        Approval {
            launcher: "bin/hermit",
            ..approval()
        },
        Approval {
            current: "1.17.8",
            ..approval()
        },
        Approval {
            next: "1.17.9",
            ..approval()
        },
        Approval {
            next: "1.18.0-alpha.1",
            ..approval()
        },
        Approval {
            next: "../changed",
            ..approval()
        },
        Approval {
            name: "jq",
            current: "@stable",
            commands: &["jq"],
            ..approval()
        },
    ] {
        assert!(plan(&snapshot, &review).is_err());
    }
}
