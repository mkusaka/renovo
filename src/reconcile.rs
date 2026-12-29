//! Pure reconciliation for one repository and one base branch at a time.
//! Ownership and manual-change detection must come from the trusted SCM reader.
//! Group names are stable keys, not display titles inferred from human PRs.
pub mod dashboard;
pub mod lifecycle;
use crate::{Group, Update};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullRequest {
    pub number: u64,
    pub group: Group,
    pub bot_owned: bool,
    pub manually_edited: bool,
    pub head: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Create,
    Update,
    Close,
    Unchanged,
    HoldIncomplete,
    HoldManual,
    HoldForeign,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub group: String,
    pub number: Option<u64>,
    pub expected_head: Option<String>,
    pub action: Action,
}

fn key(u: &Update) -> [&str; 6] {
    [
        &u.dep.file,
        &u.dep.manager,
        &u.dep.datasource,
        &u.dep.name,
        &u.dep.current,
        &u.next,
    ]
}

fn same_updates(left: &Group, right: &Group) -> bool {
    fn sorted(g: &Group) -> Vec<[&str; 6]> {
        let mut updates: Vec<_> = g.updates.iter().map(key).collect();
        updates.sort_unstable();
        updates
    }
    left.updates.len() == right.updates.len() && sorted(left) == sorted(right)
}

/// The caller must mark the snapshot incomplete on any missing lookup,
/// configuration error, incomplete PR pagination or failed group execution.
/// The returned head is a precondition for any future update or close.
pub fn reconcile(
    desired: &[Group],
    open: &[PullRequest],
    complete: bool,
) -> Result<Vec<Decision>, String> {
    let mut groups = BTreeMap::<&str, (Option<&Group>, Option<&PullRequest>)>::new();
    let mut numbers = BTreeSet::new();
    for group in desired {
        if group.name.trim().is_empty()
            || group.updates.is_empty()
            || groups
                .entry(&group.name)
                .or_default()
                .0
                .replace(group)
                .is_some()
        {
            return Err("invalid or ambiguous desired group".into());
        }
    }
    for pr in open {
        if pr.group.name.trim().is_empty()
            || pr.number == 0
            || pr.head.trim().is_empty()
            || !numbers.insert(pr.number)
            || groups
                .entry(&pr.group.name)
                .or_default()
                .1
                .replace(pr)
                .is_some()
        {
            return Err("invalid or ambiguous pull request snapshot".into());
        }
    }
    Ok(groups
        .into_iter()
        .map(|(group, (wanted, existing))| {
            let action = match (wanted, existing) {
                _ if !complete => Action::HoldIncomplete,
                (_, Some(pr)) if !pr.bot_owned => Action::HoldForeign,
                (_, Some(pr)) if pr.manually_edited => Action::HoldManual,
                (Some(target), Some(pr)) if same_updates(target, &pr.group) => Action::Unchanged,
                (Some(_), Some(_)) => Action::Update,
                (None, Some(_)) => Action::Close,
                (Some(_), None) => Action::Create,
                (None, None) => Action::HoldIncomplete,
            };
            Decision {
                group: group.to_owned(),
                number: existing.map(|pr| pr.number),
                expected_head: existing.map(|pr| pr.head.clone()),
                action,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dependency;

    fn group(name: &str) -> Group {
        Group {
            name: name.into(),
            updates: ["a", "b"]
                .into_iter()
                .map(|package| Update {
                    dep: Dependency {
                        manager: "npm".into(),
                        datasource: "npm".into(),
                        name: package.into(),
                        current: "1.0.0".into(),
                        file: "package.json".into(),
                    },
                    next: "1.1.0".into(),
                })
                .collect(),
        }
    }

    fn pr(name: &str, number: u64) -> PullRequest {
        PullRequest {
            number,
            group: group(name),
            bot_owned: true,
            manually_edited: false,
            head: "a".repeat(40),
        }
    }

    #[test]
    fn lifecycle_converges_and_is_order_independent() -> Result<(), String> {
        let mut desired = [group("new"), group("kept")];
        let mut open = [pr("stale", 1), pr("kept", 2)];
        open[1].group.updates[0].next = "1.0.1".into();
        let first = reconcile(&desired, &open, true)?;
        assert_eq!(first[0].action, Action::Update);
        assert_eq!(first[0].expected_head.as_ref(), Some(&open[1].head));
        assert_eq!(first[1].action, Action::Create);
        assert_eq!(first[2].action, Action::Close);
        desired.reverse();
        open.reverse();
        assert_eq!(first, reconcile(&desired, &open, true)?);
        let mut converged = [pr("kept", 2), pr("new", 3)];
        converged[0].group.updates.reverse();
        assert!(
            reconcile(&desired, &converged, true)?
                .iter()
                .all(|d| d.action == Action::Unchanged)
        );
        Ok(())
    }

    #[test]
    fn incomplete_or_manual_work_never_authorizes_mutation() -> Result<(), String> {
        let mut open = [pr("foreign", 1), pr("manual", 2)];
        open[0].bot_owned = false;
        open[1].manually_edited = true;
        let decisions = reconcile(&[], &open, true)?;
        assert_eq!(decisions[0].action, Action::HoldForeign);
        assert_eq!(decisions[1].action, Action::HoldManual);
        assert!(
            reconcile(&[group("new")], &open, false)?
                .iter()
                .all(|d| d.action == Action::HoldIncomplete)
        );
        Ok(())
    }

    #[test]
    fn ambiguous_input_aborts_all_decisions() {
        assert!(reconcile(&[group("a"), group("a")], &[], true).is_err());
        assert!(reconcile(&[], &[pr("a", 1), pr("a", 2)], true).is_err());
        assert!(reconcile(&[], &[pr("a", 1), pr("b", 1)], true).is_err());
    }
}
