use renovo::reconcile::{
    dashboard::{TrustedIssue, VerifiedEdit, render},
    lifecycle::{Entry, Intent, evaluate},
};
use serde_json::json;
use std::collections::BTreeSet;

fn entry(name: &str) -> Entry {
    Entry {
        name: name.into(),
        number: None,
        approval_required: true,
        waiting_for_quota: false,
        versions: vec![
            [
                "package.json",
                "npm",
                "npm",
                "@scope/widget",
                "1.0.0",
                "1.2.0",
            ]
            .map(String::from),
        ],
    }
}

fn issue<'a>(base: &'a str, approvers: &'a BTreeSet<u64>) -> TrustedIssue<'a> {
    TrustedIssue {
        base,
        repository_id: 10,
        issue_number: 7,
        previous_revision: "rev-55",
        latest_revision: "rev-56",
        authorized_actors: approvers,
    }
}
fn edit<'a>(before: &'a str, after: &'a str) -> VerifiedEdit<'a> {
    VerifiedEdit {
        repository_id: 10,
        issue_number: 7,
        actor_id: 42,
        previous_revision: "rev-55",
        revision: "rev-56",
        before,
        after,
    }
}

#[test]
fn checkbox_is_bound_to_base_and_full_update_set() -> Result<(), String> {
    let base = "a".repeat(40);
    let mut state = json!({"base":base,"complete":true,"open":[],"policy":{"dependencyDashboard":true,"dependencyDashboardApproval":true},
        "desired":[{"name":"frontend","updates":[{"dep":{"file":"package.json","manager":"npm","datasource":"npm","name":"@scope/widget","current":"1.0.0"},"next":"1.2.0"}]}]});
    let report = evaluate(state.to_string().as_bytes())?;
    let dashboard = render(&base, report.dashboard_update.as_ref().unwrap())?;
    let before = dashboard.body();
    let after = before.replace("- [ ]", "- [x]");
    let actors = BTreeSet::from([42]);
    let approvals = dashboard.approvals(&issue(&base, &actors), &edit(before, &after))?;
    state["approvals"] = json!(approvals);
    assert_eq!(
        evaluate(state.to_string().as_bytes())?.decisions[0].action,
        Intent::Create
    );
    state["desired"][0]["updates"][0]["next"] = json!("2.0.0");
    assert_eq!(
        evaluate(state.to_string().as_bytes())?.decisions[0].action,
        Intent::RequestApproval
    );
    Ok(())
}

#[test]
fn only_checked_groups_approved_and_quota_is_read_only() -> Result<(), String> {
    let base = "b".repeat(64);
    let actors = BTreeSet::from([42]);
    let scope = issue(&base, &actors);
    let mut held = entry("quota");
    held.approval_required = false;
    held.waiting_for_quota = true;
    let dashboard = render(&base, &[entry("one"), held, entry("two")])?;
    let body = dashboard.body();
    assert_eq!(body.matches("- [ ]").count(), 2);
    assert!(body.contains("Waiting for quota"));
    let after = body.replacen("- [ ]", "- [X]", 1);
    let approved = dashboard.approvals(&scope, &edit(body, &after))?;
    assert_eq!(approved.len(), 1);
    assert_eq!(approved[0].group.name, "one");
    assert_eq!(
        dashboard
            .approvals(&scope, &edit(body, &after.replace("- [ ]", "- [x]")))?
            .len(),
        2
    );
    Ok(())
}

#[test]
fn rejects_changed_body_stale_revisions_or_wrong_identity() -> Result<(), String> {
    let base = "c".repeat(40);
    let actors = BTreeSet::from([42]);
    let scope = issue(&base, &actors);
    let dashboard = render(&base, &[entry("first")])?;
    let body = dashboard.body();
    let checked = body.replace("- [ ]", "- [x]");
    let e = edit(body, &checked);
    for event in [
        VerifiedEdit { actor_id: 999, ..e },
        VerifiedEdit {
            repository_id: 11,
            ..e
        },
        VerifiedEdit {
            issue_number: 8,
            ..e
        },
        VerifiedEdit {
            previous_revision: "rev-54",
            ..e
        },
        VerifiedEdit {
            revision: "rev-57",
            ..e
        },
        VerifiedEdit { before: "", ..e },
        VerifiedEdit { after: body, ..e },
    ] {
        assert!(dashboard.approvals(&scope, &event).is_err());
    }
    assert!(
        dashboard
            .approvals(&issue(&"d".repeat(40), &actors), &e)
            .is_err()
    );
    for changed in [
        checked.replace("1.2.0", "2.1.0"),
        checked.replace("first", "other"),
        checked.replace("[x]", "[!]"),
        format!("{checked}extra"),
        "a".repeat(60_001),
    ] {
        assert!(dashboard.approvals(&scope, &edit(body, &changed)).is_err());
    }
    Ok(())
}

#[test]
fn bounded_rendering_encodes_markdown_without_display_collisions() -> Result<(), String> {
    let base = "d".repeat(40);
    let dashboard = render(&base, &[entry("a` @actor <tag> & [ ]")])?;
    assert!(!dashboard.body().contains(['@', '<', '>', '&']));
    assert!(dashboard.body().contains("\\x60"));
    assert_ne!(
        render(&base, &[entry("\\x40")])?.body(),
        render(&base, &[entry("@")])?.body()
    );
    for bad in ["", " trailing", "line\nbreak", "name\u{202e}", "a\0b"] {
        assert!(render(&base, &[entry(bad)]).is_err());
    }
    assert!(render(&base, &[entry("one"), entry("one")]).is_err());
    assert!(render(&"0".repeat(40), &[entry("one")]).is_err());
    assert!(render(&base, &vec![entry("a"); 257]).is_err());
    assert!(render(&base, &[entry(&"a".repeat(4097))]).is_err());
    let mut oversized = entry("large");
    for i in 0..30 {
        let mut row = oversized.versions[0].clone();
        row[0] = format!("{i}{}", "f".repeat(2500));
        oversized.versions.push(row);
    }
    assert!(render(&base, &[oversized]).is_err());
    Ok(())
}
