//! Normalize Gerrit ChangeInfo and SCM-Manager Git snapshots.
use super::{
    BAD, Platform, Result, cloud_sha, id, label,
    vendor::{Observation, request_number},
};
use crate::unique_json::Unique;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Presentation fields have no role in ownership. Decode them fully so
/// malformed JSON still fails, then release each value before the next row.
const DISPLAY_FIELDS: [&str; 4] = ["title", "subject", "body", "description"];

pub(super) struct Row(pub Value);

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::{self, Error};
        struct RowVisitor;
        impl<'de> de::Visitor<'de> for RowVisitor {
            type Value = Row;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a pull request or change object")
            }

            fn visit_map<A: de::MapAccess<'de>>(
                self,
                mut input: A,
            ) -> std::result::Result<Row, A::Error> {
                let mut fields = Map::new();
                while let Some(key) = input.next_key::<String>()? {
                    let Unique(mut value) = input.next_value::<Unique<true>>()?;
                    if DISPLAY_FIELDS.contains(&key.as_str()) {
                        continue;
                    }
                    // CodeCommit wraps each detail in a pullRequest object.
                    if key == "pullRequest"
                        && let Some(detail) = value.as_object_mut()
                    {
                        for field in DISPLAY_FIELDS {
                            detail.remove(field);
                        }
                    }
                    if fields.insert(key, value).is_some() {
                        return Err(A::Error::custom("duplicate pull request field"));
                    }
                }
                Ok(Row(Value::Object(fields)))
            }
        }
        deserializer.deserialize_map(RowVisitor)
    }
}

pub(super) enum Page {
    Rows(Vec<Row>),
    Hal(Hal),
}

#[derive(Deserialize)]
pub(super) struct Hal {
    page: usize,
    #[serde(rename = "pageTotal")]
    total: usize,
    #[serde(rename = "_embedded")]
    embedded: Embedded,
}
#[derive(Deserialize)]
struct Embedded {
    #[serde(rename = "pullRequests")]
    requests: Vec<Row>,
}

// Dispatch on the leading JSON token. Untagged enum deserialization builds
// an intermediate tree for the entire page before decoding its rows.
impl<'de> Deserialize<'de> for Page {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::{
            self,
            value::{MapAccessDeserializer, SeqAccessDeserializer},
        };
        struct PageVisitor;
        impl<'de> de::Visitor<'de> for PageVisitor {
            type Value = Page;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a row array or HAL page")
            }
            fn visit_seq<A: de::SeqAccess<'de>>(
                self,
                seq: A,
            ) -> std::result::Result<Page, A::Error> {
                Vec::deserialize(SeqAccessDeserializer::new(seq)).map(Page::Rows)
            }
            fn visit_map<A: de::MapAccess<'de>>(
                self,
                map: A,
            ) -> std::result::Result<Page, A::Error> {
                Hal::deserialize(MapAccessDeserializer::new(map)).map(Page::Hal)
            }
        }
        deserializer.deserialize_any(PageVisitor)
    }
}

pub(super) fn pages(
    platform: Platform,
    pages: Vec<Page>,
    complete: &mut bool,
) -> Result<Vec<Vec<Row>>> {
    let count = pages.len();
    let mut declared = None;
    pages
        .into_iter()
        .enumerate()
        .map(|(index, page)| match (platform, page) {
            (
                Platform::ScmManager,
                Page::Hal(Hal {
                    page,
                    total,
                    embedded,
                }),
            ) => {
                if page != index
                    || total < count
                    || declared.replace(total).is_some_and(|prev| prev != total)
                {
                    return Err(BAD);
                }
                *complete &= total == count;
                Ok(embedded.requests)
            }
            (Platform::ScmManager, _) | (_, Page::Hal(_)) => Err(BAD),
            (Platform::Gerrit, Page::Rows(rows)) => {
                if count > 1 && rows.is_empty() {
                    return Err(BAD);
                }
                for (i, Row(row)) in rows.iter().enumerate() {
                    let more = row
                        .get("_more_changes")
                        .map(|v| v.as_bool().ok_or(BAD))
                        .transpose()?
                        .unwrap_or(false);
                    if i + 1 == rows.len() {
                        *complete &= more == (index + 1 < count)
                    } else if more {
                        return Err(BAD);
                    }
                }
                Ok(rows)
            }
            (_, Page::Rows(rows)) => Ok(rows),
        })
        .collect()
}

pub(super) fn project(raw: &Value) -> Result<&str> {
    let text = label(raw, "")?;
    if text
        .split('/')
        .any(|part| matches!(part, "" | "." | "..") || part.trim() != part)
    {
        return Err(BAD);
    }
    Ok(text)
}

pub(super) fn change_id(key: &str) -> bool {
    key.strip_prefix('I').is_some_and(cloud_sha)
}

pub(super) fn gerrit<'a>(
    row: &'a Value,
    repository: &Value,
    bot: &Value,
    base: &str,
    approved: &str,
) -> Result<Observation<'a>> {
    let number = id(row, "/_number")?;
    let source = label(row, "/change_id")?;
    let head = label(row, "/current_revision")?;
    if !change_id(source)
        || !cloud_sha(head)
        || label(row, "/status")? != "NEW"
        || label(row, "/branch")? != base
        || label(row, "/project")? != project(repository)?
    {
        return Err(BAD);
    }
    let revision = &row["revisions"][head];
    let patch = id(revision, "/_number")?;
    let reference = format!("refs/changes/{:02}/{number}/{patch}", number % 100);
    let [parent] = revision["commit"]["parents"]
        .as_array()
        .ok_or(BAD)?
        .as_slice()
    else {
        return Err(BAD);
    };
    let parent = label(parent, "/commit")?;
    if !cloud_sha(parent)
        || label(revision, "/ref")? != reference
        || label(revision, "/commit/commit")? != head
        || row
            .get("current_revision_number")
            .is_some_and(|v| v.as_u64() != Some(patch))
    {
        return Err(BAD);
    }
    let actor = id(bot, "")?;
    let actual = revision
        .get("real_uploader")
        .map(|account| id(account, "/_account_id"))
        .transpose()?;
    let owned = id(row, "/owner/_account_id")? == actor
        && id(revision, "/uploader/_account_id")? == actor
        && actual.is_none_or(|id| id == actor);
    Ok(Observation {
        number,
        source,
        head,
        owned,
        current: parent == approved,
    })
}

pub(super) fn repository(metadata: &Value, repository: &Value) -> Result<()> {
    let name = label(metadata, "/name")?;
    let namespace = label(metadata, "/namespace")?;
    if name.contains('/')
        || namespace.contains('/')
        || project(repository)? != format!("{namespace}/{name}")
        || label(metadata, "/type")? != "git"
        || metadata["archived"] != false
    {
        return Err(BAD);
    }
    Ok(())
}

pub(super) fn manager<'a>(
    row: &'a Value,
    bot: &Value,
    base: &str,
    refs: &'a BTreeMap<String, String>,
) -> Result<Observation<'a>> {
    let number = request_number(label(row, "/id")?)?;
    let source = label(row, "/source")?;
    let head = refs.get(source).ok_or(BAD)?;
    if label(row, "/target")? != base
        || source == base
        || !matches!(label(row, "/status")?, "OPEN" | "DRAFT")
        || row.get("closeDate").is_some_and(|v| !v.is_null())
    {
        return Err(BAD);
    }
    let owned = label(row, "/author/id")? == label(bot, "")?;
    Ok(Observation {
        number,
        source,
        head,
        owned,
        current: true,
    })
}

#[cfg(test)]
mod tests {
    use crate::{reconcile::Action, scm::decisions};
    use serde_json::{Value, json};
    fn snapshot() -> Value {
        let group = json!({"name":"weekly","updates":[{"dep":{"manager":"npm","datasource":"npm","file":"package.json","name":"widget","current":"1.0.0"},"next":"1.1.0"}]});
        json!({"repository_id":"team/example","base":"main","desired":[group],"complete":true,"base_sha":"b".repeat(40),
        "records":[{"number":12,"branch":"renovo/test","head":"a".repeat(40),"group":group}]})
    }
    fn action(v: &Value) -> Action {
        decisions(v.to_string().as_bytes())
            .unwrap()
            .remove(0)
            .action
    }
    fn manager() -> Value {
        let mut v = snapshot();
        v["platform"] = json!("scm-manager");
        v["bot_id"] = json!("automation");
        v["repository_metadata"] =
            json!({"namespace":"team","name":"example","type":"git","archived":false});
        v["source_refs"] = json!([{"name":"refs/heads/renovo/test","objectId":"a".repeat(40)},{"name":"refs/heads/main","objectId":"b".repeat(40)}]);
        v["pages"] = json!([{"page":0,"pageTotal":1,"_embedded":{"pullRequests":[{"id":"12","author":{"id":"automation"},"target":"main","source":"renovo/test","status":"OPEN"}]}}]);
        v
    }
    fn gerrit() -> Value {
        let mut v = snapshot();
        let change = format!("I{}", "d".repeat(40));
        let head = "a".repeat(40);
        v["platform"] = json!("gerrit");
        v["bot_id"] = json!(4);
        v["records"][0]["branch"] = json!(change);
        v["pages"] = json!([[{"_number":12,"project":"team/example","branch":"main","status":"NEW","change_id":change,
        "owner":{"_account_id":4},"current_revision":head,"current_revision_number":3,
        "revisions":{(head.clone()):{"_number":3,"ref":"refs/changes/12/12/3","uploader":{"_account_id":4},"commit":{"commit":head,"parents":[{"commit":"b".repeat(40)}]}}}}]]);
        v
    }
    #[test]
    fn project_and_actor_are_checked_for_each_open_change() {
        for mut v in [manager(), gerrit()] {
            assert_eq!(action(&v), Action::Unchanged);
            v["records"][0]["head"] = json!("c".repeat(40));
            assert_eq!(action(&v), Action::HoldManual);
            v["base_sha"] = json!("f".repeat(40));
            assert_eq!(action(&v), Action::HoldIncomplete);
            v["repository_id"] = json!("another/project");
            assert!(decisions(v.to_string().as_bytes()).is_err());
        }
        let mut v = manager();
        v["pages"][0]["_embedded"]["pullRequests"][0]["author"]["id"] = json!("other");
        assert_eq!(action(&v), Action::HoldForeign);
        let mut v = gerrit();
        v["pages"][0][0]["owner"]["_account_id"] = json!(5);
        assert_eq!(action(&v), Action::HoldForeign);
        let mut v = gerrit();
        v["pages"][0][0]["revisions"]["a".repeat(40)]["uploader"]["_account_id"] = json!(5);
        assert_eq!(action(&v), Action::HoldForeign);
    }
    #[test]
    fn gerrit_real_uploader_must_also_match_the_bot() {
        let mut v = gerrit();
        v["pages"][0][0]["revisions"]["a".repeat(40)]["real_uploader"] = json!({"_account_id":99});
        assert_eq!(action(&v), Action::HoldForeign);
        v["pages"][0][0]["revisions"]["a".repeat(40)]["real_uploader"] = json!({"_account_id":4});
        assert_eq!(action(&v), Action::Unchanged);
    }

    #[test]
    fn gerrit_requires_current_patch_set_and_complete_query() {
        let mut v = gerrit();
        v["pages"][0][0]["_more_changes"] = json!(true);
        assert_eq!(action(&v), Action::HoldIncomplete);
        for (pointer, bad) in [
            ("/current_revision_number", json!(1)),
            ("/status", json!("MERGED")),
            ("/current_revision", json!("f".repeat(40))),
            ("/change_id", json!("bad")),
        ] {
            let mut v = gerrit();
            *v["pages"][0][0].pointer_mut(pointer).unwrap() = bad;
            assert!(decisions(v.to_string().as_bytes()).is_err(), "{pointer}");
        }
        let mut v = gerrit();
        v["pages"][0][0]["revisions"]["a".repeat(40)]["ref"] = json!("refs/changes/12/12/2");
        assert!(decisions(v.to_string().as_bytes()).is_err());
    }
    #[test]
    fn hal_pages_cannot_skip_or_duplicate_and_require_git_tips() {
        let mut v = manager();
        v["pages"][0]["pageTotal"] = json!(2);
        assert_eq!(action(&v), Action::HoldIncomplete);
        v["pages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"page":1,"pageTotal":2,"_embedded":{"pullRequests":[]}}));
        assert_eq!(action(&v), Action::Unchanged);
        v["pages"][1]["page"] = json!(0);
        assert!(decisions(v.to_string().as_bytes()).is_err());
        for (pointer, bad) in [
            ("/repository_metadata/archived", json!(true)),
            ("/repository_metadata/type", json!("hg")),
            ("/source_refs", json!([])),
            ("/pages/0/_embedded/pullRequests/0/id", json!("012")),
        ] {
            let mut v = manager();
            *v.pointer_mut(pointer).unwrap() = bad;
            assert!(decisions(v.to_string().as_bytes()).is_err());
        }
    }
    #[test]
    fn display_fields_are_discarded_without_changing_observations() {
        for mut data in [manager(), gerrit()] {
            let before = decisions(data.to_string().as_bytes()).unwrap();
            let rows = if data["platform"] == "gerrit" {
                data["pages"][0].as_array_mut()
            } else {
                data["pages"][0]["_embedded"]["pullRequests"].as_array_mut()
            };
            let row = &mut rows.unwrap()[0];
            for key in super::DISPLAY_FIELDS {
                row[key] = json!("private".repeat(4096));
            }
            let super::Row(projected) = serde_json::from_value(row.clone()).unwrap();
            for key in super::DISPLAY_FIELDS {
                assert!(projected.get(key).is_none());
            }
            assert_eq!(before, decisions(data.to_string().as_bytes()).unwrap());
        }
        let super::Row(nested)=serde_json::from_value(json!({"pullRequest":{"title":"ignored","description":"ignored","pullRequestId":"2"},"head":{"title":"nested"}})).unwrap();
        assert_eq!(
            nested,
            json!({"pullRequest":{"pullRequestId":"2"},"head":{"title":"nested"}})
        );
    }

    #[test]
    fn invalid_text_and_duplicate_observation_fields_are_not_ignored() {
        for text in [
            r#"{"body":"\uD800"}"#,
            r#"{"description":[}"#,
            r#"{"head":{"repo":{"id":1,"i\u0064":2}}}"#,
            r#"{"pullRequest":{"targets":[{"source":"a","source":"b"}]}}"#,
            r#"{"author":{"user":{"id":1,"id":1}}}"#,
            r#"{"id":1,"id":2}"#,
            r#"{"state":"open","st\u0061te":"closed"}"#,
        ] {
            assert!(serde_json::from_str::<super::Row>(text).is_err());
        }
        assert!(serde_json::from_slice::<super::Row>(b"{\"title\":\"\xff\"}").is_err());
    }

    #[test]
    fn direct_page_decoder_rejects_wrong_shapes_and_duplicate_headers() {
        for bad in [
            r#"null"#,
            r#""payload""#,
            r#"42"#,
            r#"{}"#,
            r#"{"page":0,"page":0,"pageTotal":1,"_embedded":{"pullRequests":[]}}"#,
        ] {
            assert!(serde_json::from_str::<super::Page>(bad).is_err());
        }
        let mut v = manager();
        v["pages"] = json!([[]]);
        assert!(decisions(v.to_string().as_bytes()).is_err());
        let mut v = gerrit();
        v["pages"] = manager()["pages"].clone();
        assert!(decisions(v.to_string().as_bytes()).is_err());
    }

    #[test]
    fn local_repositories_do_not_offer_pull_requests() {
        let mut v = manager();
        v["platform"] = json!("local");
        assert!(decisions(v.to_string().as_bytes()).is_err());
    }
}
