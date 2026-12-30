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

#[test]
fn project_workflows_accept_only_exact_in_memory_commit_and_tag_transitions() -> Result<(), String>
{
    use renovo::providers::digest::apply_annotated;
    use std::collections::BTreeMap;

    for (file, body) in [
        (
            ".github/workflows/ci.yml",
            include_str!("../.github/workflows/ci.yml"),
        ),
        (
            ".github/workflows/reference.yml",
            include_str!("../.github/workflows/reference.yml"),
        ),
        (
            ".github/workflows/candidate.yml",
            include_str!("../.github/workflows/candidate.yml"),
        ),
    ] {
        // Count the project's literal step lines independently of the scanner.
        // The approvals below are synthetic test inputs, never operator grants.
        let mut pins = BTreeMap::new();
        for line in body.lines() {
            let field = line.trim_start();
            let Some(value) = field
                .strip_prefix("- uses: ")
                .or_else(|| field.strip_prefix("uses: "))
            else {
                continue;
            };
            if let Some(local) = value.strip_prefix("./") {
                assert!(!local.contains('@'));
                assert!(local.split('/').all(|p| !matches!(p, "" | "." | "..")));
                continue;
            }
            let (reference, tag) = value.split_once(" # ").ok_or("missing pinact comment")?;
            let (action, current) = reference
                .split_once('@')
                .ok_or("missing action object ID")?;
            *pins.entry((action, current, tag)).or_insert(0_usize) += 1;
        }
        assert!(!pins.is_empty(), "{file}");
        for ((action, current, tag), occurrences) in pins {
            let approved = Approval {
                file,
                source_sha256: Sha256::digest(body).into(),
                action,
                current,
                next: NEXT,
                occurrences,
            };
            let mut version =
                semver::Version::parse(tag.strip_prefix('v').ok_or("missing tag prefix")?)
                    .map_err(|_| "invalid tag")?;
            version.patch += 1;
            let target = format!("v{version}");
            let updated = apply_annotated(file, body, &approved, tag, &target)?;
            let old = format!("uses: {action}@{current} # {tag}");
            let new = format!("uses: {action}@{NEXT} # {target}");
            assert_eq!(updated, body.replace(&old, &new), "{file}: {action}");
            assert_eq!(updated.matches(&new).count(), occurrences);
            assert!(apply_annotated(file, &updated, &approved, tag, &target).is_err());
            assert_eq!(
                providers::extract(file, body)?,
                providers::extract(file, &updated)?
            );
        }
    }
    Ok(())
}

#[test]
fn generated_workflows_preserve_nested_script_bytes_and_unselected_matrix_rows()
-> Result<(), String> {
    use renovo::providers::digest::apply_annotated;
    let mut cases = 0;
    for ending in ["\n", "\r\n"] {
        for quote in ["", "'", "\""] {
            for run in [
                "- run: |",
                "- 'run': >-",
                "- \"run\": |+",
                "- name: script\n        'run': |",
            ] {
                for selector in ["matrix.runner", "matrix.other"] {
                    let render = |commit: &str, tag: &str| {
                        let mut body = format!(
                            "jobs:\n  build:\n    strategy:\n      matrix:\n        include:\n          - arch: aarch64\n            runner: ubuntu-22.04-arm\n    runs-on: ${{{{ {selector} }}}}\n    steps:\n"
                        );
                        body.push_str(&format!(
                            "      - uses: {quote}{TARGET}@{commit}{quote} # {tag}\n"
                        ));
                        body.push_str(&format!(
                            "      {run}\n          # π\n          - uses: {quote}{TARGET}@{OLD}{quote} # v1.2.3\n          uses: org/example@v1.0.0\n          strategy:\n            matrix:\n              include:\n                - arch: aarch64\n                  runner: ubuntu-20.04-arm\n"
                        ));
                        body.push_str(&format!(
                            "      - name: actual step\n        uses: {quote}{TARGET}@{commit}{quote}  #  {tag}  \n      - uses: org/example@v1.0.0\n"
                        ));
                        body.replace('\n', ending)
                    };
                    let body = render(OLD, "v1.2.3");
                    let expected = render(NEXT, "v10.11.12");
                    let approved = approval(&body);
                    let updated = apply_annotated(FILE, &body, &approved, "v1.2.3", "v10.11.12")?;
                    assert_eq!(updated, expected);
                    let deps = providers::extract(FILE, &updated)?;
                    assert_eq!(deps.len(), 1 + usize::from(selector == "matrix.runner"));
                    let action = deps
                        .iter()
                        .find(|d| d.name == "org/example")
                        .ok_or("missing action")?;
                    let edited = providers::edit(
                        &updated,
                        &Update {
                            dep: action.clone(),
                            next: "v2.0.0".into(),
                        },
                    )?;
                    assert_eq!(
                        edited,
                        expected
                            .replace("- uses: org/example@v1.0.0", "- uses: org/example@v2.0.0")
                    );
                    if selector == "matrix.runner" {
                        let arm = deps
                            .iter()
                            .find(|d| d.name == "ubuntu-arm")
                            .ok_or("missing matrix row")?;
                        assert_eq!(arm.current, "22.04");
                        let matrix = providers::edit(
                            &updated,
                            &Update {
                                dep: arm.clone(),
                                next: "24.04".into(),
                            },
                        )?;
                        assert_eq!(
                            matrix,
                            expected.replace("ubuntu-22.04-arm", "ubuntu-24.04-arm")
                        );
                    }
                    let ambiguous = body.replacen("#  v1.2.3", "#  v1.2.3 extra", 1);
                    assert!(
                        apply_annotated(
                            FILE,
                            &ambiguous,
                            &approval(&ambiguous),
                            "v1.2.3",
                            "v10.11.12"
                        )
                        .is_err()
                    );
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 48);
    Ok(())
}

#[test]
fn reviewed_comments_preserve_known_prefixes_and_reject_prose() -> Result<(), String> {
    use renovo::providers::digest::apply_annotated;

    for prefix in ["@", "pin @", "tag=", "renovate: tag="] {
        let input = body().replace(
            &format!("@{OLD}'"),
            &format!("@{OLD}'  #   {prefix}v1.2.3  "),
        );
        let approved = approval(&input);
        let edited = apply_annotated(FILE, &input, &approved, "v1.2.3", "v2.0.0")?;
        let expected = apply(FILE, &input, &approved)?.replace("v1.2.3", "v2.0.0");
        assert_eq!(edited, expected);
        assert!(providers::extract(FILE, &edited)?.is_empty());
        for invalid in [
            "pin v1.2.3",
            "tag= v1.2.3",
            "renovate: tag=v1.2.3 # later",
            "renovate: tag=v1.2.3 extra",
            "tag=@v1.2.3",
            "pin @v1.2.4",
            "renovate: tag=v1.2.30",
        ] {
            let modified = input.replace(&format!("{prefix}v1.2.3"), invalid);
            let review = approval(&modified);
            let result = apply_annotated(FILE, &modified, &review, "v1.2.3", "v2.0.0");
            assert!(result.is_err());
        }
    }
    Ok(())
}
