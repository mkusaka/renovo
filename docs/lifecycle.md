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
