//! Exact finite source member shape, with no grant/operation fields.
use super::super::groups;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub(in crate::planner::operations::composite) struct Member {
    pub manager: &'static str,
    pub file: String,
    pub dep_type: Option<String>,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub bucket: Option<&'static str>,
    pub current_value: Option<String>,
    pub current_version: Option<String>,
    pub current_digest: Option<String>,
    pub release: Option<String>,
    pub value: Option<String>,
    pub digest: Option<String>,
    pub pending: bool,
    pub pending_versions: Vec<String>,
    pub lockfile_update: bool,
    pub source_is_bump: bool,
    pub source_branch_name: String,
    pub source_group_name: Option<String>,
    pub source_group_slug: Option<String>,
    pub source_file_replace_position: Option<usize>,
    pub source_automerge: bool,
    pub source_platform_automerge: bool,
    pub source_automerge_type: groups::MergeType,
    pub source_minimum_group_size: usize,
}
#[derive(Debug, Serialize)]
pub(in crate::planner::operations::composite) struct Stage {
    pub lane: &'static str,
    pub complete: bool,
    pub flattened: Vec<Member>,
}

#[derive(Debug, Serialize)]
pub(super) struct Branch {
    pub name: String,
    pub group: Option<String>,
    pub slug: Option<String>,
    pub auto: bool,
    pub platform: bool,
    pub mode: groups::MergeType,
    pub minimum_group_size: usize,
    pub pending: bool,
    pub member_indices: Vec<usize>,
    pub node_runtime_constraint: Option<String>,
    pub finite_membership_complete: bool,
    pub merge_authorized: bool,
    pub executable: bool,
}
#[derive(Debug, Serialize)]
pub(super) struct Drop {
    pub branch: String,
    pub reason: &'static str,
    pub winner_index: Option<usize>,
    pub discard_index: usize,
}

/// Run one finite whole-source membership pass. Cross-lane collisions
/// are visible holds, never considered a supported merge.
pub(super) fn branches(rows: &[(Member, &'static str)]) -> (Vec<Branch>, Vec<Drop>, bool) {
    use std::collections::BTreeMap;
    let mut positions = BTreeMap::new();
    let mut names = Vec::<(String, Vec<usize>)>::new();
    for (index, (member, _)) in rows.iter().enumerate() {
        let branch = member.source_branch_name.clone();
        let position = *positions.entry(branch.clone()).or_insert_with(|| {
            names.push((branch, vec![]));
            names.len() - 1
        });
        names[position].1.push(index);
    }
    let mut branches = vec![];
    let mut drops = vec![];
    let mut complete = true;
    for (name, indices) in names {
        let mut finite = true;
        let first_lane = rows[indices[0]].1;
        let mut first_identity = BTreeMap::new();
        let mut kept = vec![];
        for index in indices {
            let (member, lane) = &rows[index];
            finite &= *lane == first_lane;
            let identity = (
                member.file.as_str(),
                member.name.as_deref(),
                member.current_value.as_deref(),
            );
            if let Some(&winner) = first_identity.get(&identity) {
                let (earlier, earlier_lane): &(Member, &'static str) = &rows[winner];
                let same_group = earlier.source_group_name.is_some()
                    && earlier.source_group_name == member.source_group_name
                    && earlier.source_group_slug.is_some()
                    && earlier.source_group_slug == member.source_group_slug;
                let supported = *lane == *earlier_lane
                    && same_group
                    && earlier.dep_type == member.dep_type
                    && ((*lane == "ordinary"
                        && earlier.kind == "pin"
                        && earlier.dep_type.as_deref() == Some("devDependencies")
                        && matches!(member.kind, "patch" | "minor")
                        && earlier.value != member.value)
                        || (*lane == "actions"
                            && matches!(earlier.kind, "patch" | "minor")
                            && member.kind == "digest"
                            && earlier.digest != member.digest));
                finite &= supported;
                drops.push(Drop {
                    branch: name.clone(),
                    reason: if supported {
                        "first_declaration_value_collision"
                    } else {
                        "held_unsupported_identity_collision"
                    },
                    winner_index: Some(winner),
                    discard_index: index,
                });
            } else {
                first_identity.insert(identity, index);
                kept.push(index);
            }
        }
        if kept.len() > 1 {
            let first = &rows[kept[0]].0;
            finite &= first.source_group_name.is_some()
                && first.source_group_slug.is_some()
                && kept.iter().all(|&i| {
                    rows[i].0.source_group_name == first.source_group_name
                        && rows[i].0.source_group_slug == first.source_group_slug
                });
        }
        let pending = kept.iter().all(|&i| rows[i].0.pending);
        kept.retain(|&i| {
            let retain = pending || !rows[i].0.pending;
            if !retain {
                drops.push(Drop {
                    branch: name.clone(),
                    reason: "pending_member_in_ready_branch",
                    winner_index: None,
                    discard_index: i,
                });
            }
            retain
        });
        kept.reverse();
        kept.sort_by(|&a, &b| rows[a].0.name.cmp(&rows[b].0.name));
        let first = &rows[kept[0]].0;
        finite &= kept
            .iter()
            .all(|&i| rows[i].0.source_file_replace_position.is_none());
        let auto = kept.iter().all(|&i| rows[i].0.source_automerge);
        complete &= finite;
        branches.push(Branch {
            name,
            group: if kept.len() > 1 {
                first.source_group_name.clone()
            } else {
                None
            },
            slug: first.source_group_slug.clone(),
            auto,
            platform: first.source_platform_automerge,
            mode: first.source_automerge_type,
            minimum_group_size: first.source_minimum_group_size,
            pending,
            node_runtime_constraint: if finite
                && kept.len() == 1
                && first.dep_type.as_deref() == Some("engines")
                && first.name.as_deref() == Some("node")
            {
                first.value.clone()
            } else {
                None
            },
            member_indices: kept,
            finite_membership_complete: finite,
            merge_authorized: false,
            executable: false,
        });
    }
    (branches, drops, complete)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn member(name: &str, kind: &'static str, value: &str, pending: bool) -> Member {
        Member {
            manager: "npm",
            file: "package.json".into(),
            dep_type: Some("devDependencies".into()),
            name: Some(name.into()),
            kind,
            bucket: None,
            current_value: Some("^1.0.0".into()),
            current_version: Some("1.0.0".into()),
            current_digest: None,
            release: Some(value.into()),
            value: Some(value.into()),
            digest: None,
            pending,
            pending_versions: vec![],
            lockfile_update: false,
            source_is_bump: false,
            source_branch_name: "renovate/test".into(),
            source_group_name: Some("test".into()),
            source_group_slug: Some("test".into()),
            source_file_replace_position: None,
            source_automerge: true,
            source_platform_automerge: false,
            source_automerge_type: groups::MergeType::Pr,
            source_minimum_group_size: 1,
        }
    }
    #[test]
    fn original_pin_collision_and_pending_pruning_keep_source_order() {
        let rows = vec![
            (member("z", "pin", "1.0.0", false), "ordinary"),
            (member("z", "minor", "^1.1.0", false), "ordinary"),
            (member("b", "patch", "^1.0.1", true), "ordinary"),
            (member("a", "patch", "^1.0.1", false), "ordinary"),
        ];
        let (branches, drops, complete) = branches(&rows);
        assert!(complete);
        assert_eq!(branches[0].member_indices, [3, 0]);
        assert_eq!(
            drops
                .iter()
                .map(|d| (d.reason, d.winner_index, d.discard_index))
                .collect::<Vec<_>>(),
            [
                ("first_declaration_value_collision", Some(0), 1),
                ("pending_member_in_ready_branch", None, 2)
            ]
        );
        assert!(!branches[0].merge_authorized);
        assert!(!branches[0].executable);
    }
    #[test]
    fn unknown_cross_lane_collision_cannot_produce_complete_branch() {
        let rows = vec![
            (member("a", "minor", "^1.1.0", false), "ordinary"),
            (member("b", "patch", "^1.0.1", false), "peer_engine"),
        ];
        let (branches, _, complete) = branches(&rows);
        assert!(!complete);
        assert!(
            branches
                .iter()
                .all(|b| !b.finite_membership_complete && !b.merge_authorized && !b.executable)
        );
    }
    #[test]
    fn all_pending_keeps_members_and_singleton_clears_display_not_slug() {
        let mut distinct = member("a", "minor", "^1.1.0", true);
        distinct.source_branch_name = "renovate/first".into();
        let rows = vec![
            (distinct, "ordinary"),
            (member("z", "minor", "^1.1.0", true), "ordinary"),
            (member("b", "patch", "^1.0.1", true), "ordinary"),
        ];
        let (b, drops, complete) = branches(&rows);
        assert!(complete);
        assert!(drops.is_empty());
        assert_eq!(b[0].name, "renovate/first");
        assert_eq!(b[0].group, None);
        assert_eq!(b[0].slug.as_deref(), Some("test"));
        assert_eq!(b[1].member_indices, [2, 1]);
        assert!(
            b.iter()
                .all(|b| b.pending && !b.merge_authorized && !b.executable)
        );
    }
}
