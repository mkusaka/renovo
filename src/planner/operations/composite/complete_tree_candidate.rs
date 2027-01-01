//! Typed internal boundary for the original complete-tree candidate lanes.
//! Source metadata and occurrence identity are never operation authority.
//! Until the full coordinator is connected this draft module is unregistered.
pub(super) mod response;
mod root;
use super::{SourceContext, complete_tree_source::Entry, groups};
use serde::Serialize;

#[derive(Clone, Debug)]
pub(super) struct SourceBranch {
    pub(super) name: String,
    pub(super) group_name: Option<String>,
    pub(super) group_slug: Option<String>,
    pub(super) automerge: bool,
    pub(super) platform_automerge: bool,
    pub(super) automerge_type: groups::MergeType,
    pub(super) minimum_group_size: usize,
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Proposal {
    pub(super) manager: &'static str,
    pub(super) file: String,
    pub(super) dep_type: Option<String>,
    pub(super) name: Option<String>,
    #[serde(rename = "type")]
    pub(super) kind: &'static str,
    pub(super) bucket: Option<&'static str>,
    pub(super) current_value: Option<String>,
    pub(super) current_version: Option<String>,
    pub(super) current_digest: Option<String>,
    pub(super) release: Option<String>,
    pub(super) value: Option<String>,
    pub(super) digest: Option<String>,
    pub(super) pending: bool,
    pub(super) pending_versions: Vec<String>,
    pub(super) lockfile_update: bool,
    pub(super) source_is_bump: bool,
    pub(super) replace_position: Option<usize>,
    pub(super) replace_string: Option<String>,
    pub(super) new_name: Option<String>,
    pub(super) new_package_name: Option<String>,
    pub(super) replacement_name: Option<String>,
    pub(super) replacement_version: Option<String>,
    pub(super) datasource: Option<String>,
    pub(super) source_url: Option<String>,
    pub(super) source_branch_name: String,
    pub(super) source_group_name: Option<String>,
    pub(super) source_group_slug: Option<String>,
    pub(super) source_automerge: bool,
    pub(super) source_platform_automerge: bool,
    pub(super) source_automerge_type: groups::MergeType,
    pub(super) source_minimum_group_size: usize,
    // Source replace_position may be null even when native identified an
    // actual distinct literal. Ordinal identifies that incoming occurrence.
    pub(super) occurrence_ordinal: Option<usize>,
    pub(super) native_literal_offset: Option<usize>,
    pub(super) executable: bool,
}

impl Proposal {
    /// Initialize immutable occurrence identity and required source branch
    /// facts. The candidate lane fills target value/digest/release/bucket,
    /// pending list and any typed replacement before returning a review.
    pub(super) fn for_occurrence(
        row: &Entry,
        source: &SourceContext,
        current_version: Option<String>,
        kind: &'static str,
        branch: SourceBranch,
    ) -> Self {
        Self {
            manager: row.manager,
            file: row.file.clone(),
            dep_type: row.dep_type.map(str::to_owned),
            name: Some(row.name.clone()),
            kind,
            bucket: None,
            current_value: row.current_value.clone(),
            current_version,
            current_digest: row.current_digest.clone(),
            release: None,
            value: None,
            digest: None,
            pending: false,
            pending_versions: vec![],
            lockfile_update: false,
            source_is_bump: false,
            replace_position: row.file_replace_position,
            replace_string: row.replace_string.clone(),
            new_name: None,
            new_package_name: None,
            replacement_name: None,
            replacement_version: None,
            datasource: Some(row.datasource.clone()),
            source_url: source.url().map(str::to_owned),
            source_branch_name: branch.name,
            source_group_name: branch.group_name,
            source_group_slug: branch.group_slug,
            source_automerge: branch.automerge,
            source_platform_automerge: branch.platform_automerge,
            source_automerge_type: branch.automerge_type,
            source_minimum_group_size: branch.minimum_group_size,
            occurrence_ordinal: Some(row.ordinal),
            native_literal_offset: row.native_literal_offset,
            executable: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub(super) struct OccurrenceReview {
    pub(super) manager: &'static str,
    pub(super) file: String,
    pub(super) ordinal: usize,
    pub(super) name: String,
    pub(super) source_current: Option<String>,
    pub(super) source_skip_reason: Option<&'static str>,
    pub(super) complete: bool,
    pub(super) hold_reason: Option<&'static str>,
    pub(super) proposals: Vec<Proposal>,
}
impl OccurrenceReview {
    pub(super) fn reviewed(
        row: &Entry,
        source_current: Option<String>,
        source_skip_reason: Option<&'static str>,
        proposals: Vec<Proposal>,
    ) -> Self {
        Self {
            manager: row.manager,
            file: row.file.clone(),
            ordinal: row.ordinal,
            name: row.name.clone(),
            source_current,
            source_skip_reason,
            complete: true,
            hold_reason: None,
            proposals,
        }
    }
    pub(super) fn held(row: &Entry, reason: &'static str) -> Self {
        Self {
            manager: row.manager,
            file: row.file.clone(),
            ordinal: row.ordinal,
            name: row.name.clone(),
            source_current: None,
            source_skip_reason: None,
            complete: false,
            hold_reason: Some(reason),
            proposals: vec![],
        }
    }
}

/// Internal facts from the existing root adapters, preserving source current
/// and source skip even when a dependency emits no candidate.
pub(super) struct RootFact {
    pub(super) dep_type: &'static str,
    pub(super) name: String,
    pub(super) source_current: Option<String>,
    pub(super) source_skip_reason: Option<&'static str>,
    pub(super) complete: bool,
}

pub(super) mod membership;
mod nodenv;
mod regex_lane;
use super::{
    INVALID, MAX_RELEASES, MAX_SECONDS, Origin, Profile, ReviewBasis,
    complete_tree_action::{ActionPolicy, review_action, review_docker},
    complete_tree_source, fingerprint, intent,
    joint_source::{EvidenceStatus, ResponseKey, ResponseReview, inventory},
    release_metadata,
};
use response::{Response, ResponseRow};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const TREE_FIXTURE_SHA: &str = "5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    extraction: complete_tree_source::Request,
    observed: Observed,
    trusted: Trusted,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    tree_fixture_sha256: String,
    origin: Origin,
    now: u64,
    responses: Vec<ResponseRow>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    policy: intent::Trusted,
    tree_fixture_sha256: String,
    max_response_age_seconds: u64,
}

struct Normalized {
    extraction: complete_tree_source::Report,
    profile: Profile,
    workflow: Option<inventory::Workflow>,
    origin: Origin,
    now: u64,
    trusted: intent::Trusted,
    max_response_age_seconds: u64,
    responses: BTreeMap<ResponseKey, ResponseRow>,
    reviews: BTreeMap<ResponseKey, ResponseReview>,
    node_index_projection: Option<response::NodeProjection>,
    observation_sha256: String,
    trusted_sha256: String,
    complete_responses: bool,
}
fn response_key(row: &Entry) -> ResponseKey {
    ResponseKey {
        datasource: row.datasource.clone(),
        package_name: row.package_name.clone(),
    }
}
impl Request {
    pub(super) fn whole_lifecycle_context(
        &self,
    ) -> Result<(String, super::maintenance_branch::Report), String> {
        Ok((
            self.extraction.profile.config.clone(),
            super::maintenance_branch::review_same_source(
                &self.extraction.profile,
                self.observed.origin,
                self.observed.now,
                &self.trusted.policy,
            )?,
        ))
    }

    fn normalize(mut self) -> Result<(Normalized, BTreeMap<String, String>), String> {
        if self.schema != 1
            || self.observed.basis != self.extraction.profile.basis
            || self.trusted.policy.basis != self.extraction.profile.basis
            || self.observed.tree_fixture_sha256 != TREE_FIXTURE_SHA
            || self.trusted.tree_fixture_sha256 != TREE_FIXTURE_SHA
            || self.observed.now > MAX_SECONDS
            || self.trusted.max_response_age_seconds > MAX_SECONDS
        {
            return Err(INVALID.into());
        }
        self.trusted.policy.normalize(&self.extraction.profile)?;
        let (extraction, files) = complete_tree_source::inspect_with_files(self.extraction.clone())
            .map_err(|_| "invalid complete-tree candidate extraction evidence")?;
        let expected = extraction
            .inventory
            .iter()
            .filter(|r| r.lookup_eligible)
            .map(response_key)
            .collect::<BTreeSet<_>>();
        if self.observed.responses.len() > expected.len() {
            return Err("invalid complete-tree candidate response count".into());
        }
        self.observed.responses.sort_by(|a, b| a.key.cmp(&b.key));
        let mut seen = BTreeSet::new();
        let mut total = 0;
        let mut projected_index = None;
        for row in &self.observed.responses {
            if !expected.contains(&row.key) || !seen.insert(row.key.clone()) {
                return Err("invalid complete-tree candidate response identity".into());
            }
            // One shared Node response can feed both npm and nodenv.
            // Verify the same shape and aggregate limits as a supplied
            // normalized response, while retaining the raw input below.
            let checked = if let Some(pair) = row.project_node_index(self.observed.now)? {
                &projected_index.insert(pair).0
            } else {
                row
            };
            total += checked
                .check()
                .map_err(|_| "invalid complete-tree candidate response shape")?;
            if total > MAX_RELEASES {
                return Err(INVALID.into());
            }
        }
        let observation_sha256 = fingerprint(&self.observed)?;
        let trusted_sha256 = fingerprint(&self.trusted)?;
        let mut responses = self
            .observed
            .responses
            .into_iter()
            .map(|r| (r.key.clone(), r))
            .collect::<BTreeMap<_, _>>();
        let mut reviews = BTreeMap::new();
        let mut complete = true;
        for key in expected {
            let review = match responses.get(&key) {
                Some(row) => {
                    row.review(self.observed.now, self.trusted.max_response_age_seconds)?
                }
                None => ResponseReview {
                    key: key.clone(),
                    source_status: "missing",
                    source_url: None,
                    response_sha256: None,
                    observed_at: None,
                    age_seconds: None,
                    status: EvidenceStatus::HeldMissingResponse,
                    actual_registry_verified: false,
                },
            };
            complete &= review.status == EvidenceStatus::ReviewedFinite;
            reviews.insert(key, review);
        }
        // Only the candidate consumers see the derived releases. Both
        // hashes above bind the original supplied index string.
        let node_index_projection = projected_index.map(|(row, projection)| {
            responses.insert(row.key.clone(), row);
            projection
        });
        Ok((
            Normalized {
                extraction,
                profile: self.extraction.profile,
                workflow: self.extraction.workflow,
                origin: self.observed.origin,
                now: self.observed.now,
                trusted: self.trusted.policy,
                max_response_age_seconds: self.trusted.max_response_age_seconds,
                responses,
                reviews,
                node_index_projection,
                observation_sha256,
                trusted_sha256,
                complete_responses: complete,
            },
            files,
        ))
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    scope: &'static str,
    pub(super) basis: ReviewBasis,
    tree_fixture_sha256: &'static str,
    origin: Origin,
    now: u64,
    pub(super) observation_sha256: String,
    pub(super) trusted_sha256: String,
    pub(super) extraction: complete_tree_source::Report,
    responses: Vec<ResponseReview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    node_index_projection: Option<response::NodeProjection>,
    pub(super) occurrence_reviews: Vec<OccurrenceReview>,
    pub(super) flattened: Vec<Proposal>,
    pub(super) branches: Vec<membership::Branch>,
    membership_drops: Vec<membership::Drop>,
    pub(super) finite_complete_tree_source_candidate_complete: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    actual_registry_verified: bool,
    artifact_complete: bool,
    executable: bool,
}

impl Normalized {
    fn fresh(&self, row: &Entry) -> Option<&ResponseRow> {
        let key = response_key(row);
        if self.reviews.get(&key)?.status != EvidenceStatus::ReviewedFinite {
            return None;
        }
        self.responses.get(&key)
    }
    fn release(&self, row: &Entry) -> (SourceContext, release_metadata::Response) {
        if let Some(entry) = self.fresh(row)
            && let Response::Releases { response } = &entry.response
        {
            return (entry.source.clone(), response.clone());
        }
        (
            SourceContext::Unobserved,
            release_metadata::Response::Unobserved,
        )
    }
    fn evaluate(self) -> Result<Report, String> {
        let mut root = root::evaluate(
            root::Input {
                profile: &self.profile,
                workflow: self.workflow.as_ref(),
                origin: self.origin,
                now: self.now,
                trusted: &self.trusted,
                max_response_age_seconds: self.max_response_age_seconds,
                rows: &self.extraction.inventory,
            },
            |r| self.release(r),
        )
        .map_err(|_| "invalid complete-tree internal root candidate stage")?;
        let action_policy =
            ActionPolicy::new(&self.profile).map_err(|_| "invalid complete-tree action policy")?;
        let nodenv_policy = nodenv::NodenvPolicy::new(&self.profile)
            .map_err(|_| "invalid complete-tree nodenv policy")?;
        let regex_policy = if self.workflow.is_some() {
            Some(
                regex_lane::RegexPolicy::new(&self.profile)
                    .map_err(|_| "invalid complete-tree regex policy")?,
            )
        } else {
            None
        };
        let mut flattened = vec![];
        let mut reviews = vec![];
        for row in &self.extraction.inventory {
            if row.manager == "regex" && !root.maintenance.is_empty() {
                flattened.append(&mut root.maintenance);
            }
            let review = if let Some(reason) = row.extraction_skip {
                OccurrenceReview::reviewed(row, None, Some(reason), vec![])
            } else if row.manager == "npm" {
                root.by_occurrence.remove(&row.ordinal).ok_or(INVALID)?
            } else if let Some(entry) = self.fresh(row) {
                match (row.manager, row.datasource.as_str(), &entry.response) {
                    ("github-actions", "github-tags", Response::ActionTags { response }) => {
                        review_action(&action_policy, row, &entry.source, response, self.now)
                            .map_err(|_| "invalid complete-tree action candidate")?
                    }
                    ("github-actions", "docker", Response::DockerTags { response }) => {
                        review_docker(&action_policy, row, &entry.source, response, self.now)
                            .map_err(|_| "invalid complete-tree Docker candidate")?
                    }
                    ("nodenv", "node-version", Response::Releases { response }) => {
                        nodenv::review(&nodenv_policy, row, &entry.source, response, self.now)
                            .map_err(|_| "invalid complete-tree nodenv candidate")?
                    }
                    ("regex", "github-releases", Response::Releases { response }) => {
                        regex_lane::review(
                            regex_policy.as_ref().ok_or(INVALID)?,
                            row,
                            &entry.source,
                            response,
                            self.now,
                        )
                        .map_err(|_| "invalid complete-tree regex candidate")?
                    }
                    _ => {
                        OccurrenceReview::held(row, "held_unsupported_complete_tree_candidate_lane")
                    }
                }
            } else {
                OccurrenceReview::held(row, "held_complete_tree_response_evidence")
            };
            if review.manager != row.manager
                || review.file != row.file
                || review.ordinal != row.ordinal
                || review.name != row.name
            {
                return Err(INVALID.into());
            }
            if review.proposals.iter().any(|p| {
                p.manager != row.manager
                    || p.file != row.file
                    || p.occurrence_ordinal != Some(row.ordinal)
                    || p.name.as_deref() != Some(row.name.as_str())
                    || p.executable
                    || p.source_branch_name.is_empty()
                    || p.value.is_none()
            }) {
                return Err("invalid complete-tree internal proposal identity".into());
            }
            flattened.extend(review.proposals.iter().cloned());
            reviews.push(review);
        }
        flattened.append(&mut root.maintenance);
        if !root.by_occurrence.is_empty() {
            return Err(INVALID.into());
        }
        let (branches, membership_drops, membership_complete) = membership::evaluate(&flattened);
        let finite_complete_tree_source_candidate_complete = self.complete_responses
            && root.complete
            && membership_complete
            && reviews.iter().all(|r| r.complete);
        Ok(Report {
            schema: 1,
            scope: "original_fixed_complete_tree_source_candidate_review",
            basis: self.profile.basis,
            tree_fixture_sha256: TREE_FIXTURE_SHA,
            origin: self.origin,
            now: self.now,
            observation_sha256: self.observation_sha256,
            trusted_sha256: self.trusted_sha256,
            extraction: self.extraction,
            responses: self.reviews.into_values().collect(),
            node_index_projection: self.node_index_projection,
            occurrence_reviews: reviews,
            flattened,
            branches,
            membership_drops,
            finite_complete_tree_source_candidate_complete,
            full_config_supported: false,
            full_repository_plan: false,
            actual_registry_verified: false,
            artifact_complete: false,
            executable: false,
        })
    }
}

pub fn inspect(request: Request) -> Result<Report, String> {
    request.normalize()?.0.evaluate()
}

/// Recompute candidate membership from original request and return only the
/// original byte-bound files already checked by full-tree extraction.
pub(super) fn inspect_with_files(
    request: Request,
) -> Result<(Report, BTreeMap<String, String>), String> {
    let (normalized, files) = request.normalize()?;
    Ok((normalized.evaluate()?, files))
}
