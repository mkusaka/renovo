//! Offline GitLab project, branch and detailed merge request evidence.
use super::{BAD, Result, cloud_sha, id, label};
use crate::gitlab::{path_safe, stable_source};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    repository: String,
    namespace_id: u64,
    project_metadata: Project,
    branch: Branch,
}

#[derive(Deserialize)]
struct Project {
    id: u64,
    archived: bool,
    path_with_namespace: String,
    namespace: Namespace,
}

#[derive(Deserialize)]
struct Namespace {
    id: u64,
    full_path: String,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
    commit: Commit,
}

#[derive(Deserialize)]
struct Commit {
    id: String,
}

impl Snapshot {
    pub(super) fn check(&self, project_id: u64, base: &str, approved: &str) -> Result<bool> {
        let (namespace, _) = self.repository.rsplit_once('/').ok_or(BAD)?;
        let project = &self.project_metadata;
        if !path_safe(&self.repository)
            || !path_safe(base)
            || project.id != project_id
            || project.archived
            || project.path_with_namespace != self.repository
            || self.namespace_id == 0
            || project.namespace.id != self.namespace_id
            || project.namespace.full_path != namespace
            || self.branch.name != base
            || !cloud_sha(&self.branch.commit.id)
        {
            return Err(BAD);
        }
        Ok(self.branch.commit.id == approved)
    }

    pub(super) fn check_sources(&self, pages: &[Vec<super::review::Row>]) -> Result<()> {
        let mut sources = BTreeSet::new();
        let mut global_ids = BTreeSet::new();
        for (index, rows) in pages.iter().enumerate() {
            if rows.is_empty() && index + 1 < pages.len() {
                return Err(BAD);
            }
            for super::review::Row(row) in rows {
                let project = id(row, "/source_project_id")?;
                let branch = label(row, "/source_branch")?;
                if (project == self.project_metadata.id && branch == self.branch.name)
                    || !sources.insert((project, branch))
                    || (row.get("id").is_some() && !global_ids.insert(id(row, "/id")?))
                {
                    return Err(BAD);
                }
            }
        }
        Ok(())
    }
}

// A list response may omit the entire diff. If supplied, it cannot
// contradict the MR head or mix object formats, even in basic mode.
pub(super) fn mr_current(row: &Value, approved: Option<&str>) -> Result<bool> {
    if (approved.is_some() && row.get("project_id").is_none())
        || ["closed_by", "merge_commit_sha"]
            .iter()
            .any(|field| row.get(field).is_some_and(|value| !value.is_null()))
    {
        return Err(BAD);
    }
    let status = match row.get("detailed_merge_status") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_str().ok_or(BAD)?),
    };
    let rebasing = match row.get("rebase_in_progress") {
        Some(value) => value.as_bool().ok_or(BAD)?,
        None => false,
    };
    let stable = stable_source(status, rebasing);
    if approved.is_none() {
        match row.get("diff_refs") {
            None => return Ok(stable),
            Some(Value::Null) => return Ok(false),
            _ => (),
        }
    }
    let head = label(row, "/sha")?;
    let diff_head = label(row, "/diff_refs/head_sha")?;
    let merge_base = label(row, "/diff_refs/base_sha")?;
    let start = label(row, "/diff_refs/start_sha")?;
    if ![head, diff_head, merge_base, start].into_iter().all(|sha| {
        if approved.is_some() {
            cloud_sha(sha)
        } else {
            super::commit(sha) && sha.len() == head.len()
        }
    }) {
        return Err(BAD);
    }
    // A common ancestor alone does not establish a current target.
    Ok(stable && head == diff_head && approved.is_none_or(|sha| start == sha && merge_base == sha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{reconcile::Action, scm::decisions};
    use serde_json::json;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../fixtures/gitlab-replay.json")).unwrap()
    }
    fn action(input: &Value) -> Result<Action> {
        Ok(decisions(input.to_string().as_bytes())?.remove(0).action)
    }

    #[test]
    fn basic_lists_still_honor_supplied_source_and_terminal_evidence() {
        let mut input = fixture();
        input["desired"] = json!([]);
        for key in ["base_sha", "gitlab_base"] {
            input.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(action(&input), Ok(Action::Close));
        for field in ["base_sha", "start_sha", "head_sha"] {
            let mut wide = input.clone();
            wide["pages"][0][0]["diff_refs"][field] = json!("a".repeat(64));
            assert!(action(&wide).is_err());
        }
        let mut stale = input.clone();
        stale["pages"][0][0]["diff_refs"]["head_sha"] = json!("c".repeat(40));
        assert_eq!(action(&stale), Ok(Action::HoldIncomplete));
        input["pages"][0][0]["diff_refs"] = Value::Null;
        assert_eq!(action(&input), Ok(Action::HoldIncomplete));
        input["pages"][0][0]
            .as_object_mut()
            .unwrap()
            .remove("diff_refs");
        assert_eq!(action(&input), Ok(Action::Close));
        for (key, value) in [
            ("rebase_in_progress", json!(true)),
            ("detailed_merge_status", json!("preparing")),
        ] {
            let mut changed = input.clone();
            changed["pages"][0][0][key] = value;
            assert_eq!(action(&changed), Ok(Action::HoldIncomplete));
        }
        for (key, value) in [
            ("closed_by", json!({"id": 7})),
            ("merge_commit_sha", json!("d".repeat(40))),
        ] {
            let mut changed = input.clone();
            changed["pages"][0][0][key] = value;
            assert!(action(&changed).is_err());
        }
    }

    #[test]
    fn gitlab_branch_and_diff_must_agree_with_independent_approval() {
        assert_eq!(action(&fixture()), Ok(Action::Unchanged));
        for path in [
            "/base_sha",
            "/gitlab_base/branch/commit/id",
            "/pages/0/0/sha",
            "/pages/0/0/diff_refs/start_sha",
            "/pages/0/0/diff_refs/base_sha",
            "/pages/0/0/diff_refs/head_sha",
        ] {
            let mut input = fixture();
            *input.pointer_mut(path).unwrap() = json!("c".repeat(40));
            assert_eq!(action(&input), Ok(Action::HoldIncomplete), "{path}");
            *input.pointer_mut(path).unwrap() = json!("0".repeat(40));
            assert!(action(&input).is_err(), "{path}");
        }
        let mut empty = fixture();
        empty["records"] = json!([]);
        empty["pages"] = json!([[]]);
        empty["gitlab_base"]["branch"]["commit"]["id"] = json!("f".repeat(40));
        assert_eq!(action(&empty), Ok(Action::HoldIncomplete));
    }

    #[test]
    fn source_identities_are_unique_across_pages_and_scoped_to_their_project() {
        let mut input = fixture();
        input["pages"][0][0]["id"] = json!(100);
        let mut other = input["pages"][0][0].clone();
        other["iid"] = json!(3);
        other["id"] = json!(101);
        input["pages"].as_array_mut().unwrap().push(json!([other]));
        assert!(action(&input).is_err());
        input["pages"][1][0]["source_project_id"] = json!(12);
        assert_eq!(action(&input), Ok(Action::HoldIncomplete));
        input["pages"][1][0]["source_branch"] = json!("topic");
        assert_eq!(action(&input), Ok(Action::Unchanged));
        input["pages"][1][0]["id"] = json!(100);
        assert!(action(&input).is_err());
    }

    #[test]
    fn unstable_source_holds_even_with_consistent_diff_hashes() {
        for status in ["commits_status", "not_open", "preparing"] {
            let mut input = fixture();
            input["pages"][0][0]["detailed_merge_status"] = json!(status);
            assert_eq!(action(&input), Ok(Action::HoldIncomplete));
        }
        for (field, value) in [
            ("closed_by", json!({"id":6})),
            ("merge_commit_sha", json!("c".repeat(40))),
            ("rebase_in_progress", json!("true")),
            ("detailed_merge_status", json!(true)),
        ] {
            let mut input = fixture();
            input["pages"][0][0][field] = value;
            assert!(action(&input).is_err());
        }
        let mut input = fixture();
        input["pages"][0][0]["rebase_in_progress"] = json!(true);
        assert_eq!(action(&input), Ok(Action::HoldIncomplete));
        input["pages"][0][0]["rebase_in_progress"] = json!(false);
        input["pages"][0][0]["detailed_merge_status"] = json!("draft_status");
        assert_eq!(action(&input), Ok(Action::Unchanged));
    }

    #[test]
    fn malformed_source_is_not_hidden_by_a_foreign_actor() {
        let mut input = fixture();
        input["pages"][0][0]["author"]["id"] = json!(12);
        assert_eq!(action(&input), Ok(Action::HoldForeign));
        input["pages"][0][0]["source_project_id"] = Value::Null;
        assert!(action(&input).is_err());
        let mut input = fixture();
        input["pages"][0][0]["source_branch"] = json!("main");
        assert!(action(&input).is_err());
        let mut input = fixture();
        input["pages"] = json!([[], input["pages"][0]]);
        assert!(action(&input).is_err());
    }

    #[test]
    fn malformed_partial_or_cross_platform_evidence_is_rejected() {
        for (path, bad) in [
            ("/gitlab_base/project_metadata/namespace/id", json!(4)),
            (
                "/gitlab_base/project_metadata/namespace/full_path",
                json!("team"),
            ),
            ("/gitlab_base/project_metadata/archived", json!(true)),
            ("/gitlab_base/project_metadata/id", json!(77)),
            ("/gitlab_base/repository", json!("other/team/project")),
            ("/gitlab_base/branch/name", json!("release")),
            ("/pages/0/0/project_id", Value::Null),
            ("/pages/0/0/diff_refs", Value::Null),
            ("/platform", json!("github")),
            ("/gitlab_base", Value::Null),
            ("/base_sha", Value::Null),
        ] {
            let mut input = fixture();
            *input.pointer_mut(path).unwrap() = bad;
            assert!(action(&input).is_err(), "{path}");
        }
        let mut input = fixture();
        input["pages"][0][0]["source_project_id"] = json!(11);
        assert_eq!(action(&input), Ok(Action::HoldForeign));
        for field in ["gitlab_base", "base_sha"] {
            let mut partial = fixture();
            partial.as_object_mut().unwrap().remove(field);
            assert!(action(&partial).is_err());
        }
    }
}
