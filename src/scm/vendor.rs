//! Offline, bounded to the supervisor's approved repository and target.
use super::{BAD, Result, branch, cloud_sha, id, label, uuid};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) struct Observation<'a> {
    pub number: u64,
    pub source: &'a str,
    pub head: &'a str,
    pub owned: bool,
    pub current: bool,
}

pub(super) fn server<'a>(
    row: &'a Value,
    repository: &Value,
    bot: &Value,
    base: &str,
    approved: &str,
) -> Result<Observation<'a>> {
    let target = label(row, "/toRef/latestCommit")?;
    let head = label(row, "/fromRef/latestCommit")?;
    if id(row, "/toRef/repository/id")? != id(repository, "")?
        || branch(label(row, "/toRef/id")?, true)? != base
        || label(row, "/state")? != "OPEN"
        || row["open"] != true
        || row["closed"] != false
        || row
            .pointer("/author/user/active")
            .is_some_and(|v| v != true)
        || row
            .pointer("/toRef/repository/archived")
            .is_some_and(|v| v != false)
        || row.get("closedDate").is_some_and(|v| !v.is_null())
        || !cloud_sha(target)
        || !cloud_sha(head)
    {
        return Err(BAD);
    }
    let source = id(row, "/fromRef/repository/id")?;
    let author = id(row, "/author/user/id")?;
    Ok(Observation {
        number: id(row, "/id")?,
        source: branch(label(row, "/fromRef/id")?, true)?,
        head,
        owned: author == id(bot, "")? && source == id(repository, "")?,
        current: target == approved,
    })
}

pub(super) fn request_number(raw: &str) -> Result<u64> {
    if raw.starts_with('0') || !raw.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD);
    }
    raw.parse().map_err(|_| BAD)
}

fn principal(arn: &str) -> Result<(&str, &str)> {
    let mut parts = arn.splitn(6, ':');
    let (Some("arn"), Some(partition), Some(service), Some(""), Some(account), Some(resource)) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return Err(BAD);
    };
    if !matches!(partition, "aws" | "aws-cn" | "aws-us-gov")
        || account.len() != 12
        || !account.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(BAD);
    }
    let (kind, name) = resource.split_once('/').ok_or(BAD)?;
    if !matches!(
        (service, kind),
        ("iam", "user" | "role") | ("sts", "assumed-role")
    ) || name.split('/').any(|p| {
        p.is_empty()
            || !p
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"+=,.@_-".contains(&c))
    }) || (kind == "assumed-role" && !name.contains('/'))
    {
        return Err(BAD);
    }
    Ok((partition, account))
}

/// ListPullRequests supplies only IDs. Require a corresponding GetPullRequest
/// for each ID before any update, including closing an obsolete group.
pub(super) struct CodeCommit<'a> {
    name: &'a str,
    bot: &'a str,
    pending: BTreeSet<u64>,
}
impl<'a> CodeCommit<'a> {
    pub fn new(
        repository: &Value,
        bot: &'a Value,
        metadata: &'a Value,
        listed: Vec<String>,
    ) -> Result<Self> {
        let expected = uuid(repository, false)?;
        let bot = label(bot, "")?;
        let (partition, account) = principal(bot)?;
        let name = label(metadata, "/repositoryName")?;
        let arn = label(metadata, "/Arn")?;
        let prefix = format!("arn:{partition}:codecommit:");
        let suffix = format!(":{account}:{name}");
        let region = arn
            .strip_prefix(&prefix)
            .and_then(|v| v.strip_suffix(&suffix))
            .ok_or(BAD)?;
        if !region.contains('-')
            || !region
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || name.len() > 100
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || label(metadata, "/accountId")? != account
            || label(metadata, "/repositoryId")? != expected
        {
            return Err(BAD);
        }
        let mut pending = BTreeSet::new();
        for key in listed {
            if !pending.insert(request_number(&key)?) {
                return Err(BAD);
            }
        }
        Ok(Self { name, bot, pending })
    }

    pub fn complete(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn read<'r>(
        &mut self,
        row: &'r Value,
        base: &str,
        approved: &str,
    ) -> Result<Observation<'r>> {
        let pr = &row["pullRequest"];
        let number = request_number(label(pr, "/pullRequestId")?)?;
        let [target] = pr["pullRequestTargets"].as_array().ok_or(BAD)?.as_slice() else {
            return Err(BAD);
        };
        let source = branch(label(target, "/sourceReference")?, true)?;
        let head = label(target, "/sourceCommit")?;
        let destination = label(target, "/destinationCommit")?;
        let author = label(pr, "/authorArn")?;
        principal(author)?;
        if !self.pending.remove(&number)
            || label(pr, "/pullRequestStatus")? != "OPEN"
            || label(target, "/repositoryName")? != self.name
            || branch(label(target, "/destinationReference")?, true)? != base
            || !cloud_sha(head)
            || !cloud_sha(destination)
            || target.get("mergeMetadata").is_some_and(|m| {
                m["isMerged"] != false
                    || ["mergedBy", "mergeCommitId"]
                        .iter()
                        .any(|field| m.get(field).is_some_and(|v| !v.is_null()))
            })
        {
            return Err(BAD);
        }
        Ok(Observation {
            number,
            source,
            head,
            owned: author == self.bot,
            current: destination == approved,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{reconcile::Action, scm::decisions};
    use serde_json::{Value, json};

    fn server() -> Value {
        let head = "a".repeat(40);
        let base = "b".repeat(40);
        let group = json!({"name":"weekly","updates":[{"dep":{"manager":"npm","datasource":"npm","file":"package.json","name":"widget","current":"1.0.0"},"next":"1.1.0"}]});
        let row = json!({"id":2,"open":true,"closed":false,"state":"OPEN","author":{"user":{"id":4}},
          "toRef":{"repository":{"id":7},"id":"refs/heads/main","latestCommit":base},
          "fromRef":{"repository":{"id":7},"id":"refs/heads/renovo/test","latestCommit":head}});
        json!({"platform":"bitbucket-server","repository_id":7,"bot_id":4,
        "base":"main","base_sha":base,"desired":[group],"complete":true,"pages":[[row]],
        "records":[{"number":2,"branch":"renovo/test","head":head,"group":group}]})
    }

    fn aws() -> Value {
        let mut v = server();
        let account = "0".repeat(12);
        let bot = format!("arn:aws:iam::{account}:user/automation");
        let repository = "a1234567-1234-1234-1234-123456789abc";
        v["platform"] = json!("codecommit");
        v["repository_id"] = json!(repository);
        v["bot_id"] = json!(bot);
        v["listed_ids"] = json!(["2"]);
        v["repository_metadata"] = json!({"accountId":account,"repositoryName":"example","repositoryId":repository,"Arn":format!("arn:aws:codecommit:us-east-1:{account}:example")});
        v["pages"] = json!([[{"pullRequest":{"pullRequestId":"2","authorArn":bot,"pullRequestStatus":"OPEN","pullRequestTargets":[{
          "sourceReference":"refs/heads/renovo/test","destinationReference":"refs/heads/main","repositoryName":"example",
          "sourceCommit":"a".repeat(40),"destinationCommit":"b".repeat(40),"mergeMetadata":{"isMerged":false}
        }]}}]]);
        v
    }
    fn action(v: &Value) -> Action {
        decisions(v.to_string().as_bytes())
            .unwrap()
            .remove(0)
            .action
    }

    #[test]
    fn pagination_and_ledger_are_mandatory() {
        for mut v in [server(), aws()] {
            assert_eq!(action(&v), Action::Unchanged);
            v["complete"] = json!(false);
            assert_eq!(action(&v), Action::HoldIncomplete);
            v["complete"] = json!(true);
            v["records"][0]["head"] = json!("c".repeat(40));
            assert_eq!(action(&v), Action::HoldManual);
            v["base_sha"] = json!("d".repeat(40));
            assert_eq!(action(&v), Action::HoldIncomplete);
            v["pages"] = json!([v["pages"][0], v["pages"][0]]);
            assert!(decisions(v.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn server_forks_and_wrong_actors_cannot_close_prs() {
        for pointer in ["/fromRef/repository/id", "/author/user/id"] {
            let mut v = server();
            *v["pages"][0][0].pointer_mut(pointer).unwrap() = json!(99);
            v["desired"] = json!([]);
            assert_eq!(action(&v), Action::HoldForeign);
        }
        for (path, bad) in [
            ("/toRef/id", json!("main")),
            ("/closed", json!(true)),
            ("/toRef/repository/id", json!(11)),
            ("/fromRef/latestCommit", json!("aaa")),
        ] {
            let mut v = server();
            *v["pages"][0][0].pointer_mut(path).unwrap() = bad;
            assert!(decisions(v.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn server_rejects_archived_targets_and_disabled_accounts() {
        let mut inactive = server();
        inactive["pages"][0][0]["author"]["user"]["active"] = json!(false);
        assert!(decisions(inactive.to_string().as_bytes()).is_err());
        let mut archived = server();
        archived["pages"][0][0]["toRef"]["repository"]["archived"] = json!(true);
        assert!(decisions(archived.to_string().as_bytes()).is_err());
    }

    #[test]
    fn codecommit_binds_each_listed_id_to_one_detail() {
        let mut v = aws();
        v["listed_ids"] = json!(["2", "3"]);
        assert_eq!(action(&v), Action::HoldIncomplete);
        for invalid in [
            json!([]),
            json!(["02"]),
            json!(["2", "2"]),
            json!(["3"]),
            json!([2]),
        ] {
            v["listed_ids"] = invalid;
            assert!(decisions(v.to_string().as_bytes()).is_err());
        }
        let mut v = aws();
        v["pages"][0][0]["pullRequest"]["authorArn"] =
            json!(format!("arn:aws:iam::{}:user/other", "0".repeat(12)));
        assert_eq!(action(&v), Action::HoldForeign);
    }

    #[test]
    fn codecommit_merge_markers_must_agree() {
        let mut v = aws();
        v["pages"][0][0]["pullRequest"]["pullRequestTargets"][0]["mergeMetadata"]["mergeCommitId"] =
            json!("f".repeat(40));
        assert!(decisions(v.to_string().as_bytes()).is_err());
    }

    #[test]
    fn codecommit_rejects_ambiguous_author_or_target() {
        for (pointer, bad) in [
            (
                "/repository_metadata/repositoryId",
                json!("b1234567-1234-1234-1234-123456789abc"),
            ),
            ("/repository_metadata/accountId", json!("1".repeat(12))),
            ("/bot_id", json!("automation")),
            (
                "/pages/0/0/pullRequest/pullRequestTargets/0/mergeMetadata/isMerged",
                json!(true),
            ),
            (
                "/pages/0/0/pullRequest/pullRequestTargets/0/repositoryName",
                json!("other"),
            ),
            ("/pages/0/0/pullRequest/pullRequestStatus", json!("CLOSED")),
            ("/pages/0/0/pullRequest/pullRequestTargets", json!([])),
        ] {
            let mut v = aws();
            *v.pointer_mut(pointer).unwrap() = bad;
            assert!(decisions(v.to_string().as_bytes()).is_err(), "{pointer}");
        }
        let mut v = aws();
        let targets = &mut v["pages"][0][0]["pullRequest"]["pullRequestTargets"];
        *targets = json!([targets[0], targets[0]]);
        assert!(decisions(v.to_string().as_bytes()).is_err());
    }
}
