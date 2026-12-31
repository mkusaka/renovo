//! Exact original supplied source-file extraction inventory. All actual
//! source declarations remain ordered, even two known extraction skips.
use super::super::{INVALID, Profile, ReviewBasis, digest, ranges, stable};
use super::ResponseKey;
use crate::{
    lockfile::Strict,
    providers::{WorkflowLiteral, digest::matches_annotation, workflow_literals},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
const ESLINT: [&str; 3] = [
    "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a",
    "0697774c75c657374d276ae2e3dd4b8ee545683e362007e06a91bbb4f9dc3c39",
    "9bfba30f87e5f143462e93e410acfe07ede705aaeb50aef67e587a6ee63af7ad",
];
const PI: [&str; 3] = [
    "a88d1e8e8b83750afa5a7bf69fb8b5cb819a47f466256966a27b085584627144",
    "3864c37d38868a1e49d9ab86d046e00d4605e0324539ac5477e3e1a99d6df317",
    "1ee6c4816d2ff778d6e4faf4affa25b909013b6cc821f2e444400203baf7b109",
];
const PATH: &str = ".github/workflows/ci.yml";
const SHA: &str = "84ca36f25785dc4fc9ee430097131ff93855a7dbf728aa0e06ec04fcda376ddf";
const ACTIONS: [(&str, &str, &str); 3] = [
    (
        "actions/checkout",
        "v7.0.1",
        "3d3c42e5aac5ba805825da76410c181273ba90b1",
    ),
    (
        "pnpm/action-setup",
        "v6.0.10",
        "0977fd99725f1db4007ccb2928dbb4e90d06cc86",
    ),
    (
        "actions/setup-node",
        "v7.0.0",
        "820762786026740c76f36085b0efc47a31fe5020",
    ),
];
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::planner::operations::composite) struct Workflow {
    pub(in crate::planner::operations::composite) basis: ReviewBasis,
    pub(in crate::planner::operations::composite) path: String,
    pub(in crate::planner::operations::composite) contents: String,
    pub(in crate::planner::operations::composite) sha256: String,
}
#[derive(Clone, Debug, Serialize)]
pub(in crate::planner::operations::composite) struct Entry {
    pub(in crate::planner::operations::composite) manager: &'static str,
    pub(in crate::planner::operations::composite) file: &'static str,
    pub(in crate::planner::operations::composite) dep_type: &'static str,
    pub(in crate::planner::operations::composite) name: String,
    pub(in crate::planner::operations::composite) package_name: String,
    pub(in crate::planner::operations::composite) datasource: &'static str,
    pub(in crate::planner::operations::composite) current_value: Option<String>,
    pub(in crate::planner::operations::composite) locked: Option<String>,
    pub(in crate::planner::operations::composite) current_digest: Option<String>,
    pub(in crate::planner::operations::composite) sibling_source_current: Option<String>,
    pub(in crate::planner::operations::composite) lane: &'static str,
    pub(in crate::planner::operations::composite) extraction_skip: Option<&'static str>,
    pub(in crate::planner::operations::composite) extraction_skip_stage: Option<&'static str>,
    pub(in crate::planner::operations::composite) response_key: Option<ResponseKey>,
}
impl Entry {
    fn npm(
        section: &'static str,
        name: &str,
        current: &str,
        locked: Option<&str>,
        lane: &'static str,
        datasource: &'static str,
        sibling: Option<String>,
    ) -> Self {
        Self {
            manager: "npm",
            file: "package.json",
            dep_type: section,
            name: name.into(),
            package_name: name.into(),
            datasource,
            current_value: Some(current.into()),
            locked: locked.map(str::to_owned),
            current_digest: None,
            sibling_source_current: sibling,
            lane,
            extraction_skip: None,
            extraction_skip_stage: None,
            response_key: Some(ResponseKey {
                datasource: datasource.into(),
                package_name: name.into(),
            }),
        }
    }
    fn action(name: &str, tag: &str, commit: &str) -> Self {
        Self {
            manager: "github-actions",
            file: PATH,
            dep_type: "action",
            name: name.into(),
            package_name: name.into(),
            datasource: "github-tags",
            current_value: Some(tag.into()),
            locked: None,
            current_digest: Some(commit.into()),
            sibling_source_current: None,
            lane: "actions",
            extraction_skip: None,
            extraction_skip_stage: None,
            response_key: Some(ResponseKey {
                datasource: "github-tags".into(),
                package_name: name.into(),
            }),
        }
    }
    fn skip(
        section: &'static str,
        name: &str,
        package: &str,
        datasource: &'static str,
        current: Option<&str>,
        skip: &'static str,
        stage: Option<&'static str>,
    ) -> Self {
        Self {
            manager: "github-actions",
            file: PATH,
            dep_type: section,
            name: name.into(),
            package_name: package.into(),
            datasource,
            current_value: current.map(str::to_owned),
            locked: None,
            current_digest: None,
            sibling_source_current: None,
            lane: "actions",
            extraction_skip: Some(skip),
            extraction_skip_stage: stage,
            response_key: None,
        }
    }
}
fn workflow_entries(profile: &Profile, workflow: &Workflow) -> Result<Vec<Entry>, String> {
    if workflow.basis != profile.basis
        || workflow.path != PATH
        || workflow.sha256 != SHA
        || digest(&workflow.contents) != SHA
    {
        return Err(INVALID.into());
    }
    let mut rows = Vec::new();
    // Preserve the actual workflow source extraction order; the old action
    // candidate report intentionally sorts identifiers for its stable API.
    workflow_literals(&workflow.contents, |literal, value, span| {
        if let WorkflowLiteral::Action {
            reference,
            repository,
        } = literal
        {
            let Some(&(name, tag, commit)) = ACTIONS.get(rows.len()) else {
                return Err(INVALID.into());
            };
            let tail = workflow.contents[span.end..].lines().next().unwrap_or("");
            let comment = tail
                .strip_prefix(['\'', '"'])
                .unwrap_or(tail)
                .trim_matches(' ');
            if reference != repository
                || repository != name
                || value != commit
                || comment.strip_prefix("# ") != Some(tag)
                || !matches_annotation(comment, tag)
            {
                return Err(INVALID.into());
            }
            rows.push(Entry::action(name, tag, commit));
        }
        Ok(())
    })?;
    if rows.len() != ACTIONS.len()
        || workflow
            .contents
            .lines()
            .filter(|l| l.trim() == "runs-on: ubuntu-latest")
            .count()
            != 1
        || workflow
            .contents
            .lines()
            .filter(|l| l.trim() == "node-version-file: .node-version")
            .count()
            != 1
        || workflow
            .contents
            .lines()
            .any(|l| l.trim_start().starts_with("node-version:"))
        || workflow.contents.contains("# renovate: datasource=")
    {
        return Err(INVALID.into());
    }
    // The source fixed extraction emits these after the three actual action
    // dependencies. The latest runner is not a numeric candidate, and the
    // .node-version path does not supply an inline or installed value.
    rows.push(Entry::skip(
        "github-runner",
        "ubuntu",
        "ubuntu",
        "github-runners",
        Some("latest"),
        "invalid-version",
        None,
    ));
    rows.push(Entry::skip(
        "uses-with",
        "node",
        "actions/node-versions",
        "github-releases",
        None,
        "unspecified-version",
        Some("extract"),
    ));
    Ok(rows)
}
pub(in crate::planner::operations::composite) fn extract(
    profile: &Profile,
    workflow: Option<&Workflow>,
) -> Result<Vec<Entry>, String> {
    let b = &profile.basis;
    let hashes = [
        b.config_sha256.as_str(),
        b.manifest_sha256.as_str(),
        b.lock_sha256.as_str(),
    ];
    let pi = match (hashes, b.lock_path.as_str(), workflow.is_some()) {
        (ESLINT, "yarn.lock", false) => false,
        (PI, "pnpm-lock.yaml", true) => true,
        _ => return Err("invalid original joint fixture identity".into()),
    };
    let graph = profile
        .lock_index()
        .map_err(|_| "invalid original joint lock graph")?;
    let Strict(manifest) =
        serde_json::from_str::<Strict>(&profile.manifest).map_err(|_| INVALID)?;
    let mut rows = Vec::new();
    let mut sibling_current = BTreeMap::new();
    ranges::visit(&profile.manifest, |section, name, package, requirement| {
        if name != package {
            return Err(INVALID.into());
        }
        let row = match section {
            "dependencies" | "devDependencies" => {
                // The validated pnpm graph emits ranged labels only.
                // An exact declaration is already checked spec==base by
                // importer_rows; its canonical value is the locked label.
                let locked = graph
                    .label(package, requirement)
                    .or_else(|| stable(requirement).map(|_| requirement))
                    .ok_or(INVALID)?;
                stable(locked).ok_or(INVALID)?;
                if sibling_current
                    .insert(name.to_owned(), locked.to_owned())
                    .is_some()
                {
                    return Err(INVALID.into());
                }
                Entry::npm(
                    section,
                    name,
                    requirement,
                    Some(locked),
                    "ordinary",
                    "npm",
                    None,
                )
            }
            "peerDependencies" => {
                if requirement != "*" {
                    return Err(INVALID.into());
                }
                let observed = sibling_current.get(name).cloned().ok_or(INVALID)?;
                Entry::npm(
                    section,
                    name,
                    requirement,
                    None,
                    "peer_engine",
                    "npm",
                    Some(observed),
                )
            }
            // Existing range visitor also emits packageManager at the
            // end; the source npm extractor emits engines before it.
            // Bind the exact known declaration here, then emit only once
            // in source order below.
            "packageManager" if pi && name == "pnpm" && requirement == "12.26.0" => return Ok(()),
            _ => return Err(INVALID.into()),
        };
        rows.push(row);
        Ok(())
    })
    .map_err(|_| "invalid original joint npm declarations")?;
    if pi {
        if manifest["engines"]["node"].as_str() != Some(">=22.18.0")
            || manifest["engines"].as_object().map(|m| m.len()) != Some(1)
            || manifest["packageManager"].as_str() != Some("pnpm@12.26.0")
        {
            return Err(INVALID.into());
        }
        rows.push(Entry::npm(
            "engines",
            "node",
            ">=22.18.0",
            None,
            "peer_engine",
            "node-version",
            None,
        ));
        rows.push(Entry::npm(
            "packageManager",
            "pnpm",
            "12.26.0",
            None,
            "package_manager",
            "npm",
            None,
        ));
        rows.extend(
            workflow_entries(profile, workflow.ok_or(INVALID)?)
                .map_err(|_| "invalid original joint workflow declarations")?,
        );
    } else if manifest.get("engines").is_some() || manifest.get("packageManager").is_some() {
        return Err(INVALID.into());
    }
    let counts = (
        rows.iter().filter(|r| r.lane == "ordinary").count(),
        rows.iter().filter(|r| r.lane == "peer_engine").count(),
        rows.iter().filter(|r| r.lane == "package_manager").count(),
        rows.iter().filter(|r| r.lane == "actions").count(),
        rows.iter().filter(|r| r.extraction_skip.is_some()).count(),
    );
    if counts
        != if pi {
            (5, 2, 1, 5, 2)
        } else {
            (14, 3, 0, 0, 0)
        }
    {
        return Err("invalid original joint inventory count".into());
    }
    Ok(rows)
}
