//! One bounded source response per datasource/package across all actual
//! extracted occurrences. No registry authenticity or operation grant.
use super::super::{
    INVALID, MAX_RELEASES, MAX_SECONDS, SourceContext, fingerprint,
    joint_source::{ActionResponse, EvidenceStatus, ResponseKey, ResponseReview},
    nullable, release_metadata,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Response {
    Releases {
        response: release_metadata::Response,
    },
    ActionTags {
        response: ActionResponse,
    },
    NodeIndex {
        response: NodeIndex,
    },
    DockerTags {
        response: DockerResponse,
    },
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::planner::operations::composite) enum DockerResponse {
    Unobserved,
    Observed {
        observed_at: u64,
        latest: release_metadata::Latest,
        raw_releases: Vec<DockerRelease>,
    },
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::planner::operations::composite) struct DockerRelease {
    pub(in crate::planner::operations::composite) tag: String,
    pub(in crate::planner::operations::composite) digest: String,
    #[serde(deserialize_with = "nullable")]
    pub(in crate::planner::operations::composite) published: Option<u64>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResponseRow {
    pub(super) key: ResponseKey,
    pub(super) source: SourceContext,
    pub(super) response: Response,
}
fn exact_hex(value: &str, width: usize) -> bool {
    value.len() == width
        && value.bytes().any(|b| b != b'0')
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
impl ResponseRow {
    pub(super) fn check(&self) -> Result<usize, String> {
        if let Some(url) = self.source.url() {
            crate::planner::validate_source(url)?;
        }
        let mut seen = BTreeSet::new();
        let invalid_release = |name: &str, published: Option<u64>| {
            name.is_empty() || name.len() > 256 || published.is_some_and(|ts| ts > MAX_SECONDS)
        };
        match (&self.response, self.key.datasource.as_str()) {
            (Response::Releases { response }, "npm" | "node-version" | "github-releases") => {
                let release_metadata::Response::Observed {
                    observed_at,
                    latest,
                    raw_releases,
                } = response
                else {
                    return Ok(0);
                };
                if *observed_at > MAX_SECONDS
                    || latest
                        .label()
                        .is_some_and(|v| v.is_empty() || v.len() > 256)
                    || raw_releases.len() > MAX_RELEASES
                {
                    return Err(INVALID.into());
                }
                if raw_releases.iter().any(|r| {
                    invalid_release(&r.version, r.published) || !seen.insert(r.version.as_str())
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
                if *observed_at > MAX_SECONDS
                    || raw_releases.len() > MAX_RELEASES
                    || raw_releases.iter().any(|r| {
                        invalid_release(&r.tag, r.published)
                            || !seen.insert(r.tag.as_str())
                            || !exact_hex(&r.digest, 40)
                    })
                {
                    return Err(INVALID.into());
                }
                Ok(raw_releases.len())
            }
            (Response::DockerTags { response }, "docker") => {
                let DockerResponse::Observed {
                    observed_at,
                    latest,
                    raw_releases,
                } = response
                else {
                    return Ok(0);
                };
                if *observed_at > MAX_SECONDS
                    || latest
                        .label()
                        .is_some_and(|v| v.is_empty() || v.len() > 256)
                    || raw_releases.len() > MAX_RELEASES
                    || raw_releases.iter().any(|r| {
                        invalid_release(&r.tag, r.published)
                            || !seen.insert(r.tag.as_str())
                            || !r
                                .digest
                                .strip_prefix("sha256:")
                                .is_some_and(|v| exact_hex(v, 64))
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
            }
            | Response::DockerTags {
                response: DockerResponse::Observed { observed_at, .. },
            }
            | Response::NodeIndex {
                response: NodeIndex { observed_at, .. },
            } => Some(*observed_at),
            _ => None,
        }
    }
    pub(super) fn review(&self, now: u64, max_age: u64) -> Result<ResponseReview, String> {
        let at = self.observed_at();
        let age = at.and_then(|at| now.checked_sub(at));
        let status = if at.is_none() {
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
            observed_at: at,
            age_seconds: age,
            status,
            actual_registry_verified: false,
        })
    }
}

/// Only the ordinary distribution endpoint is represented. The response
/// is always supplied data; no registry identity is inferred from it.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NodeIndex {
    observed_at: u64,
    registry_url: String,
    body: String,
}

#[derive(Debug, Serialize)]
pub(super) struct NodeProjection {
    body_sha256: String,
    normalized_response_sha256: String,
    releases: usize,
    dated_releases: usize,
    stable_releases: usize,
}

impl ResponseRow {
    /// Validation, freshness and the observation digest use the actual
    /// input. The projected response is consumed by both npm engines and
    /// nodenv; it is not a separately supplied or approved observation.
    pub(super) fn project_node_index(
        &self,
        now: u64,
    ) -> Result<Option<(Self, NodeProjection)>, String> {
        let Response::NodeIndex { response } = &self.response else {
            return Ok(None);
        };
        if self.key.datasource != "node-version"
            || self.key.package_name != "node"
            || self.source.url() != Some("https://github.com/nodejs/node")
            || response.registry_url != "https://nodejs.org/dist"
        {
            return Err(INVALID.into());
        }
        let data = crate::registry::node_index::decode(&response.body, now, MAX_RELEASES)?;
        let releases = data.len();
        let dated_releases = data.iter().filter(|r| r.published.is_some()).count();
        let stable_releases = data.iter().filter(|r| r.stable).count();
        let mut raw_releases = Vec::with_capacity(releases);
        for record in data {
            release_metadata::node_rank(&record.version).ok_or(INVALID)?;
            raw_releases.push(release_metadata::Release {
                version: record.version,
                published: record.published,
                deprecated: None,
                source_stable: Some(record.stable),
            });
        }
        let projected = Self {
            key: self.key.clone(),
            source: self.source.clone(),
            response: Response::Releases {
                response: release_metadata::Response::Observed {
                    observed_at: response.observed_at,
                    latest: release_metadata::Latest::ObservedAbsent,
                    raw_releases,
                },
            },
        };
        let report = NodeProjection {
            body_sha256: super::super::digest(&response.body),
            normalized_response_sha256: fingerprint(&projected)?,
            releases,
            dated_releases,
            stable_releases,
        };
        Ok(Some((projected, report)))
    }
}
