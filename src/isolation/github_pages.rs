//! Import a complete, independently approved public GitHub list.
//! The caller authenticates the ordered URL and digest manifest.
//! Links are evidence only. This reader never issues a request.
use super::{Denied, RESPONSE_LIMIT, docker, registry_path};
use crate::unique_json::Unique;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, btree_map::Entry};

const BAD: Denied = Denied::InvalidResponse;
const MAX_PAGES: usize = 128;

/// The digest covers included HTTP headers, JSON and curl's status suffix.
pub struct Approval<'a> {
    pub url: &'a str,
    pub sha256: [u8; 32],
}

fn links(header: Option<&str>, index: usize, approvals: &[Approval<'_>]) -> Result<(), Denied> {
    let last = approvals.len() - 1;
    if last == 0 {
        return if header.is_none() { Ok(()) } else { Err(BAD) };
    }
    let mut seen = 0;
    for item in header.ok_or(BAD)?.split(',') {
        let (url, relation) = item
            .trim_ascii()
            .strip_prefix('<')
            .and_then(|s| s.strip_suffix('"'))
            .and_then(|s| s.split_once(">; rel=\""))
            .ok_or(BAD)?;
        let (flag, target) = match relation {
            "prev" if index > 0 => (1, index - 1),
            "next" if index < last => (2, index + 1),
            "first" => (4, 0),
            "last" => (8, last),
            _ => return Err(BAD),
        };
        if seen & flag != 0 || approvals[target].url != url {
            return Err(BAD);
        }
        seen |= flag;
    }
    if (index > 0 && seen & 1 == 0) || (index < last && seen & 2 == 0) {
        return Err(BAD);
    }
    Ok(())
}

/// Add one complete list to the planner's candidate map. An error leaves
/// that map untouched. Use only reviewed credential-free public snapshots.
/// The producer must establish consistency across observation times.
pub fn insert(
    releases: &mut BTreeMap<String, Vec<String>>,
    datasource: &str,
    package: &str,
    page_size: u8,
    approvals: &[Approval<'_>],
    responses: &[&[u8]],
) -> Result<(), Denied> {
    let (operation, field) = match datasource {
        "github-tags" => ("tags", "name"),
        "github-releases" => ("releases", "tag_name"),
        _ => return Err(Denied::OutsideJob),
    };
    if !(1..=100).contains(&page_size)
        || !(1..=MAX_PAGES).contains(&approvals.len())
        || approvals.len() != responses.len()
        || package.len() > 512
    {
        return Err(Denied::OutsideJob);
    }
    let path = format!("/repos/{package}/{operation}");
    if !registry_path::matches(datasource, package, "api.github.com", None, &path) {
        return Err(Denied::InvalidEndpoint);
    }
    let Entry::Vacant(slot) = releases.entry(format!("{datasource}:{package}")) else {
        return Err(Denied::OutsideJob);
    };
    let mut remaining = RESPONSE_LIMIT;
    for (index, (approval, bytes)) in approvals.iter().zip(responses).enumerate() {
        let url = format!(
            "https://api.github.com{path}?per_page={page_size}&page={}",
            index + 1
        );
        if approval.url != url {
            return Err(Denied::InvalidEndpoint);
        }
        remaining = remaining.checked_sub(bytes.len()).ok_or(BAD)?;
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        if approval.sha256 != digest {
            return Err(BAD);
        }
    }
    let mut tags = BTreeMap::new();
    let size = usize::from(page_size);
    for (index, bytes) in responses.iter().enumerate() {
        let (page, header) = docker::framed_page(bytes)?;
        links(header, index, approvals)?;
        let body = page.strip_suffix(b"200").ok_or(BAD)?;
        let Unique(value) = serde_json::from_slice::<Unique<true>>(body).map_err(|_| BAD)?;
        let rows = value.as_array().ok_or(BAD)?;
        if rows.len() > size
            || (index + 1 < approvals.len() && rows.len() != size)
            || (index > 0 && rows.is_empty())
        {
            return Err(BAD);
        }
        for row in rows {
            let name = row.get(field).and_then(|v| v.as_str()).ok_or(BAD)?;
            crate::registry::validate_name(name).map_err(|_| BAD)?;
            let draft = match (operation, row.get("draft")) {
                ("releases", Some(value)) => value.as_bool().ok_or(BAD)?,
                _ => false,
            };
            if tags.insert(name.to_owned(), draft).is_some() {
                return Err(BAD);
            }
        }
    }
    slot.insert(
        tags.into_iter()
            .filter_map(|(name, draft)| (!draft).then_some(name))
            .collect(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &str = "https://api.github.com/repos/owner/tool/tags?per_page=2&page=1";
    const LAST: &str = "https://api.github.com/repos/owner/tool/tags?per_page=2&page=2";

    fn approval<'a>(url: &'a str, bytes: &[u8]) -> Approval<'a> {
        Approval {
            url,
            sha256: Sha256::digest(bytes).into(),
        }
    }

    fn pages() -> [String; 2] {
        [
            format!(
                "HTTP/2 200\r\nLink: <{LAST}>; rel=\"next\", <{LAST}>; rel=\"last\"\r\n\r\n[{{\"name\":\"v2\"}},{{\"name\":\"v1\"}}]200"
            ),
            format!(
                "HTTP/2 200\r\nLiNk: <{FIRST}>; rel=\"prev\", <{FIRST}>; rel=\"first\"\r\n\r\n[{{\"name\":\"v3\"}}]200"
            ),
        ]
    }

    #[test]
    fn consecutive_pages_commit_once_and_drafts_count_towards_page_size() {
        let [a, b] = pages();
        for source in ["github-tags", "github-releases"] {
            let convert = |text: &str| {
                if source == "github-tags" {
                    text.to_owned()
                } else {
                    text.replace("/tags?", "/releases?")
                        .replace("\"name\"", "\"tag_name\"")
                        .replace("\"v1\"", "\"v1\",\"draft\":true")
                }
            };
            let (first, last) = (convert(FIRST), convert(LAST));
            let (a, b) = (convert(&a), convert(&b));
            let approvals = [
                approval(&first, a.as_bytes()),
                approval(&last, b.as_bytes()),
            ];
            let receipts = [a.as_bytes(), b.as_bytes()];
            let mut output = BTreeMap::new();
            let ingest = |map: &mut BTreeMap<String, Vec<String>>| {
                insert(map, source, "owner/tool", 2, &approvals, &receipts)
            };
            ingest(&mut output).unwrap();
            let expected = if source == "github-tags" {
                vec!["v1", "v2", "v3"]
            } else {
                vec!["v2", "v3"]
            };
            assert_eq!(output[&format!("{source}:owner/tool")], expected);
            let previous = output.clone();
            assert_eq!(ingest(&mut output), Err(Denied::OutsideJob));
            assert_eq!(output, previous);
        }
    }

    #[test]
    fn reject_inconsistent_snapshots_even_with_matching_digests() {
        let [a, b] = pages();
        let mut output = BTreeMap::new();
        for (first, last) in [
            (a.replace("owner/tool", "owner/other"), b.clone()),
            (a.replace("page=2", "page=3"), b.clone()),
            (a.replace("\"next\"", "\"first\""), b.clone()),
            (a.replace("\"last\"", "\"next\""), b.clone()),
            (a.replace("Link:", "Link: bad\r\nLink:"), b.clone()),
            (a.replace(",{\"name\":\"v1\"}", ""), b.clone()),
            (a.clone(), b.replace("v3", "v1")),
            (
                a.clone(),
                b.replace("\"v3\"", "\"v3\",\"n\\u0061me\":\"v4\""),
            ),
            (a.clone(), b.replace("{\"name\":\"v3\"}", "")),
            (a.clone(), b.replace("\"prev\"", "\"next\"")),
            (a.clone(), b.replace("200\r\n", "206\r\n")),
        ] {
            let approvals = [
                approval(FIRST, first.as_bytes()),
                approval(LAST, last.as_bytes()),
            ];
            let receipts = [first.as_bytes(), last.as_bytes()];
            assert!(
                insert(
                    &mut output,
                    "github-tags",
                    "owner/tool",
                    2,
                    &approvals,
                    &receipts
                )
                .is_err()
            );
            assert!(output.is_empty());
        }
    }

    #[test]
    fn pins_bind_exact_count_url_order_and_bytes() {
        let [a, b] = pages();
        let mut output = BTreeMap::new();
        let approvals = [approval(FIRST, a.as_bytes()), approval(LAST, b.as_bytes())];
        let inputs = [a.as_bytes(), b.as_bytes()];
        let mut ingest = |pages: &[Approval<'_>], data: &[&[u8]]| {
            insert(&mut output, "github-tags", "owner/tool", 2, pages, data)
        };
        assert!(ingest(&approvals, &inputs[..1]).is_err());
        assert!(ingest(&approvals[..1], &inputs[..1]).is_err());
        assert!(ingest(&approvals, &[inputs[1], inputs[0]]).is_err());
        assert!(ingest(&approvals, &[inputs[0], &b.as_bytes()[1..]]).is_err());
        for invalid in [
            FIRST.replace("owner/tool", "other/tool"),
            FIRST.replace("per_page=2", "per_page=3"),
            FIRST.replace("page=1", "page=2"),
            FIRST.replace("/tags?", "/releases?"),
            format!("{FIRST}&extra=true"),
        ] {
            let pages = [approval(&invalid, inputs[0]), approval(LAST, inputs[1])];
            assert_eq!(ingest(&pages, &inputs), Err(Denied::InvalidEndpoint));
        }
        assert!(output.is_empty());
    }
}
