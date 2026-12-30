use renovo::reconcile::{
    dashboard::{TrustedIssue, VerifiedEdit, render},
    lifecycle::{DashboardHold, Entry, Intent, evaluate},
};
use serde_json::json;
use std::collections::BTreeSet;

fn entry(name: &str) -> Entry {
    Entry {
        name: name.into(),
        number: None,
        approval_required: true,
        waiting_for_quota: false,
        hold: None,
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
        bot_id: 99,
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
    for bot_id in [0, 42] {
        assert!(
            dashboard
                .approvals(&TrustedIssue { bot_id, ..scope }, &e)
                .is_err()
        );
    }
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

#[cfg(target_os = "linux")]
mod persistent {
    use super::*;
    use renovo::reconcile::dashboard::store::{Error, Store, VerifiedApproval};
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        sync::Barrier,
    };

    fn private() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    #[test]
    fn retirement_is_intersection_even_after_reopen() -> Result<(), Error> {
        let base = "a".repeat(40);
        let actors = BTreeSet::from([42]);
        let scope = issue(&base, &actors);
        let board = render(&base, &[entry("alpha"), entry("beta"), entry("gamma")]).unwrap();
        let checked = board.body().replace("- [ ]", "- [x]");
        let event = edit(board.body(), &checked);
        let approvals = board.approvals(&scope, &event).unwrap();
        assert_eq!(approvals.len(), 3);
        let claims = |mask: u8| {
            approvals
                .iter()
                .enumerate()
                .map(|(i, approval)| VerifiedApproval {
                    actor_id: if mask & (1 << i) != 0 { 42 } else { 77 },
                    revision: event.revision,
                    approval,
                })
                .collect::<Vec<_>>()
        };
        let groups = |mask: u8| {
            approvals
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, a)| a.group.clone())
                .collect::<Vec<_>>()
        };
        for wanted in 0..8 {
            for verified in 0..8 {
                let dir = private();
                let store = Store::open(dir.path(), 10, 7)?;
                store.initialize("rev-55", &board)?;
                store.consume(&board, &scope, &event)?;
                assert!(store.retain_for_plan(&scope, None, &[])?.is_empty());
                let expected = groups(wanted & verified);
                for (plan, evidence) in [(wanted, verified), (7, 7)] {
                    let reopened = Store::open(dir.path(), 10, 7)?;
                    let active =
                        reopened.retain_for_plan(&scope, Some(&groups(plan)), &claims(evidence))?;
                    assert_eq!(
                        active.into_iter().map(|a| a.group).collect::<Vec<_>>(),
                        expected
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn supervisor_supplies_only_active_grants_to_the_executable() -> Result<(), Error> {
        let dir = private();
        let base = "b".repeat(64);
        let actors = BTreeSet::from([42]);
        let scope = issue(&base, &actors);
        let target: renovo::Group = serde_json::from_value(json!({
            "name": "tools", "updates": [{"dep": {"file": "package.json", "manager": "npm",
            "datasource": "npm", "name": "@scope/widget", "current": "1.0.0"}, "next": "1.2.0"}]
        }))
        .unwrap();
        let mut old = target.clone();
        old.updates[0].next = "1.1.0".into();
        let mut state = json!({
            "base": base, "complete": true, "desired": [target],
            "open": [{"number":3,"group":old,"head":"d".repeat(64),"manually_edited":false,"bot_owned":true}],
            "policy":{"dependencyDashboard":true,"dependencyDashboardApproval":true}
        });
        let mut row = entry("tools");
        row.number = Some(3);
        let dashboard = render(&base, &[row]).unwrap();
        assert_eq!(
            invoke("dashboard", &state)["proposal"]["body"],
            dashboard.body()
        );
        let store = Store::open(dir.path(), 10, 7)?;
        store.initialize("rev-55", &dashboard)?;
        let checked = dashboard.body().replace("- [ ]", "- [x]");
        let event = edit(dashboard.body(), &checked);
        store.consume(&dashboard, &scope, &event)?;

        // A synthetic trusted adapter rechecks the edit independently on
        // every scan. CLI output and the ledger alone cannot supply a grant.
        let scan = |request: &mut serde_json::Value,
                    groups: Option<&[renovo::Group]>|
         -> Result<_, Error> {
            let reopened = Store::open(dir.path(), 10, 7)?;
            let approved = dashboard.approvals(&scope, &event).unwrap();
            let claim = VerifiedApproval {
                actor_id: event.actor_id,
                revision: event.revision,
                approval: &approved[0],
            };
            request["approvals"] = json!(reopened.retain_for_plan(&scope, groups, &[claim])?);
            request["complete"] = json!(groups.is_some());
            request["desired"] = json!(groups.unwrap_or_default());
            Ok(invoke("lifecycle", request))
        };
        let current = Some(std::slice::from_ref(&target));
        let active = scan(&mut state, current)?;
        assert_eq!(active["decisions"][0]["action"], "update");
        state["dashboard"] = active["dashboard_update"].clone();
        let incomplete = scan(&mut state, None)?;
        assert_eq!(incomplete["decisions"][0]["action"], "hold_incomplete");
        assert!(incomplete["dashboard_update"].is_null());
        assert_eq!(
            scan(&mut state, current)?["decisions"][0]["action"],
            "update"
        );
        let removed = scan(&mut state, Some(&[]))?;
        assert_eq!(removed["decisions"][0]["action"], "close");
        assert_eq!(removed["dashboard_update"], json!([]));
        state["dashboard"] = removed["dashboard_update"].clone();
        assert!(store.recover(&dashboard, &scope, &checked)?.is_empty());
        assert_eq!(
            scan(&mut state, current)?["decisions"][0]["action"],
            "request_approval"
        );
        assert_eq!(
            invoke("dashboard", &state)["proposal"]["body"],
            dashboard.body()
        );
        state["open"] = json!([]);
        assert_eq!(
            scan(&mut state, current)?["decisions"][0]["action"],
            "request_approval"
        );
        Ok(())
    }

    #[test]
    fn withdrawals_survive_recovery_and_exact_group_return() -> Result<(), Error> {
        let dir = private();
        let base = "a".repeat(40);
        let actors = BTreeSet::from([42]);
        let scope = issue(&base, &actors);
        let mut tools = entry("tools");
        let mut extra = tools.versions[0].clone();
        extra[3] = "second".into();
        tools.versions.push(extra);
        let dashboard = render(&base, &[tools.clone(), entry("other")]).unwrap();
        let after = dashboard.body().replace("- [ ]", "- [x]");
        let store = Store::open(dir.path(), 10, 7)?;
        store.initialize("rev-55", &dashboard)?;
        let approved = store.consume(&dashboard, &scope, &edit(dashboard.body(), &after))?;
        let verified: Vec<_> = approved
            .iter()
            .map(|approval| VerifiedApproval {
                revision: "rev-56",
                actor_id: 42,
                approval,
            })
            .collect();
        let mut groups = [approved[0].group.clone(), approved[1].group.clone()];
        groups[0].updates.reverse();
        for bad in [
            TrustedIssue {
                repository_id: 11,
                ..scope
            },
            TrustedIssue {
                issue_number: 8,
                ..scope
            },
            TrustedIssue {
                latest_revision: "rev-55",
                ..scope
            },
        ] {
            assert_eq!(
                store.retain_for_plan(&bad, Some(&[]), &verified),
                Err(Error::Conflict)
            );
        }
        assert_eq!(
            store.retain_for_plan(&TrustedIssue { bot_id: 0, ..scope }, Some(&[]), &verified),
            Err(Error::Rejected)
        );
        assert!(store.retain_for_plan(&scope, None, &[])?.is_empty());
        assert_eq!(
            store.retain_for_plan(&scope, Some(&groups), &verified)?,
            approved
        );
        assert_eq!(
            store.retain_for_plan(&scope, Some(&groups[..1]), &verified)?,
            approved[..1]
        );
        let reopened = Store::open(dir.path(), 10, 7)?;
        assert_eq!(reopened.recover(&dashboard, &scope, &after)?, approved[..1]);
        assert_eq!(
            reopened.retain_for_plan(&scope, Some(&groups), &verified)?,
            approved[..1]
        );
        tools.approval_required = false;
        let refreshed = render(&base, &[tools]).unwrap();
        reopened.advance("rev-56", "rev-57", &refreshed)?;
        let refreshed_scope = TrustedIssue {
            latest_revision: "rev-57",
            ..scope
        };
        assert_eq!(
            store.retain_for_plan(&refreshed_scope, Some(&groups), &verified)?,
            approved[..1]
        );
        assert!(
            store
                .retain_for_plan(&refreshed_scope, Some(&[]), &verified)?
                .is_empty()
        );
        assert!(
            reopened
                .retain_for_plan(&refreshed_scope, Some(&groups), &verified)?
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn changed_evidence_retires_verified_approvals() -> Result<(), Error> {
        let base = "a".repeat(40);
        let actors = BTreeSet::from([42]);
        let scope = issue(&base, &actors);
        let dashboard = render(&base, &[entry("tools")]).unwrap();
        let after = dashboard.body().replace("- [ ]", "- [x]");
        for mismatch in [
            "revision",
            "actor",
            "base",
            "target",
            "omitted",
            "refresh",
            "revoked",
            "publisher",
        ] {
            let dir = private();
            let store = Store::open(dir.path(), 10, 7)?;
            store.initialize("rev-55", &dashboard)?;
            let approved = store.consume(&dashboard, &scope, &edit(dashboard.body(), &after))?;
            let mut claim = VerifiedApproval {
                revision: "rev-56",
                actor_id: 42,
                approval: &approved[0],
            };
            let mut group = approved[0].group.clone();
            let replacement = "b".repeat(40);
            let revoked = BTreeSet::new();
            let mut current = issue(&base, &actors);
            let mut expected = "rev-56";
            match mismatch {
                "revision" => claim.revision = "rev-55",
                "actor" => claim.actor_id = 45,
                "base" => current.base = &replacement,
                "revoked" => current.authorized_actors = &revoked,
                "publisher" => current.bot_id = 42,
                "target" => group.updates[0].next = "1.3.0".into(),
                "refresh" => {
                    store.advance("rev-56", "rev-57", &render(&base, &[]).unwrap())?;
                    expected = "rev-57";
                }
                _ => (),
            }
            current.latest_revision = expected;
            let verified = if mismatch == "omitted" {
                &[][..]
            } else {
                std::slice::from_ref(&claim)
            };
            assert!(
                store
                    .retain_for_plan(&current, Some(&[group]), verified)?
                    .is_empty(),
                "{mismatch}"
            );
            let original = VerifiedApproval {
                revision: "rev-56",
                actor_id: 42,
                approval: &approved[0],
            };
            assert!(
                store
                    .retain_for_plan(
                        &TrustedIssue {
                            latest_revision: expected,
                            ..scope
                        },
                        Some(std::slice::from_ref(&approved[0].group)),
                        &[original]
                    )?
                    .is_empty()
            );
        }
        Ok(())
    }

    #[test]
    fn withdrawn_checkboxes_and_legacy_inboxes_need_a_fresh_revision() -> Result<(), Error> {
        let dir = private();
        let base = "a".repeat(40);
        let actors = BTreeSet::from([42]);
        let mut scope = issue(&base, &actors);
        let dashboard = render(&base, &[entry("tools")]).unwrap();
        let after = dashboard.body().replace("- [ ]", "- [x]");
        let mut event = edit(dashboard.body(), &after);
        let store = Store::open(dir.path(), 10, 7)?;
        store.initialize("rev-55", &dashboard)?;
        store.retain_for_plan(
            &TrustedIssue {
                latest_revision: "rev-55",
                ..scope
            },
            Some(&[]),
            &[],
        )?;
        assert_eq!(
            store.consume(&dashboard, &scope, &event),
            Err(Error::Conflict)
        );
        store.advance("rev-55", "rev-57", &dashboard)?;
        scope.previous_revision = "rev-57";
        scope.latest_revision = "rev-58";
        event.previous_revision = "rev-57";
        event.revision = "rev-58";
        store.consume(&dashboard, &scope, &event)?;
        let path = dir.path().join("dashboard-v1.json");
        let mut legacy: serde_json::Value = serde_json::from_slice(&fs::read(&path)?).unwrap();
        legacy.as_object_mut().unwrap().remove("scope");
        fs::write(&path, serde_json::to_vec(&legacy).unwrap())?;
        assert_eq!(store.checkpoint()?.revision, "rev-58");
        assert_eq!(
            store.recover(&dashboard, &scope, &after),
            Err(Error::Conflict)
        );
        assert_eq!(
            store.retain_for_plan(&scope, Some(&[]), &[]),
            Err(Error::Conflict)
        );
        store.advance("rev-58", "rev-59", &dashboard)?;
        assert!(store.advance("rev-59", "rev-55", &dashboard).is_err());
        Ok(())
    }

    #[test]
    fn consume_once_then_recover_and_acknowledge() -> Result<(), Error> {
        let dir = private();
        let store = Store::open(dir.path(), 10, 7)?;
        let base = "c".repeat(40);
        let dashboard = render(&base, &[entry("tools")]).unwrap();
        let before = dashboard.body();
        let after = before.replace("- [ ]", "- [x]");
        let actors = BTreeSet::from([42]);
        let scope = issue(&base, &actors);
        let event = edit(before, &after);
        assert!(store.checkpoint().is_err());
        store.initialize("rev-55", &dashboard)?;
        assert_eq!(store.initialize("rev-55", &dashboard), Err(Error::Conflict));
        let approvals = store.consume(&dashboard, &scope, &event)?;
        assert_eq!(
            store.consume(&dashboard, &scope, &event),
            Err(Error::Conflict)
        );
        let reopened = Store::open(dir.path(), 10, 7)?;
        let checkpoint = reopened.checkpoint()?;
        assert_eq!(
            checkpoint.pending_previous_revision.as_deref(),
            Some("rev-55")
        );
        assert_eq!(checkpoint.revision, "rev-56");
        assert_eq!(reopened.recover(&dashboard, &scope, &after)?, approvals);
        assert!(reopened.recover(&dashboard, &scope, before).is_err());
        assert!(
            reopened
                .recover(&dashboard, &issue(&base, &BTreeSet::new()), &after)
                .is_err()
        );
        assert_eq!(
            reopened.advance("rev-55", "rev-57", &dashboard),
            Err(Error::Conflict)
        );
        reopened.advance("rev-56", "rev-57", &dashboard)?;
        assert!(reopened.recover(&dashboard, &scope, &after).is_err());
        assert!(store.consume(&dashboard, &scope, &event).is_err());
        assert!(store.advance("rev-57", "rev-55", &dashboard).is_err());
        assert_eq!(store.checkpoint()?.revision, "rev-57");
        Ok(())
    }

    #[test]
    fn two_independent_consumers_have_one_winner() -> Result<(), Error> {
        let dir = private();
        let base = "c".repeat(40);
        let dashboard = render(&base, &[entry("tools")]).unwrap();
        let after = dashboard.body().replace("- [ ]", "- [x]");
        let actors = BTreeSet::from([42]);
        let gate = Barrier::new(2);
        Store::open(dir.path(), 10, 7)?.initialize("rev-55", &dashboard)?;
        let consume = || {
            let store = Store::open(dir.path(), 10, 7).unwrap();
            gate.wait();
            store.consume(
                &dashboard,
                &issue(&base, &actors),
                &edit(dashboard.body(), &after),
            )
        };
        let results = std::thread::scope(|s| {
            let first = s.spawn(consume);
            let second = s.spawn(consume);
            [first.join().unwrap(), second.join().unwrap()]
        });
        assert_eq!(results.iter().filter(|v| v.is_ok()).count(), 1);
        assert_eq!(
            results
                .iter()
                .filter(|v| matches!(v, Err(Error::Conflict)))
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn invalid_edit_or_unrelated_dashboard_cannot_consume_revision() -> Result<(), Error> {
        let dir = private();
        let base = "c".repeat(40);
        let dashboard = render(&base, &[entry("tools")]).unwrap();
        let other = render(&base, &[entry("other")]).unwrap();
        let store = Store::open(dir.path(), 10, 7)?;
        store.initialize("rev-55", &dashboard)?;
        let actors = BTreeSet::from([42]);
        for (d, actor) in [(&dashboard, 77), (&other, 42)] {
            let after = d.body().replace("- [ ]", "- [x]");
            let event = VerifiedEdit {
                actor_id: actor,
                ..edit(d.body(), &after)
            };
            assert!(store.consume(d, &issue(&base, &actors), &event).is_err());
        }
        assert!(Store::open(dir.path(), 11, 7)?.checkpoint().is_err());
        assert!(Store::open(dir.path(), 10, 8)?.checkpoint().is_err());
        assert_eq!(store.checkpoint()?.revision, "rev-55");
        Ok(())
    }

    #[test]
    fn permissions_links_and_corruption_fail_closed() -> Result<(), Error> {
        let dir = private();
        let store = Store::open(dir.path(), 10, 7)?;
        let dashboard = render(&"c".repeat(40), &[entry("tools")]).unwrap();
        store.initialize("rev-55", &dashboard)?;
        let file = dir.path().join("dashboard-v1.json");
        assert_eq!(fs::metadata(&file)?.permissions().mode() & 0o777, 0o600);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644))?;
        assert_eq!(store.checkpoint(), Err(Error::InvalidState));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
        let link = dir.path().join("other");
        fs::hard_link(&file, &link)?;
        assert!(store.checkpoint().is_err());
        fs::remove_file(&file)?;
        symlink(&link, &file)?;
        assert!(store.checkpoint().is_err());
        fs::remove_file(&file)?;
        fs::rename(link, &file)?;
        fs::write(&file, b"{")?;
        assert!(store.checkpoint().is_err());
        assert!(store.initialize("rev-55", &dashboard).is_err());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755))?;
        assert!(Store::open(dir.path(), 10, 7).is_err());
        Ok(())
    }
}

fn invoke(command: &str, state: &serde_json::Value) -> serde_json::Value {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg(command)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(state).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
}

#[test]
fn cli_proposes_only_complete_dashboard_changes() {
    use sha2::{Digest, Sha256};
    let mut state = json!({"base":"a".repeat(40),"complete":false,"open":[],"desired":[
        {"name":"@team","updates":[{"dep":{"file":"package.json","manager":"npm","datasource":"npm",
        "name":"@scope/demo","current":"1.0.0"},"next":"1.1.0"}]}],
        "policy":{"dependencyDashboard":true,"dependencyDashboardApproval":true}});
    assert!(invoke("dashboard", &state)["proposal"].is_null());
    state["complete"] = true.into();
    let response = invoke("dashboard", &state);
    assert_eq!(response["expected_base"], state["base"]);
    let body = response["proposal"]["body"].as_str().unwrap();
    assert!(body.contains("- [ ]") && !body.contains('@'));
    assert_eq!(
        response["proposal"]["sha256"],
        format!("{:x}", Sha256::digest(body.as_bytes()))
    );
    state["dashboard"] = serde_json::json!(
        evaluate(&serde_json::to_vec(&state).unwrap())
            .unwrap()
            .dashboard_update
    );
    assert!(invoke("dashboard", &state)["proposal"].is_null());
}

#[test]
fn cli_refreshes_ownership_holds_without_changing_the_update_group() {
    let group = json!({"name":"tools","updates":[{"dep":{"file":"package.json",
        "manager":"npm","datasource":"npm","name":"demo","current":"1.0.0"},"next":"1.1.0"}]});
    let mut state = json!({"base":"a".repeat(40),"complete":true,"desired":[group],
        "open":[{"number":17,"head":"b".repeat(40),"group":group,"bot_owned":true,"manually_edited":false}],
        "policy":{"dependencyDashboard":true,"dependencyDashboardApproval":true}});
    let legacy = invoke("lifecycle", &state)["dashboard_update"].clone();
    assert!(legacy[0].get("hold").is_none());
    state["dashboard"] = legacy.clone();
    assert!(invoke("dashboard", &state)["proposal"].is_null());

    for (owned, edited, hold, marker) in [
        (false, false, "foreign", "Held for foreign PR `#17`"),
        (true, true, "manual", "Held for manual edits on PR #17"),
    ] {
        state["open"][0]["bot_owned"] = owned.into();
        state["open"][0]["manually_edited"] = edited.into();
        let report = invoke("lifecycle", &state);
        assert_eq!(report["decisions"][0]["action"], format!("hold_{hold}"));
        let row = &report["dashboard_update"][0];
        assert_eq!(row["hold"], hold);
        assert_eq!(row["number"], 17);
        assert_eq!(row["approval_required"], false);
        assert_eq!(row["waiting_for_quota"], false);
        let response = invoke("dashboard", &state);
        let body = response["proposal"]["body"].as_str().unwrap();
        assert!(body.contains(marker) && !body.contains("- [ ]"));
        state["dashboard"] = report["dashboard_update"].clone();
        assert!(invoke("dashboard", &state)["proposal"].is_null());
    }
    state["open"][0]["manually_edited"] = false.into();
    state["complete"] = false.into();
    assert!(invoke("dashboard", &state)["proposal"].is_null());
    state["complete"] = true.into();
    assert_eq!(invoke("lifecycle", &state)["dashboard_update"], legacy);
    let response = invoke("dashboard", &state);
    assert!(
        response["proposal"]["body"]
            .as_str()
            .unwrap()
            .contains(" · PR #17")
    );

    for (field, value) in [("merged", json!(true)), ("state", json!("closed"))] {
        let mut invalid = state.clone();
        invalid["open"][0][field] = value;
        assert!(evaluate(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }
}

#[test]
fn ownership_holds_require_an_existing_pr_and_cannot_offer_approval_or_quota() {
    let base = "c".repeat(40);
    for hold in [DashboardHold::Manual, DashboardHold::Foreign] {
        for (number, approval_required, waiting_for_quota) in [
            (None, false, false),
            (Some(17), true, false),
            (Some(17), false, true),
        ] {
            let row = Entry {
                number,
                approval_required,
                waiting_for_quota,
                hold: Some(hold),
                ..entry("sample")
            };
            assert!(render(&base, &[row]).is_err());
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn github_edit_joins_two_observations_before_consuming_the_revision() {
    use renovo::reconcile::dashboard::{
        github::Binding,
        store::{Error, Store},
    };
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let store = Store::open(&root.path().canonicalize().unwrap(), 10, 7).unwrap();
    let actors = BTreeSet::from([42]);
    let base = "b".repeat(40);
    let trusted = issue(&base, &actors);
    let dashboard = render(&base, &[entry("frontend")]).unwrap();
    store
        .initialize(trusted.previous_revision, &dashboard)
        .unwrap();
    let binding = Binding {
        installation_id: 17,
        issue_id: 90,
    };
    let before = dashboard.body();
    let after = before.replace("- [ ]", "- [x]");
    let fresh = json!({"id":90,"number":7,"state":"open","body":after,"user":{"id":99}});
    let hook = json!({"action":"edited","repository":{"id":10,"archived":false},
        "installation":{"id":17},"sender":{"id":42,"type":"User"},
        "changes":{"body":{"from":before}},"issue":fresh});
    let consume = |a: &str, b: &str| {
        binding.consume_edit(&store, &dashboard, &trusted, a.as_bytes(), b.as_bytes())
    };
    let event = hook.to_string();
    let read = fresh.to_string();
    for (path, value) in [
        ("/action", json!("opened")),
        ("/installation/id", json!(0)),
        ("/repository/id", json!(11)),
        ("/repository/archived", json!(true)),
        ("/sender/type", json!("Bot")),
        ("/sender/id", json!(41)),
        ("/changes/body/from", json!("stale")),
        (
            "/changes",
            json!({"body":{"from":before},"title":{"from":"old"}}),
        ),
    ] {
        let mut changed = hook.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert_eq!(consume(&changed.to_string(), &read), Err(Error::Rejected));
    }
    for (key, value) in [
        ("id", json!(91)),
        ("number", json!(8)),
        ("state", json!("closed")),
        ("user", json!({"id":42})),
        ("body", json!(before)),
        ("pull_request", json!(null)),
    ] {
        let mut changed = fresh.clone();
        changed[key] = value;
        assert_eq!(consume(&event, &changed.to_string()), Err(Error::Rejected));
        let mut delivery = hook.clone();
        delivery["issue"] = changed;
        assert_eq!(consume(&delivery.to_string(), &read), Err(Error::Rejected));
    }
    for raw in [
        event.replacen('{', r#"{"\u0061ction":"edited","#, 1),
        format!("{event}[]"),
        " ".repeat(1024 * 1024 + 1),
    ] {
        assert_eq!(consume(&raw, &read), Err(Error::Rejected));
    }
    assert_eq!(
        consume(&event, &read.replacen('{', r#"{"id":90,"#, 1)),
        Err(Error::Rejected)
    );
    let approved = consume(&event, &read).unwrap();
    assert_eq!(approved.len(), 1);
    assert_eq!(approved[0].group.name, "frontend");
    assert_eq!(consume(&event, &read), Err(Error::Conflict));
    let reopened = Store::open(&root.path().canonicalize().unwrap(), 10, 7).unwrap();
    let repo = hook["repository"].to_string();
    let recover = |scope: &TrustedIssue<'_>, installation, repository: &str, body: &str| {
        binding.recover_edit(
            &reopened,
            &dashboard,
            scope,
            installation,
            repository.as_bytes(),
            body.as_bytes(),
        )
    };
    assert_eq!(recover(&trusted, 18, &repo, &read), Err(Error::Rejected));
    for bad in [
        r#"{"id":10}"#,
        r#"{"id":10,"archived":true}"#,
        r#"{"id":11,"archived":false}"#,
        r#"{"id":10,"archived":true,"archived":false}"#,
    ] {
        assert_eq!(recover(&trusted, 17, bad, &read), Err(Error::Rejected));
    }
    assert_eq!(
        recover(&trusted, 17, &repo, &read.replace("open", "closed")),
        Err(Error::Rejected)
    );
    assert_eq!(
        recover(&trusted, 17, &repo, &read.replace("[x]", "[ ]")),
        Err(Error::Conflict)
    );
    assert_eq!(
        recover(&issue(&base, &BTreeSet::from([41])), 17, &repo, &read),
        Err(Error::Rejected)
    );
    assert_eq!(recover(&trusted, 17, &repo, &read).unwrap(), approved);
    assert_eq!(
        store.recover(&dashboard, &trusted, &after).unwrap(),
        approved
    );
}

#[cfg(target_os = "linux")]
#[test]
fn ambiguous_dashboard_history_cannot_authorize_a_transition() {
    use renovo::reconcile::dashboard::store::{Error, Store};
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = tempfile::tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let store = Store::open(&root.path().canonicalize().unwrap(), 10, 7).unwrap();
    let dashboard = render(&"b".repeat(40), &[entry("frontend")]).unwrap();
    store.initialize("rev-55", &dashboard).unwrap();
    let path = root.path().join("dashboard-v1.json");
    let original = fs::read_to_string(&path).unwrap();
    let record: serde_json::Value = serde_json::from_str(&original).unwrap();
    let fingerprint = &record["scope"]["editable"][0];
    let mut repeated = record.clone();
    repeated["scope"]["editable"] = json!([fingerprint, fingerprint]);
    let positional = [
        "schema",
        "repository_id",
        "issue_number",
        "base",
        "canonical",
        "current",
        "seen",
        "pending",
        "scope",
    ]
    .map(|key| &record[key]);
    for bad in [
        repeated.to_string(),
        original.replace(r#"["rev-55"]"#, r#"["rev-55","rev-\u00355"]"#),
        serde_json::to_string(&positional).unwrap(),
    ] {
        fs::write(&path, &bad).unwrap();
        assert_eq!(store.checkpoint(), Err(Error::InvalidState));
        assert_eq!(
            store.advance("rev-55", "rev-56", &dashboard),
            Err(Error::InvalidState)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }
    fs::write(path, original).unwrap();
    store.advance("rev-55", "rev-56", &dashboard).unwrap();
    assert_eq!(store.checkpoint().unwrap().revision, "rev-56");
}
