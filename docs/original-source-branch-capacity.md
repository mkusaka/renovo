# Ordinary original source branch capacity and existing branch observation

Status: fixed ordinary source comparison prepared; actual source and native
verification for this addition are pending.

The current ordinary native lifecycle counts open PRs and source UTC-hour PR
creation usage, not the separately observed existing source branch count.
The pinned ordinary source `getConcurrentBranchesCount` counts exactly the
current planned branch roster for which `scm.branchExists` is true. The
source branch limit inherits per-member `prConcurrentLimit` if the member's
`branchConcurrentLimit` is absent/null; the ordinary source operation checks
branch capacity only when a new branch would be required. An existing branch
without an open PR must not be treated as a new branch solely because the
ordinary PR intent is Create. The ordinary PR concurrent/hourly gate remains
separate; no real branch creation or worker operation is introduced.

The fixed source comparison observes actual branch/member limit fields and the
pinned ordinary `calcLimit` for all six existing source scenarios (79 branch
records, 38 represented app Groups). It independently folds exact member
limits, verifies the earlier complete source witness unchanged, then uses
only the pinned ordinary `getConcurrentBranchesCount` with an inert local
`branchExists` observation over the full source planned roster. The fixed
ordinary `isLimitReached('Branches')` result is checked below/at/above actual
capacity and with an absent vs existing source branch at the same count.
Hourly count is fixed at zero to isolate this branch gate; no alert path,
source worker, real SCM/provider or external write is run. Unrepresented
source rows count only as observed existing branches, not actual worker
outcomes.

Planned native intent integration: an optional complete source observation
bound to the exact typed current source roster and local base supplies a
branch existence result for every source name. Measured per-group ordinary
source branch limits apply only to exact represented app Groups. Existing
pending/history/approval and PR concurrent/UTC-hour conditions remain.
A positive ordinary new branch Create intent reserves one branch slot within
this local decision pass; existing branches do not reserve another slot.
These are predicted ordinary intents, not counts after real worker execution.
Unknown/incomplete observations hold rather than inventing branch state;
legacy observations without this opt-in remain unchanged. The 41 source rows
outside the ordinary app representation stay distinct and whole-repository
actual operation/capacity is not claimed.
