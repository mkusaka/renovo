//! Source-auto effective rebase mode for the two fixed ordinary original
//! profiles. These facts produce read-only intentions, never permission to
//! modify a local/provider branch or merge a pull request.
use super::MergeIntentStatus;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SourceMode {
    Auto,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    source_mode: SourceMode,
    keep_updated: bool,
    merge_queue: bool,
    force_up_to_date: bool,
    conflicted: bool,
    branch_modified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EffectiveMode {
    BehindBaseBranch,
    Conflicted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    KeepUpdated,
    MergeQueue,
    SourceAutomerge,
    ForceUpToDate,
    DefaultConflicted,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    effective_mode: EffectiveMode,
    reason: Reason,
    source_automerge: bool,
    source_rebase_needed: bool,
    branch_modified: bool,
    pending: bool,
}

impl Review {
    pub(super) fn needs_rebase(&self) -> bool {
        self.source_rebase_needed
    }
    pub(super) fn modified(&self) -> bool {
        self.branch_modified
    }
    pub(super) fn pending(&self) -> bool {
        self.pending
    }
}

impl Observation {
    pub(super) fn review(
        &self,
        source_merge_status: MergeIntentStatus,
        behind: bool,
        pending: bool,
    ) -> Option<Review> {
        // The admitted original branch policy has rebaseWhen:auto. The
        // associated exact group merge-intent observation preserves whether
        // the source requested automerge, independently of trusted permission.
        let SourceMode::Auto = self.source_mode;
        let source_automerge = match source_merge_status {
            MergeIntentStatus::Requested | MergeIntentStatus::DisabledByTrustedPolicy => true,
            MergeIntentStatus::MemberOptOut => false,
            MergeIntentStatus::UnsupportedMode => return None,
        };
        // Fixed upstream reuse.ts determineRebaseWhenValue precedence.
        let (effective_mode, reason) = if self.keep_updated {
            (EffectiveMode::BehindBaseBranch, Reason::KeepUpdated)
        } else if self.merge_queue {
            (EffectiveMode::Conflicted, Reason::MergeQueue)
        } else if source_automerge {
            (EffectiveMode::BehindBaseBranch, Reason::SourceAutomerge)
        } else if self.force_up_to_date {
            (EffectiveMode::BehindBaseBranch, Reason::ForceUpToDate)
        } else {
            (EffectiveMode::Conflicted, Reason::DefaultConflicted)
        };
        // An unmodified branch conflicts in either mode may be rebased;
        // merely being behind is relevant only in behind-base-branch mode.
        let source_rebase_needed =
            (effective_mode == EffectiveMode::BehindBaseBranch && behind) || self.conflicted;
        Some(Review {
            effective_mode,
            reason,
            source_automerge,
            source_rebase_needed,
            branch_modified: self.branch_modified,
            pending,
        })
    }
}
