//! Common typed input of the fixed original fixture source joint review.
//! This draft derives the full extraction inventory and binds one response
//! per datasource/package, one clock and independent trusted policy. Stage
//! adapters are intentionally internal, never serialized claimed results.
pub(super) mod inventory;
pub(super) mod model;
use super::{
    INVALID, MAX_RELEASES, MAX_SECONDS, Origin, Profile, ReviewBasis, SourceContext, fingerprint,
    intent, nullable, release_metadata,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    profile: Profile,
    workflow: Option<inventory::Workflow>,
    observed: Observed,
    trusted: Trusted,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    #[serde(deserialize_with = "nullable")]
    workflow_sha256: Option<String>,
    origin: Origin,
    now: u64,
    responses: Vec<ResponseEntry>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    policy: intent::Trusted,
    #[serde(deserialize_with = "nullable")]
    workflow_sha256: Option<String>,
    max_response_age_seconds: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResponseKey {
    pub(super) datasource: String,
    pub(super) package_name: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Response {
    Releases {
        response: release_metadata::Response,
    },
    ActionTags {
        response: ActionResponse,
    },
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum ActionResponse {
    Unobserved,
    Observed {
        observed_at: u64,
        raw_releases: Vec<ActionRelease>,
    },
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ActionRelease {
    pub(super) tag: String,
    pub(super) digest: String,
    #[serde(deserialize_with = "nullable")]
    pub(super) published: Option<u64>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResponseEntry {
    pub(super) key: ResponseKey,
    pub(super) source: SourceContext,
    pub(super) response: Response,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EvidenceStatus {
    ReviewedFinite,
    HeldUnobservedResponse,
    HeldUnobservedSource,
    HeldAbsentSource,
    HeldFutureResponse,
    HeldStaleResponse,
    HeldMissingResponse,
}
#[derive(Debug, Serialize)]
pub(super) struct ResponseReview {
    pub(super) key: ResponseKey,
    pub(super) source_status: &'static str,
    pub(super) source_url: Option<String>,
    pub(super) response_sha256: Option<String>,
    pub(super) observed_at: Option<u64>,
    pub(super) age_seconds: Option<u64>,
    pub(super) status: EvidenceStatus,
    pub(super) actual_registry_verified: bool,
}
fn exact_digest(value: &str) -> bool {
    value.len() == 40
        && value.bytes().any(|c| c != b'0')
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
impl ResponseEntry {
    fn check(&self) -> Result<usize, String> {
        if let Some(url) = self.source.url() {
            crate::planner::validate_source(url)?;
        }
        match (&self.response, self.key.datasource.as_str()) {
            (Response::Releases { response }, "npm" | "node-version") => {
                let release_metadata::Response::Observed {
                    observed_at,
                    latest,
                    raw_releases,
                } = response
                else {
                    return Ok(0);
                };
                if *observed_at > MAX_SECONDS
                    || latest.label().is_some_and(|v| v.len() > 256)
                    || raw_releases.len() > MAX_RELEASES
                {
                    return Err(INVALID.into());
                }
                let mut distinct = BTreeSet::new();
                if raw_releases.iter().any(|r| {
                    r.version.len() > 256
                        || r.published.is_some_and(|ts| ts > MAX_SECONDS)
                        || !distinct.insert(r.version.as_str())
                }) {
                    return Err(INVALID.into());
                }
                Ok(raw_releases.len())
            }
            (Response::ActionTags { response }, "github-tags") => {
                let ActionResponse::Observed {
                    observed_at,
                    raw_releases,
                } = response
                else {
                    return Ok(0);
                };
                let mut distinct = BTreeSet::new();
                if *observed_at > MAX_SECONDS
                    || raw_releases.len() > MAX_RELEASES
                    || raw_releases.iter().any(|r| {
                        r.tag.len() > 256
                            || r.published.is_some_and(|ts| ts > MAX_SECONDS)
                            || !distinct.insert(r.tag.as_str())
                            || !exact_digest(&r.digest)
                    })
                {
                    return Err(INVALID.into());
                }
                Ok(raw_releases.len())
            }
            _ => Err(INVALID.into()),
        }
    }
    fn observed_at(&self) -> Option<u64> {
        match &self.response {
            Response::Releases {
                response: release_metadata::Response::Observed { observed_at, .. },
            }
            | Response::ActionTags {
                response: ActionResponse::Observed { observed_at, .. },
            } => Some(*observed_at),
            _ => None,
        }
    }
    fn review(&self, now: u64, max_age: u64) -> Result<ResponseReview, String> {
        let observed_at = self.observed_at();
        let age = observed_at.and_then(|t| now.checked_sub(t));
        let status = if observed_at.is_none() {
            EvidenceStatus::HeldUnobservedResponse
        } else if age.is_none() {
            EvidenceStatus::HeldFutureResponse
        } else if age.is_some_and(|a| a > max_age) {
            EvidenceStatus::HeldStaleResponse
        } else if matches!(self.source, SourceContext::Unobserved) {
            EvidenceStatus::HeldUnobservedSource
        } else if self.source.url().is_none() {
            EvidenceStatus::HeldAbsentSource
        } else {
            EvidenceStatus::ReviewedFinite
        };
        Ok(ResponseReview {
            key: self.key.clone(),
            source_status: self.source.status(),
            source_url: self.source.url().map(str::to_owned),
            response_sha256: Some(fingerprint(self)?),
            observed_at,
            age_seconds: age,
            status,
            actual_registry_verified: false,
        })
    }
}
/// Normalize a source observation without any caller-supplied stage output.
/// Response list ordering is immaterial, raw ordered release rows retained.
struct Normalized {
    profile: Profile,
    workflow: Option<inventory::Workflow>,
    origin: Origin,
    now: u64,
    inventory: Vec<inventory::Entry>,
    responses: BTreeMap<ResponseKey, ResponseEntry>,
    reviews: BTreeMap<ResponseKey, ResponseReview>,
    trusted: intent::Trusted,
    max_response_age_seconds: u64,
    observation_sha256: String,
    trusted_sha256: String,
    complete_response_inventory: bool,
}
impl Request {
    fn normalize(mut self) -> Result<Normalized, String> {
        if self.schema != 1
            || self.observed.basis != self.profile.basis
            || self.trusted.policy.basis != self.profile.basis
            || self.observed.now > MAX_SECONDS
            || self.trusted.max_response_age_seconds > MAX_SECONDS
        {
            return Err(INVALID.into());
        }
        let workflow_sha = self.workflow.as_ref().map(|w| w.sha256.as_str());
        if self.observed.workflow_sha256.as_deref() != workflow_sha
            || self.trusted.workflow_sha256.as_deref() != workflow_sha
        {
            return Err(INVALID.into());
        }
        self.trusted
            .policy
            .normalize(&self.profile)
            .map_err(|_| "invalid original joint trusted policy")?;
        let inventory = inventory::extract(&self.profile, self.workflow.as_ref())?;
        let expected = inventory
            .iter()
            .filter_map(|row| row.response_key.clone())
            .collect::<BTreeSet<_>>();
        if self.observed.responses.len() > expected.len() {
            return Err(INVALID.into());
        }
        self.observed.responses.sort_by(|a, b| a.key.cmp(&b.key));
        let mut recorded = BTreeSet::new();
        let mut total = 0;
        for entry in &self.observed.responses {
            if !expected.contains(&entry.key) || !recorded.insert(entry.key.clone()) {
                return Err("invalid original joint response identity".into());
            }
            total += entry
                .check()
                .map_err(|_| "invalid original joint response shape")?;
            if total > MAX_RELEASES {
                return Err(INVALID.into());
            }
        }
        let observation_sha256 = fingerprint(&self.observed)?;
        let trusted_sha256 = fingerprint(&self.trusted)?;
        let now = self.observed.now;
        let max_age = self.trusted.max_response_age_seconds;
        let responses = self
            .observed
            .responses
            .into_iter()
            .map(|response| (response.key.clone(), response))
            .collect::<BTreeMap<_, _>>();
        let mut reviews = BTreeMap::new();
        let mut complete = true;
        for key in expected {
            let review = match responses.get(&key) {
                Some(entry) => entry.review(now, max_age)?,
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
        Ok(Normalized {
            profile: self.profile,
            workflow: self.workflow,
            origin: self.observed.origin,
            now,
            inventory,
            responses,
            reviews,
            trusted: self.trusted.policy,
            max_response_age_seconds: max_age,
            observation_sha256,
            trusted_sha256,
            complete_response_inventory: complete,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    scope: &'static str,
    basis: ReviewBasis,
    origin: Origin,
    now: u64,
    observation_sha256: String,
    trusted_sha256: String,
    workflow_sha256: Option<String>,
    inventory: Vec<inventory::Entry>,
    responses: Vec<ResponseReview>,
    stage_completeness: BTreeMap<&'static str, bool>,
    flattened: Vec<model::Member>,
    branches: Vec<model::Branch>,
    membership_drops: Vec<model::Drop>,
    finite_original_supplied_source_scope_complete: bool,
    actual_registry_verified: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    artifact_complete: bool,
    executable: bool,
}

impl Normalized {
    fn release(&self, row: &inventory::Entry) -> (SourceContext, release_metadata::Response) {
        if let Some(key) = &row.response_key
            && let Some(entry) = self.responses.get(key)
            && self.reviews[key].status == EvidenceStatus::ReviewedFinite
            && let Response::Releases { response } = &entry.response
        {
            return (entry.source.clone(), response.clone());
        }
        (
            SourceContext::Unobserved,
            release_metadata::Response::Unobserved,
        )
    }

    fn stages(&self) -> Result<Vec<model::Stage>, String> {
        use super::{action_stage, maintenance_branch, ordinary_source_branch};
        let mut legacy = vec![];
        let mut catalog = vec![];
        let mut peers = vec![];
        let mut actions = vec![];
        let mut package_manager = None;
        for row in &self.inventory {
            match row.lane {
                "ordinary" => {
                    let (source, response) = self.release(row);
                    let current = row.locked.clone().ok_or(INVALID)?;
                    if let release_metadata::Response::Observed { raw_releases, .. } = &response {
                        legacy.push(super::Observation {
                            dep_type: row.dep_type.into(),
                            dep_name: row.name.clone(),
                            current_version: current.clone(),
                            source: source.clone(),
                            releases: raw_releases
                                .iter()
                                .filter(|r| super::stable(&r.version).is_some())
                                .map(|r| super::Release {
                                    version: r.version.clone(),
                                    published: r.published,
                                })
                                .collect(),
                        });
                    }
                    catalog.push(release_metadata::Declaration::bind(
                        row.dep_type.into(),
                        row.name.clone(),
                        current,
                        source,
                        response,
                    ));
                }
                "peer_engine" => {
                    let (source, response) = self.release(row);
                    peers.push((row.clone(), source, response));
                }
                "package_manager" => {
                    if package_manager.replace(self.release(row)).is_some() {
                        return Err(INVALID.into());
                    }
                }
                "actions" if row.extraction_skip.is_none() => {
                    if let Some(key) = &row.response_key
                        && let Some(entry) = self.responses.get(key)
                        && self.reviews[key].status == EvidenceStatus::ReviewedFinite
                        && let Response::ActionTags {
                            response: ActionResponse::Observed { raw_releases, .. },
                        } = &entry.response
                    {
                        actions.push((row.clone(), entry.source.clone(), raw_releases.clone()));
                    }
                }
                "actions" => {}
                _ => return Err(INVALID.into()),
            }
        }
        let observed = super::Observed {
            basis: self.profile.basis.clone(),
            origin: self.origin,
            now: self.now,
            declarations: legacy,
        };
        let source_catalog = release_metadata::Mode::from_joint(
            self.profile.basis.clone(),
            catalog,
            self.max_response_age_seconds,
        );
        let mut stages = vec![
            ordinary_source_branch::inspect_joint(
                self.profile.clone(),
                observed,
                source_catalog,
                self.trusted.clone(),
            )
            .map_err(|_| "invalid original joint ordinary stage")?
            .into_joint(),
            release_metadata::peer_engine::inspect_joint(
                self.profile.clone(),
                self.origin,
                self.trusted.clone(),
                self.max_response_age_seconds,
                self.now,
                peers,
            )
            .map_err(|_| "invalid original joint peer/engine stage")?
            .into_joint(),
            maintenance_branch::inspect_joint(
                self.profile.clone(),
                self.origin,
                self.now,
                self.trusted.clone(),
            )
            .map_err(|_| "invalid original joint maintenance stage")?
            .into_joint(),
        ];
        if let Some((source, response)) = package_manager {
            stages.push(
                release_metadata::package_manager::inspect_joint(
                    self.profile.clone(),
                    self.origin,
                    self.now,
                    source,
                    response,
                    self.trusted.clone(),
                    self.max_response_age_seconds,
                )
                .map_err(|_| "invalid original joint packageManager stage")?
                .into_joint(),
            );
        }
        if let Some(workflow) = &self.workflow {
            stages.push(
                action_stage::inspect_joint(
                    self.profile.clone(),
                    workflow.clone(),
                    self.origin,
                    self.now,
                    self.trusted.clone(),
                    actions,
                )
                .map_err(|_| "invalid original joint action stage")?
                .into_joint()
                .map_err(|_| "invalid original joint action source member")?,
            );
        }
        Ok(stages)
    }

    fn evaluate(self) -> Result<Report, String> {
        let mut stages = self.stages()?;
        let mut stage_completeness = BTreeMap::new();
        let mut by_declaration =
            BTreeMap::<(&'static str, String, String, String), Vec<model::Member>>::new();
        let mut maintenance = vec![];
        for stage in &mut stages {
            if stage_completeness
                .insert(stage.lane, stage.complete)
                .is_some()
            {
                return Err(INVALID.into());
            }
            for member in stage.flattened.drain(..) {
                if stage.lane == "maintenance" {
                    maintenance.push(member);
                } else {
                    let key = (
                        member.manager,
                        member.file.clone(),
                        member.dep_type.clone().ok_or(INVALID)?,
                        member.name.clone().ok_or(INVALID)?,
                    );
                    by_declaration.entry(key).or_default().push(member);
                }
            }
        }
        let mut rows = vec![];
        // Source extraction order, not BTreeMap or isolated stage ordering.
        // Maintenance is emitted after all npm declarations, before actions.
        for row in &self.inventory {
            if row.lane == "actions" && !maintenance.is_empty() {
                rows.extend(maintenance.drain(..).map(|m| (m, "maintenance")));
            }
            if row.extraction_skip.is_some() {
                continue;
            }
            let key = (
                row.manager,
                row.file.to_owned(),
                row.dep_type.to_owned(),
                row.name.clone(),
            );
            if let Some(members) = by_declaration.remove(&key) {
                rows.extend(members.into_iter().map(|m| (m, row.lane)));
            }
        }
        rows.extend(maintenance.into_iter().map(|m| (m, "maintenance")));
        if !by_declaration.is_empty() {
            return Err("invalid original joint stage member identity".into());
        }
        let (branches, membership_drops, branch_complete) = model::branches(&rows);
        let finite_original_supplied_source_scope_complete = self.complete_response_inventory
            && branch_complete
            && stage_completeness.values().all(|&c| c);
        Ok(Report {
            schema: 1,
            scope: "original_supplied_source_joint_review",
            basis: self.profile.basis,
            origin: self.origin,
            now: self.now,
            observation_sha256: self.observation_sha256,
            trusted_sha256: self.trusted_sha256,
            workflow_sha256: self.workflow.map(|w| w.sha256),
            inventory: self.inventory,
            responses: self.reviews.into_values().collect(),
            stage_completeness,
            flattened: rows.into_iter().map(|(m, _)| m).collect(),
            branches,
            membership_drops,
            finite_original_supplied_source_scope_complete,
            actual_registry_verified: false,
            full_config_supported: false,
            full_repository_plan: false,
            artifact_complete: false,
            executable: false,
        })
    }
}

pub fn inspect(request: Request) -> Result<Report, String> {
    request.normalize()?.evaluate()
}
