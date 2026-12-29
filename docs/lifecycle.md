# Offline PR lifecycle decisions

`renovo lifecycle` reads a JSON snapshot for one repository and base branch.
It computes intentions only. It cannot verify that a snapshot is authentic,
contact a remote service, approve reviews, write an issue, rebase, or merge.
An SCM service must derive policy and ownership from trusted state, check the
identity of dashboard approvers, and independently revalidate both refs and
branch protection immediately before any write.

Required inputs are `base` (a full commit ID), `complete`, `desired` (an array of
groups), and `open` (an array of owned or foreign PRs as in `reconcile`).
An empty example for a synthetic base revision:

```json
{
  "base": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "complete": true,
  "desired": [],
  "open": [],
  "policy": {
    "dependencyDashboard": true,
    "dependencyDashboardApproval": true,
    "rebaseWhenBehind": true,
    "automerge": false,
    "prConcurrentLimit": 5,
    "prHourlyLimit": 2
  },
  "created_last_hour": 0,
  "approvals": [],
  "checks": []
}
```

- An incomplete snapshot holds all PRs and leaves the dashboard alone. Mark a
  scan incomplete on filtered-out schedules, failed lookups, incomplete SCM
  pagination, or missing artifact results. Manual or foreign PRs are held.
- Dashboard approval gates creation and changed update sets. Each approval is
  an object containing `base` and the exact `group` with its updates. Comparison
  ignores update order. A changed target version or base invalidates approval.
  A dashboard approval never substitutes for required SCM reviews.
- Only newly created PRs consume creation quota. The concurrent count includes
  all open bot-owned PRs, even those planned for closure. Missing hourly usage
  holds new PRs when a positive hourly limit applies. Zero means unlimited.
  Ties are resolved by sorted group name.
- For an unchanged PR, the optional `checks` array provides the PR `number`,
  `head`, `base`, and booleans `behind`, `required_checks_passed`, `mergeable`,
  `reviews_satisfied`, and `draft`. A behind branch can request a rebase and
  cannot request a merge. Duplicate check rows are rejected. Missing or stale
  checks block merging, as do drafts, unsatisfied reviews and failed checks.
  Set `auto_merge_pending` or `rebase_pending` to suppress duplicate requests.
- The result contains `expected_base`, `decisions` and `dashboard_update`. A null
  dashboard result means no operation. Otherwise pass that structured array
  back as the next snapshot's `dashboard`. Its version rows are ordered by file,
  manager, datasource, package, current version and target version. This data
  must be escaped before rendering as Markdown.

## Joining an SCM response to publisher state

Use `renovo scm` for synthetic or independently captured open pull request
pages. Supply `platform` (github, gitlab, gitea or forgejo), positive numeric
`repository_id` and `bot_id`, target branch `base`, `desired` groups, a
`complete` flag and `pages` as an array of arrays. The trusted publisher's
`records` array stores `number`, `group`, `branch` and the approved `head`.
GitLab records use the project-local merge request IID.

Only the supervisor can establish trustworthy pagination and provenance.
The join checks the author, target and source repository IDs, base and head
branches, and expected commit. A changed commit holds the PR for review.
Missing ledger entries on a reserved branch or missing open PRs for tracked
records suspend all actions until the operator reconciles the ledger with
the platform. A duplicate number across pages rejects the response. These
readers target a subset of each platform's REST response fields and have
synthetic tests. They neither fetch data nor execute decisions.

## Rendering and accepting dashboard edits

The library API in `reconcile::dashboard` converts a complete set of
`lifecycle::Entry` rows into a managed Markdown issue body. No issue is
published by this API. A trusted adapter should use the following workflow.

1. Derive the repository, installation, base revision, desired updates,
   approval policy and issue identity from trusted state. For incomplete
   snapshots keep the previous dashboard and accept no approvals.
2. Call `dashboard::render(base, entries)` with the current full entry set.
   Use `Dashboard::body()` as the exact managed issue body. Re-render whenever
   the base changes, even if `dashboard_update` is null because the rows did
   not change. Persist the posted issue revision and body in trusted storage.
3. Authenticate the edit event with the SCM adapter. Pin the platform and
   installation, confirm the issue is still managed by this bot, and re-read
   the current issue and target branch. Determine the editor by numeric
   account ID, independently of the issue author. Verify that the event
   covers one edit, its before and after bodies match the authoritative
   revisions, and the latest revision is unique. If the platform cannot
   provide this evidence, leave the request pending.
4. Construct `TrustedIssue` with the current base, pinned repository and issue
   IDs, stored previous revision, current revision and an independently
   managed allowlist of actor IDs. Construct `VerifiedEdit` from the verified
   event. These types carry assertions from the caller and do not authenticate
   a webhook themselves. Never deserialize authorization from repository files.
5. Call `Dashboard::approvals(&issue, &edit)`. Only spaces changed to `x` or
   `X` in previously unchecked approval boxes are accepted. Every other
   byte must remain identical to the canonical rendering. The returned
   approvals contain the exact group, file, manager, datasource, package,
   current version, target version and base revision supplied by the planner.
   They do not parse any of those values from the edited text.
6. Atomically advance the stored issue revision and record the approvals for
   this installation, repository and base branch only. Reject a replay or a
   concurrent update. Supply these approvals to the lifecycle snapshot and
   regenerate the canonical issue before accepting more edits. Recheck access,
   both refs and branch protection before attempting any write. Approval
   records do not authorize a merge or override required checks.

Rendering caps the issue at 60,000 UTF-8 bytes, 256 groups, 1,024 version rows
and 4,096 bytes per text field. Duplicate names, repeated rows, ambiguous PR
numbers, control characters and bidirectional override characters are rejected.
Fields use code spans with backslashes and reserved characters escaped.
Issue revisions are opaque printable identifiers of at most 256 bytes.
The parser cannot detect replay without the adapter's durable revision store.
