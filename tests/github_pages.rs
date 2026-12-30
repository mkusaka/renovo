//! Integration from independently pinned GitHub receipts into normal planning.
#![forbid(unsafe_code)]
use renovo::{
    Dependency,
    isolation::{
        github_pages::{Approval, insert},
        lookup::check_route,
    },
    planner::plan_with_diagnostics,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[test]
fn planner_receives_the_last_page_without_granting_live_pagination() {
    let first = "https://api.github.com/repos/owner/tool/tags?per_page=2&page=1";
    let last = "https://api.github.com/repos/owner/tool/tags?per_page=2&page=2";
    let first_reply = format!(
        "HTTP/2 200\r\nLink: <{last}>; rel=\"next\"\r\n\r\n[{{\"name\":\"v1.1.0\"}},{{\"name\":\"v1.0.0\"}}]200"
    );
    let last_reply =
        format!("HTTP/2 200\r\nLink: <{first}>; rel=\"prev\"\r\n\r\n[{{\"name\":\"v1.2.3\"}}]200");
    let approvals = [
        Approval {
            url: first,
            sha256: Sha256::digest(first_reply.as_bytes()).into(),
        },
        Approval {
            url: last,
            sha256: Sha256::digest(last_reply.as_bytes()).into(),
        },
    ];
    let mut releases = BTreeMap::new();
    insert(
        &mut releases,
        "github-tags",
        "owner/tool",
        2,
        &approvals,
        &[first_reply.as_bytes(), last_reply.as_bytes()],
    )
    .unwrap();
    let dep = Dependency {
        manager: "github-actions".into(),
        file: ".github/workflows/test.yml".into(),
        name: "owner/tool".into(),
        datasource: "github-tags".into(),
        current: "v1.0.0".into(),
    };
    let (groups, warnings) = plan_with_diagnostics("{}", &[dep], &releases).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates[0].next, "v1.2.3");
    let scope = serde_json::json!({
        "repository":"org/project","workspace":".github/workflows","manager":"github-actions",
        "datasource":"github-tags","package":"owner/tool"
    });
    for mode in ["public", "bearer"] {
        for (endpoint, allowed) in [
            ("https://api.github.com/repos/owner/tool/tags", true),
            (first, false),
            (last, false),
        ] {
            let route = serde_json::json!({
                "job":scope,"grant":{"scope":scope,"endpoint":endpoint,"ttl_seconds":20,"mode":mode}
            });
            assert_eq!(check_route(route.to_string().as_bytes()).is_ok(), allowed);
        }
    }
}
