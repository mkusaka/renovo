use renovo::providers::copier::{Approval, File, fingerprint, verify};

const FILE: &str = "app/.copier-answers.dev.yml";
const TEMPLATE: &str = "git+https://github.com/example/project.git";
const OLD: &str = "# generated\r\n_commit: v1.2.3\r\n_src_path: git+https://github.com/example/project.git\r\nproject: test\r\n";
const NEW: &str = "# generated\r\n_commit: v1.3.0\r\n_src_path: git+https://github.com/example/project.git\r\nproject: test\r\n";
fn file<'a>(path: &'a str, text: &'a str) -> File<'a> {
    File {
        path,
        mode: 0o100644,
        text,
    }
}

fn approve(before: &[File<'_>], after: &[File<'_>]) -> Result<Approval<'static>, String> {
    Ok(Approval {
        answers: FILE,
        template: TEMPLATE,
        current: "v1.2.3",
        next: "v1.3.0",
        original: fingerprint(FILE, before)?,
        target: fingerprint(FILE, after)?,
    })
}

#[test]
fn reviewed_additions_removals_and_modifications_bind_entire_tree() -> Result<(), String> {
    let before = [
        file(FILE, OLD),
        file("app/old.txt", "old"),
        file("app/other", "unchanged"),
    ];
    let mut after = [
        file(FILE, NEW),
        file("app/new.txt", "new"),
        file("app/other", "unchanged"),
    ];
    let review = approve(&before, &after)?;
    verify(&before, &after, &review)?;
    assert!(verify(&before[..2], &after, &review).is_err());
    assert!(verify(&before, &after[..2], &review).is_err());
    after[1].text = "unreviewed";
    assert!(verify(&before, &after, &review).is_err());
    Ok(())
}

#[test]
fn unsupported_or_inconsistent_answers_are_held_even_with_matching_digests() -> Result<(), String> {
    let before = [file(FILE, OLD)];
    for text in [
        OLD.to_owned(),
        NEW.replace("project: test", "project: other"),
        NEW.replace("example", "different"),
        NEW.replace("v1.3.0", "v1.4.0"),
        NEW.replace("v1.3.0", "'v1.3.0'"),
        NEW.repeat(2),
        NEW.replace("project: test", "project: &value test"),
        NEW.replace("project: test", "  project: test"),
    ] {
        let after = [file(FILE, &text)];
        assert!(verify(&before, &after, &approve(&before, &after)?).is_err());
    }
    Ok(())
}

#[test]
fn executable_links_conflicts_and_ambiguous_trees_are_denied() {
    let answers = file(FILE, NEW);
    let mut input = [answers, file("app/widget", "plain")];
    for mode in [0o100755, 0o120000, 0o160000] {
        input[1].mode = mode;
        assert!(fingerprint(FILE, &input).is_err());
    }
    for path in [
        "app/../other",
        "outside",
        "app/.git/config",
        "app/.copier-answers.yml",
        "app/x.rej",
        "app/a//b",
        FILE,
    ] {
        assert!(fingerprint(FILE, &[answers, file(path, "text")]).is_err());
    }
    for text in ["<<<<<<< ours\n", ">>>>>>> theirs\n", "binary\0data"] {
        assert!(fingerprint(FILE, &[answers, file("app/x", text)]).is_err());
    }
    for path in ["app/x", "app/x/y"] {
        assert!(fingerprint(FILE, &[answers, file("app/X", "text"), file(path, "text")]).is_err());
    }
    assert!(fingerprint(FILE, &[file("app/z", "text"), answers]).is_err());
}
