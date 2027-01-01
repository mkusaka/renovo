//! Read-only policy diagnostics for a supervisor-reviewed action ref.
//! No patch, lookup, grant, branch or permission is returned. A supervisor
//! must bind the supplied metadata and timestamp to the same repository,
//! numeric tag and target commit. The GitHub SHA response alone cannot do so.
use super::{Dependency, TimeContext, Versioning, config, numeric_pin};
use crate::providers::{WorkflowLiteral, digest::Approval, workflow_literals};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Disabled,
    OutsideSchedule,
    MissingTimestamp,
    TooRecent,
    ChecksPassed,
}

/// Describes only one reference. A consumer must still enforce group size
/// and all independent review policies. This never authorizes publication.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    pub update_type: &'static str,
    pub group: String,
    pub minimum_group_size: usize,
    pub minimum_age_seconds: u64,
    pub status: Status,
}

fn component(value: &str) -> bool {
    (1..=255).contains(&value.len())
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

fn identify(
    workflow: &str,
    approved: &Approval<'_>,
    tag: &str,
) -> Result<(Dependency, &'static str), String> {
    let pin = approved.current == tag;
    if pin {
        if workflow.len() > 16 * 1024 * 1024
            || !approved
                .file
                .strip_prefix(".github/workflows/")
                .is_some_and(|file| {
                    component(file) && (file.ends_with(".yml") || file.ends_with(".yaml"))
                })
            || !approved.action.split('/').all(component)
            || !(1..=1024).contains(&approved.occurrences)
            || approved.next.len() != 40
            || !approved
                .next
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || approved.next.bytes().all(|b| b == b'0')
            || <[u8; 32]>::from(Sha256::digest(workflow)) != approved.source_sha256
        {
            return Err("invalid proposed workflow pin".into());
        }
    } else {
        // The existing source-bound substitution checks both IDs and the
        // exact occurrence count. Discard its output before evaluating rules.
        drop(crate::providers::digest::apply(
            approved.file,
            workflow,
            approved,
        )?);
    }
    let mut name = None;
    let mut count = 0;
    workflow_literals(workflow, |literal, value, span| {
        if let WorkflowLiteral::Action {
            repository,
            reference,
        } = literal
            && reference == approved.action
        {
            count += 1;
            let tail = workflow[span.end..].lines().next().unwrap_or("");
            let suffix = tail
                .strip_prefix(['\'', '"'])
                .unwrap_or(tail)
                .trim_matches(' ');
            if value != approved.current
                || if pin {
                    !suffix.is_empty()
                } else {
                    !crate::providers::digest::matches_annotation(suffix, tag)
                }
            {
                return Err("conflicting workflow tag".into());
            }
            name = Some(repository.to_owned());
        }
        Ok(())
    })?;
    if count != approved.occurrences {
        return Err("missing workflow reference".into());
    }
    let dep = Dependency {
        manager: "github-actions".into(),
        datasource: "github-tags".into(),
        file: approved.file.into(),
        name: name.ok_or("missing workflow action")?,
        current: tag.into(),
    };
    Ok((dep, if pin { "pinDigest" } else { "digest" }))
}

/// Review either an annotated SHA moving within its exact version tag
/// (`digest`) or a bare tag whose current resolution would be frozen
/// (`pinDigest`). The latter is a hypothetical pin only. Use the literal
/// ref as `approved.current`. The supervisor supplies a GitHub commit
/// response for this tag and the newest matching release timestamp under
/// `github-digest:owner/repo` → target SHA. Never substitute a commit date.
pub fn review(
    config: &str,
    workflow: &str,
    approved: &Approval<'_>,
    tag: &str,
    metadata: &[u8],
    time: &TimeContext,
) -> Result<Review, String> {
    let (current, _) = tag
        .strip_prefix('v')
        .and_then(numeric_pin)
        .filter(|(_, n)| *n == 3)
        .ok_or("expected a full numeric action tag")?;
    let cfg = config::read(&[config], &BTreeMap::new())?;
    let (dep, kind) = identify(workflow, approved, tag)?;
    let ids = crate::registry::releases_for("github-digest", &dep.name, metadata)?;
    if ids.len() != 1 || ids[0] != approved.next {
        return Err("digest metadata mismatch".into());
    }
    if cfg
        .package_rules
        .iter()
        .any(|r| r.uses_source() || r.match_current_age.is_some())
        || !matches!(
            cfg.versioning(&dep, None, Some("action")),
            Versioning::Semver
        )
        || approved.action.contains("/.github/workflows/")
    {
        return Err("unsupported digest policy context".into());
    }
    let mut policy = cfg.policy(&dep, kind, Some(&current), None, Some("action"));
    if policy.group.is_none() && policy.slug.is_some() {
        let other_kind = match kind {
            "digest" => "pinDigest",
            _ => "digest",
        };
        let sibling = cfg.policy(&dep, other_kind, Some(&current), None, Some("action"));
        policy.discard_unused_slug(sibling.group.and(sibling.slug));
    }
    if policy.range_strategy.is_some() {
        return Err("unsupported action range strategy".into());
    }
    let age = if policy.age.0 == 0 {
        0
    } else {
        policy
            .age
            .0
            .checked_add(policy.buffer.unwrap_or_default().0)
            .ok_or("minimum release age overflow")?
    };
    let local = cfg.manager_zone(&dep.manager);
    let zone = local.or(cfg.timezone).unwrap_or_default();
    let status = if cfg.enabled == Some(false)
        || cfg
            .enabled_managers
            .as_ref()
            .is_some_and(|list| !list.contains(&dep.manager))
        || cfg.ignore_deps.contains(&dep.name)
        || cfg
            .file_scope(&dep)
            .is_none_or(|ignored| ignored.contains(&dep.name))
        || !policy.enabled
        || policy.allowed.is_some_and(|r| !r.matches(&current))
    {
        Status::Disabled
    } else if let Some(schedule) = policy.schedule
        && !schedule.unrestricted()
        && !schedule.permits(Some(zone.clock(time.now)?))?
    {
        Status::OutsideSchedule
    } else if age > 0 {
        match time
            .published
            .get(&format!("github-digest:{}", dep.name))
            .and_then(|map| map.get(approved.next))
        {
            None => Status::MissingTimestamp,
            Some(ts) if time.now.saturating_sub(*ts) < age => Status::TooRecent,
            Some(_) => Status::ChecksPassed,
        }
    } else {
        Status::ChecksPassed
    };
    Ok(Review {
        update_type: kind,
        group: policy.key(&dep, kind)?.label(),
        minimum_group_size: policy.minimum,
        minimum_age_seconds: age,
        status,
    })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    sha: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    config: String,
    workflow: String,
    file: String,
    source_sha256: String,
    action: String,
    current: String,
    next: String,
    occurrences: usize,
    tag: String,
    metadata: Metadata,
    now: u64,
    published: Option<u64>,
}

fn decode(bytes: &[u8]) -> Result<Review, String> {
    let req: Request = serde_json::from_slice(bytes).map_err(|_| "invalid request")?;
    if req.schema != 1
        || req.source_sha256.len() != 64
        || !req
            .source_sha256
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("invalid digest envelope".into());
    }
    let mut source_sha256 = [0; 32];
    for (index, byte) in source_sha256.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&req.source_sha256[index * 2..index * 2 + 2], 16)
            .map_err(|_| "invalid hash")?;
    }
    let approved = Approval {
        file: &req.file,
        source_sha256,
        action: &req.action,
        current: &req.current,
        next: &req.next,
        occurrences: req.occurrences,
    };
    let mut published = BTreeMap::new();
    if let Some(ts) = req.published {
        let mut parts = req.action.split('/');
        let owner = parts.next().ok_or("missing action owner")?;
        let repo = parts.next().ok_or("missing action repo")?;
        published.insert(
            format!("github-digest:{owner}/{repo}"),
            BTreeMap::from([(req.next.clone(), ts)]),
        );
    }
    review(
        &req.config,
        &req.workflow,
        &approved,
        &req.tag,
        &serde_json::to_vec(&req.metadata).map_err(|_| "invalid metadata")?,
        &TimeContext {
            now: req.now,
            published,
        },
    )
}

/// Consume exactly one strict, bounded local snapshot. Errors deliberately
/// exclude repository data, supplied paths, metadata and parser details.
pub fn read_review(input: impl Read) -> Result<Review, &'static str> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    const INVALID: &str = "invalid digest review";
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    input
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > LIMIT {
        return Err(INVALID);
    }
    decode(&bytes).map_err(|_| INVALID)
}
