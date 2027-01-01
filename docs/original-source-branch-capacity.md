# Ordinary original source branch capacity and existing branch observation

Status: fixed ordinary source metadata, source conditional comparisons, native ordinary regressions, and independent branch admission comparison all passed.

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

## Actual source scope

All six fixed source scenarios passed independently, with 79 branch records
/ 168 retained source members and 38 represented ordinary app Groups. Every
retained source member has `branchConcurrentLimit: null` present. The actual
ordinary branch/PR concurrent and hourly limits for every branch in ESLint
are 0/0/0; Pi limits are 10/10/2. This matches the actual source inheritance
function and fixed member data, not a guessed default. Twenty complete inert
planned branch existence rosters and 318 ordinary source gate rows passed,
including same-count existing vs absent branch observations. The separate
source branch capacity test fixes hourly usage zero to isolate the ordinary
branch gate, while native existing PR/hour limits remain in use.

- Fixed source reference SHA-256
  `6dff134c1c46ffc6b9a40ee4445ca4aee5b66a122aee1e090d3fec2fbfb01cca`.
- Fixed source condition input SHA-256
  `3b319e6820e29bf35d882357a1c541eb1cc63ea5f31acf70ab23b72c46a55f3c`.
- Adjacent native fixed input table SHA-256
  `4b3986bda5aea0148420fcaeaaad16b92a0c7fd0f93da5274ca8068eef087841`.

The optional ordinary `source_branch_capacity` observation now binds exact
complete planned source names, source observation, local base and separately
observed existence per name. Limits come only from the measured fixed scope
and exact represented Group, not from a caller's invented count or limit.
The existing pending/history/approval/PR concurrent/hourly gates still apply.
A known existing source branch that lacks an open PR does not consume
another branch slot, and a new admitted intent reserves one within the
ordinary decision pass only. Unknown branch capacity holds checks; actual
branch creation success, source worker and whole repository quota remain
unverified. The new optional review fields make the observed existing count,
source branch limit and reservation distinct. The advanced ordinary dashboard
branch-limit reason is different from a PR quota reason; no old dashboard
behavior is modified without this new optional observation.

Independent native comparison is prepared for all 20 source rosters,
including branch reservation and independent PR capacity, six unconstrained
prior result/response equality checks, and a fixed Pi ordinary Rust test:
at count 9 existing pin + new dev intent reserves one new slot; at count 10
with pin absent, pin holds while already-existing dev and earendil source
branches can admit their ordinary PR intents. No actual execution or remote
operation is claimed.

## Actual native ordinary verification

Verified exact production commit
`fc3d03ccc4e2ba094847c40f2d55dd1934c75dc19236478a3951f3ca7c704f56`:

- Original ordinary Nextest 40/40 passed (ten slow, zero skip), strict
  Clippy and debug build passed. Previous normal quota and dashboard cases
  remained as before.
- Independent source-conditioned native CLI: 20 snapshots, 67 Create
  intents, comprising 40 existing-source-branch admissions and 27 new
  branch reservations; 26 pending holds, 19 branch capacity holds and 12
  ordinary PR quota holds. Six no-existing-branch unconstrained cases match
  the previous native intent/response exactly after the optional fields
  are removed. Source ordinary branch count/limit comparison is independent
  of these predicted reservations. No actual branch operation was performed.
- Fixed source Pi 9 existing and 10 existing (different presence for pin)
  ordinary boundary cases pass. Existing branch without PR does not consume
  a new branch reservation; old PR/hour admission remains independent.
- New immutable gzip archive 14,054,241 bytes SHA-256
  `c8a873bc3e21a0cebc691ec6d4c68df661d751579bbdb74c40957a5faad04eaa`;
  decompressed binary SHA-256
  `b615673154fd059a6a13eecadc8cd04b2272528e89fbd2657c9eac19e05e5873`
  matched the tested binary by `gzip -dc | cmp`. Separate preserved archive
  remains outside the dedicated compiler output; only stopped compiler
  outputs were cleaned (614.6 MiB).

These observations do not establish actual whole-source worker branch
creation, branch existence after execution, or real provider quota; 41
source records outside ordinary app representation remain unverified.
