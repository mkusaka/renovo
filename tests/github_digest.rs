//! Independently reviewed SHA substitution cannot become an automatic update.
use renovo::{
    Dependency, Update,
    isolation::lookup,
    providers::{
        self,
        digest::{Approval, apply},
    },
};
use serde_json::json;
use sha2::{Digest, Sha256};

const FILE: &str = ".github/workflows/build.yml";
const OLD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NEXT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const TARGET: &str = "example/actions/build";
fn approval(content: &str) -> Approval<'static> {
    Approval {
        file: FILE,
        source_sha256: Sha256::digest(content).into(),
        action: TARGET,
        current: OLD,
        next: NEXT,
        occurrences: 2,
    }
}
fn body() -> String {
    format!(
        "jobs:\r\n  job:\r\n    steps:\r\n      - uses: {TARGET}@{OLD} # v1.2.3\r\n      - uses: example/actions/test@{OLD}\r\n      - run: |\r\n          uses: {TARGET}@{OLD}\r\n      - name: repeat\r\n        uses: '{TARGET}@{OLD}'\r\n"
    )
}

#[test]
fn exact_subdirectory_and_count_bind_the_only_replacements() -> Result<(), String> {
    let input = body();
    let approved = approval(&input);
    let after = apply(FILE, &input, &approved)?;
    assert_eq!(
        after,
        input
            .replace(
                &format!("- uses: {TARGET}@{OLD}"),
                &format!("- uses: {TARGET}@{NEXT}")
            )
            .replace(&format!("'{TARGET}@{OLD}'"), &format!("'{TARGET}@{NEXT}'"))
    );
    assert!(apply(FILE, &after, &approved).is_err());
    assert!(apply(FILE, &after, &approval(&after)).is_err());
    assert!(providers::extract(FILE, &input)?.is_empty());
    assert!(providers::extract(FILE, &after)?.is_empty());
    Ok(())
}

#[test]
fn stale_unreviewed_or_mixed_references_are_held() {
    let input = body();
    let permitted = approval(&input);
    assert!(apply(FILE, &format!("{input}# changed"), &permitted).is_err());
    assert!(apply(".github/workflows/other.yml", &input, &permitted).is_err());
    for bad in [
        "v1",
        "0000000000000000000000000000000000000000",
        "deadbeef",
        OLD,
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "bbb\nrun: echo",
    ] {
        assert!(
            apply(
                FILE,
                &input,
                &Approval {
                    next: bad,
                    ..approval(&input)
                }
            )
            .is_err()
        );
    }
    for occurrences in [0, 1, 3, 1025] {
        assert!(
            apply(
                FILE,
                &input,
                &Approval {
                    occurrences,
                    ..approval(&input)
                }
            )
            .is_err()
        );
    }
    for alternate in ["v1.2.3", "main", "release/one", NEXT] {
        let mixed = input.replacen(OLD, alternate, 1);
        assert!(apply(FILE, &mixed, &approval(&mixed)).is_err());
    }
    for path in [
        "./workflow.yml",
        ".github/workflows/../other.yml",
        ".github/workflows/sub/a.yml",
    ] {
        assert!(
            apply(
                path,
                &input,
                &Approval {
                    file: path,
                    ..approval(&input)
                }
            )
            .is_err()
        );
    }
}

#[test]
fn no_automatic_edit_or_lookup_grant() {
    let dep = Dependency {
        manager: "github-actions".into(),
        datasource: "github-digest".into(),
        name: TARGET.into(),
        file: FILE.into(),
        current: OLD.into(),
    };
    assert!(
        providers::edit(
            &body(),
            &Update {
                dep,
                next: NEXT.into()
            }
        )
        .is_err()
    );
    let scope = json!({"repository":"example/project","workspace":".github/workflows","manager":"github-actions","datasource":"github-digest","package":TARGET});
    let input = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://example.invalid/metadata","mode":"public","ttl_seconds":10}});
    assert!(lookup::check(input.to_string().as_bytes()).is_err());
}

#[test]
fn optional_tag_comment_must_match_every_approved_reference() -> Result<(), String> {
    use renovo::providers::digest::apply_annotated;
    let input = body().replace(&format!("@{OLD}'"), &format!("@{OLD}'  #  v1.2.3  "));
    let approved = approval(&input);
    let after = apply_annotated(FILE, &input, &approved, "v1.2.3", "v11.12.13")?;
    assert_eq!(
        after,
        apply(FILE, &input, &approved)?.replace("v1.2.3", "v11.12.13")
    );
    for bad in ["", "#v1.2.3", "# v1.2.30", "# v1.2.3 note", "# v1.2.4"] {
        let stale = input.replacen("# v1.2.3", bad, 1);
        assert!(apply_annotated(FILE, &stale, &approval(&stale), "v1.2.3", "v2.0.0").is_err());
    }
    for bad in ["v2", "2.0.0", "v1.2.2", "v1.2.3", "v2.0.0\nrun: echo"] {
        assert!(apply_annotated(FILE, &input, &approved, "v1.2.3", bad).is_err());
    }
    let short = input.replace("v1.2.3", "v4");
    assert!(apply_annotated(FILE, &short, &approval(&short), "v4", "v10").is_ok());
    Ok(())
}
