//! Finite source branch collision precedence and ready/pending membership.
//! Indices identify reviewed members, not SCM operations or permissions.
#[derive(Clone, Copy, Debug)]
pub(super) struct Member<'a> {
    pub(super) file: &'a str,
    pub(super) dep_type: &'a str,
    pub(super) name: &'a str,
    pub(super) current: &'a str,
    pub(super) value: &'a str,
    pub(super) kind: &'a str,
    pub(super) group: Option<&'a str>,
    pub(super) slug: Option<&'a str>,
    pub(super) pending: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DropReason {
    FirstDeclarationValueCollision,
    PendingMemberInReadyBranch,
    UnsupportedIdentityCollision,
}
impl DropReason {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::FirstDeclarationValueCollision => "first_declaration_value_collision",
            Self::PendingMemberInReadyBranch => "pending_member_in_ready_branch",
            Self::UnsupportedIdentityCollision => "held_unsupported_identity_collision",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Drop {
    pub(super) winner: Option<usize>,
    pub(super) discard: usize,
    pub(super) reason: DropReason,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Review {
    pub(super) retained: Vec<usize>,
    pub(super) dropped: Vec<Drop>,
    pub(super) complete: bool,
}
/// Source-ready branches omit pending members, but all-pending retain all.
pub(super) fn retain_pending_member(all_pending: bool, member_pending: bool) -> bool {
    all_pending || !member_pending
}
/// The caller already bound a single source branch name. First occurrence
/// of the exact original dev pin wins a later differing patch/minor in
/// the same declaration/group. Unknown collision modes are visibly held.
pub(super) fn review(members: &[Member<'_>]) -> Review {
    let mut seen = std::collections::BTreeMap::new();
    let mut kept: Vec<usize> = Vec::new();
    let mut dropped = Vec::new();
    let mut complete = !members.is_empty();
    for (index, member) in members.iter().enumerate() {
        let key = (member.file, member.name, member.current);
        if let Some(previous) = seen.get(&key).copied() {
            let first: &Member<'_> = &members[previous];
            let supported = first.value != member.value
                && first.kind == "pin"
                && matches!(member.kind, "patch" | "minor")
                && first.dep_type == "devDependencies"
                && member.dep_type == first.dep_type
                && first.group.is_some()
                && first.group == member.group
                && first.slug.is_some()
                && first.slug == member.slug;
            if supported {
                dropped.push(Drop {
                    winner: Some(previous),
                    discard: index,
                    reason: DropReason::FirstDeclarationValueCollision,
                });
                continue;
            }
            complete = false;
            dropped.push(Drop {
                winner: Some(previous),
                discard: index,
                reason: DropReason::UnsupportedIdentityCollision,
            });
            continue;
        }
        seen.insert(key, index);
        kept.push(index);
    }
    if kept.len() > 1 {
        let first = &members[kept[0]];
        if first.group.is_none()
            || first.slug.is_none()
            || kept
                .iter()
                .any(|i| members[*i].group != first.group || members[*i].slug != first.slug)
        {
            complete = false;
        }
    }
    let all_pending = kept.iter().all(|i| members[*i].pending);
    kept.retain(|&index| {
        let retain = retain_pending_member(all_pending, members[index].pending);
        if !retain {
            dropped.push(Drop {
                winner: None,
                discard: index,
                reason: DropReason::PendingMemberInReadyBranch,
            });
        }
        retain
    });
    // Source reverses the surviving pre-branchify sequence then performs a
    // stable name sort (all original npm members have no file offset).
    kept.reverse();
    kept.sort_by(|a, b| members[*a].name.cmp(members[*b].name));
    Review {
        retained: kept,
        dropped,
        complete,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn m<'a>(name: &'a str, kind: &'static str, value: &'static str, pending: bool) -> Member<'a> {
        Member {
            file: "package.json",
            dep_type: "devDependencies",
            name,
            current: "^1.0.0",
            value,
            kind,
            group: Some("g"),
            slug: Some("g"),
            pending,
        }
    }
    #[test]
    fn first_pin_collision_precedes_ready_pruning_and_name_order() {
        let members = [
            m("b", "pin", "1.0.0", false),
            m("b", "minor", "^1.1.0", false),
            m("a", "patch", "^1.0.1", true),
            m("c", "minor", "^1.1.0", false),
        ];
        let r = review(&members);
        assert_eq!(r.retained, [0, 3]);
        assert_eq!(
            r.dropped,
            [
                Drop {
                    winner: Some(0),
                    discard: 1,
                    reason: DropReason::FirstDeclarationValueCollision
                },
                Drop {
                    winner: None,
                    discard: 2,
                    reason: DropReason::PendingMemberInReadyBranch
                }
            ]
        );
        assert!(r.complete);
        let members = [
            m("b", "minor", "^1.1.0", true),
            m("a", "patch", "^1.0.1", true),
        ];
        let r = review(&members);
        assert_eq!(r.retained, [1, 0]);
        assert!(r.complete);
        assert!(r.dropped.is_empty());
        let members = [
            m("a", "patch", "^1.0.1", false),
            m("a", "minor", "^1.1.0", false),
        ];
        let r = review(&members);
        assert!(!r.complete);
        assert_eq!(
            r.dropped[0].reason,
            DropReason::UnsupportedIdentityCollision
        );
        let mut members = [
            m("a", "patch", "^1.0.1", false),
            m("b", "minor", "^1.1.0", false),
        ];
        members[1].slug = Some("other");
        assert!(!review(&members).complete);
    }
}
