# Offline PR lifecycle decisions

`renovo lifecycle` reads a JSON snapshot for one repository and base branch.
It computes intentions only. It cannot verify that a snapshot is authentic,
contact a remote service, approve reviews, write an issue, rebase, or merge.
An SCM service must derive policy and ownership from trusted state, check the
identity of dashboard approvers, and independently revalidate both refs and
branch protection immediately before any write.

Required inputs are `base` (a full commit ID), `complete`, `desired` (an array of
groups), and `open` (an array of owned or foreign PRs as in `reconcile`).
Use the same Git object format for every open head and the base. A snapshot
mixing 40- and 64-digit commit IDs is invalid. If an unchanged PR already
points at the base commit, merge and rebase checks hold even when a status
record claims the branch is mergeable or behind.

An empty example uses a synthetic base revision.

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
  A dashboard approval never substitutes for required SCM reviews. The
  controller must [retire approvals](#retiring-dashboard-approvals) when
  the approved work disappears from a complete plan.
- Only newly created PRs consume creation quota. The concurrent count includes
  all open bot-owned PRs, even those planned for closure. Missing hourly usage
  holds new PRs when a positive hourly limit applies. Zero means unlimited.
  Eligible creates consume quota in sorted group name order by default. A
  trusted snapshot producer can set `pr_creation_order` to a JSON array of
  group names, highest priority first, to select which ordinary creates receive
  the available slots. Include each current `desired` group exactly once,
  including groups with an existing PR or pending approval. The lifecycle
  reconciler still applies its usual eligibility and approval checks. Decision
  and dashboard entries remain sorted by group name.
  As an alternative to the legacy precomputed `created_last_hour`, a trusted
  scoped snapshot producer may supply `"source_utc_hour_observation": {"now": 1704069000, "created_prs": [1704067200,1704067201]}`.
  The same source UTC-hour rule as `inspect --pr-limits` counts creation
  events strictly after the hour start and at or before now (one in this
  example). Do not supply both non-null forms. The observation must already
  reflect the relevant repository/source prefix; local candidate refs do
  not represent PR creation events. Only this new input form adds the
  `source_utc_hour_usage` report with now, hour start and exact count.
  The existing precomputed count request and report remain unchanged.
- For an unchanged PR, the optional `checks` array provides the PR `number`,
  `head`, `base`, and booleans `behind`, `required_checks_passed`, `mergeable`,
  `reviews_satisfied`, and `draft`. A behind branch can request a rebase and
  cannot request a merge. Duplicate check rows are rejected. Missing or stale
  checks block merging, as do drafts, unsatisfied reviews and failed checks.
  Set `auto_merge_pending` or `rebase_pending` to suppress duplicate requests.
  The separate opt-in `policy.sourceAutoRebase: true` is supported only
  under the two original reviewed raw profiles, an exact reviewed group
  merge-intent observation, and a checked existing PR/base/head. Do not
  combine it with legacy `rebaseWhenBehind`. A check may supply
  `source_auto_rebase` with `source_mode: "auto"`, booleans
  `keep_updated`, `merge_queue`, `force_up_to_date`, `conflicted`,
  and `branch_modified`. These are already scoped trusted source and
  adapter facts, not instructions to retrieve live provider state.
  The pinned source chooses behind-base mode for keep-updated, otherwise
  conflicted for a merge queue, otherwise behind-base for source-requested
  automerge or forced up-to-date, otherwise conflicted. A mere behind state
  only needs rebasing in behind-base mode; conflicts in either mode may
  need rebasing. Modified or already-pending branches remain unchanged.
  The optional source-auto review records mode, reason and need without
  broadening the independent merge checks or granting any operation.
- The result contains `expected_base`, `decisions` and `dashboard_update`. A null
  dashboard result means no operation. Otherwise pass that structured array
  back as the next snapshot's `dashboard`. Its version rows are ordered by file,
  manager, datasource, package, current version and target version. This data
  must be escaped before rendering as Markdown.

For a Renovate comparison, the snapshot producer can translate Renovate's
finalized branch order to the exact desired group names for the same repository
and base. Derive that order after branch grouping and title rendering. This
input supplies the order only. The profile applies the existing ordinary PR
quota and has no separate vulnerability-alert budget. The lifecycle report
expresses capacity selection and is independent of future execution order.

## Dashboard and PR limit presets

The trusted adapter can provide an ordered `policy.extends` list of up to
128 names to `lifecycle` or `dashboard`. The list never reads a repository
file or fetches a preset. Later settings replace earlier values, and
explicit fields override presets. An example policy is

```json
{
  "extends": [":dependencyDashboard", ":approveMajorUpdates", ":prHourlyLimit2"],
  "dependencyDashboard": {"enabled": true},
  "prConcurrentLimit": 5
}
```

- `:dependencyDashboard` and `:disableDependencyDashboard` set visibility.
  Both the boolean and `{"enabled":true}` forms are accepted. Additional
  issue presentation options are rejected.
- `:dependencyDashboardApproval` requests approval for every new or
  changed group. `:approveMajorUpdates` requests it when **any** member
  crosses a major version. The latter requires every desired update to
  be a forward change between exact stable npm SemVer versions in
  `package.json`. Ranges, build metadata, prereleases, other managers and
  inferred versions are rejected. An explicit global
  `dependencyDashboardApproval: false` does not clear this per-update rule.
- Approval presets imply a visible dashboard unless their approval rule
  is overridden. Renovo rejects explicit dashboard disablement combined
  with required approvals. A direct `dependencyDashboardApproval: true`
  without a preset still requires explicit dashboard enablement.
- `:prConcurrentLimit10`, `:prConcurrentLimit20`, `:prConcurrentLimitNone`,
  `:prHourlyLimit1`, `:prHourlyLimit2`, `:prHourlyLimit4` and
  `:prHourlyLimitNone` control creation quotas. Unspecified limits retain
  Renovo's existing unlimited defaults. The broader `:disableRateLimiting`
  also controls commit rates upstream and is rejected here.

Run `python3 -B scripts/dashboard_oracle.py RENOVATE_ROOT --binary target/release/renovo`
with the prepared pinned checkout. It compares 20 profiles across minor,
major and mixed npm branches. Renovate resolves presets, generates branch
approval flags, checks dashboard activation against an in-memory issue
stub and computes branch limits. The replay checks Renovo immediately
below and at the resulting quotas, for 120 lifecycle checks. Unspecified
upstream limits are explicitly set to zero for this comparison. No SCM
service is contacted and no approval or quota is granted by the replay.

## Inspecting one GitHub approval and its check evidence

When a trusted publication receipt exists, include its numeric GitHub
REST pull ID as `pull_id` in the expected, observed and approval scopes.
Both PR observations must carry that same `id`. A changed or omitted
identity holds the decision even when the two reads agree with each
other. The live collector constructs the observed scope from the expected
scope and checks the returned objects. Older offline captures may omit
the optional scope field consistently. Null and zero are invalid.

Run `renovo github-lifecycle < fixtures/github-lifecycle.json` to inspect the
[synthetic example](../fixtures/github-lifecycle.json). The command reads a
version 1 JSON envelope of at most 4 MiB. It has no network or mutation path.
It reports only the repository ID, PR number, expected base and head SHAs,
and a status. `checks_passed` describes that snapshot. It never grants a
merge, consumes an approval or changes the lifecycle command.

A trusted supervisor supplies the following inputs independently of the PR.

* `expected` comes from the publisher ledger. It identifies the repository,
  PR, target ref and SHA, Renovo branch and SHA, and complete update group.
  Use nonzero lowercase hexadecimal commit IDs. The base and head must
  both be 40 digits or both be 64 digits, including in live collection.
  Never truncate a check or review ID to compare it with the approved head.
  Order within the group is irrelevant. Both `approval.scope` and
  `observed.scope` must match every identity and update. Use an authenticated
  approval event and bind its actor ID to the authorized list. Do not copy a
  previously approved group into a new scope after a rebase.
* Capture the GitHub pull request detail twice, before and after collecting
  reviews and runs. The selected fields must remain identical, including
  the numeric PR object ID, author, same-repository refs, SHAs and merge
  state. Require a clean, open, non-draft PR with no pending auto-merge.
  A non-null `closed_at`, `merged_at` or `merged_by` conflicts with an
  open PR. A `merge_commit_sha` alone can describe GitHub's test merge
  for an open PR and does not establish a completed merge.
* Supply the complete check run list for this head, preserving total count
  and unique app/name pairs. Every required app/name must have succeeded.
  Capture reviews in pages of 100 through a final empty page, up to 1,000
  reviews. All must refer to this head. Only comments and one approval per
  non-bot reviewer are accepted. Every required reviewer must approve.
  An approval with a reported account type must have `user.type` equal
  to `User`, even when the numeric ID is on the required reviewer list.
  This excludes marked bot accounts but cannot establish human control.
  Historical dismissals, stale comments and repeated approvals also hold
  this conservative inspection.
* Authenticate endpoints, actors, policy and collection completeness before
  setting `observed.complete`. The inspector cannot prove provenance,
  freshness, pagination or that a run was executed against a particular
  base from its head SHA alone. A supervisor must independently verify the
  run context and refresh observations before any separate privileged action.

Malformed input or empty required policy lists fail validation. Incomplete
collection, changed identity, missing approval, a blocked PR, missing runs or
review conflicts return a corresponding `hold_*` status.

### Authenticated read-only collection

`renovo github-lifecycle-live` accepts the same policy and publisher ledger
over a private stdin pipe. Remove `observed` entirely and provide top-level
`repository` (canonical owner/name), numeric `owner_id` and a short-lived
`bearer` restricted to this repository and read access for repository
metadata, contents, pull requests and checks. Keep that input out of files,
arguments, logs, job environments and untrusted worker processes.

The fixed GitHub.com GET transport reads repository metadata, base and
Renovo branch tips, then the PR detail. It collects PR reviews and latest
check runs for the ledger head with 100 entries per page through a final
empty page, up to 1,000 entries each. It repeats both collections in
the same order, comparing one page at a time with the first pass. Both
terminal pages must still be empty. Check totals must remain constant.
Review IDs, authors, account types, commits and states must match in
order, as must check IDs, apps, names, heads, statuses and conclusions. A dismissal
or rerun can therefore invalidate the observation even if the PR head
stays fixed. Unused fields such as review text are ignored.

The live reader requires a positive object `id` on both
[PR responses](https://docs.github.com/en/rest/pulls/pulls#get-a-pull-request)
and an explicit user type on each approving
[review](https://docs.github.com/en/rest/pulls/reviews#list-reviews-for-a-pull-request).
Older reduced offline snapshots can omit these fields. Explicit nulls
are invalid, and an ID present on only one PR observation holds the result.
The object ID comparison detects changes during collection. The expected
ledger still identifies the PR by repository and number.

It then rereads the PR, repository and both branches. Malformed responses,
pagination discrepancies, identity or branch drift and transport failures
never produce a passing result. The collector caps responses at 64 MiB
across both passes and all other GETs, and starts no request after 90
seconds. This requires at most 52 GETs per collection. The 4 MiB input
limit still applies.

The supervisor supplies the authenticated approval independently. GETs
cannot prove the exact test base of a check run or provide an atomic
snapshot. This command emits the same inspection report as the offline
path, with no write or approval-consumption capability. Tests replay
synthetic API shapes through an injected reader without real credentials.

### Historical public PR replay

Run `python3 -B scripts/public_lifecycle.py --binary target/debug/renovo`
offline. The synthetic control returns `checks_passed`. Seven separate
variants test object ID drift, a bot approval, three contradictory
closure or merge fields, a test-merge SHA and an older reduced projection.
Each retains the original successful runs. Replacing the PR state with
the historical closed shape and supplying empty evidence lists, while
keeping the synthetic ledger and branch identity, returns `hold_pull_request`.

Add `--refresh` for six anonymous HTTPS GETs against the two public
[historical npm cases](../fixtures/public-history-npm.json). The replay
checks each pinned merge commit, public same-repository refs and the
exact shared branch name, REST pull ID and both commit tips. PRs
[4](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/4) and
[5](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/5)
used the same head ref but different pull IDs and revisions. The second
base was the first merge. The offline receipt controls substitute these
two IDs into the synthetic record while holding every other field fixed.
A stale approval must yield `hold_approval`. Replacing both reads with
the other ID must yield `hold_changed`. The controls never treat either
public PR as approved. Both merged PRs returned a closed, non-draft
state, null `mergeable` and `auto_merge`, and `mergeable_state` of
`unknown` in the REST response. Both review lists and both latest check
run lists were empty at collection time. That does not establish whether
checks ran before the merges. The connector's normalized boolean
`mergeable` field was false, so the test uses raw REST responses.

The script passes each unmodified PR detail twice into the offline
inspector alongside the public review and run responses. Both cases
return `hold_changed` against the unrelated synthetic ledger. The replay
does not test freshness, live credentials or a successful production
approval. It stores no response files and prints only aggregate results.
Unexpected API shapes, unavailable public records or changed counts
fail the optional refresh.

### Historical GitHub Actions checks

The [recorded projection](../fixtures/public-action-lifecycle.json)
covers four historical PRs in two repositories. Two reads of each
pull request, review list and latest check-run list returned the same
selected fields. The observations do not describe approval policy at
merge time. No titles, review text, credential material or job logs are
stored.

The trending cases [374](https://github.com/mkusaka/trending/pull/374)
and [379](https://github.com/mkusaka/trending/pull/379) changed
`actions/checkout` from v3 to v4 and `actions/setup-go` from v4 to v5,
respectively. Both returned an empty review list and zero latest check
runs for their PR heads. This does not show whether checks ran at merge
time. After the byte comparison, the script binds the verified tag change
to its PR, merge and first parent. Six controls per case hold the original
Renovate branch, a renamed closed PR, a simulated open PR without runs,
the same PR with synthetic review approval, a missing supervisor approval,
and an incomplete collection. The replay never invents successful runs.

The ghactivity cases [PR 477](https://github.com/mkusaka/ghactivity/pull/477)
and [PR 487](https://github.com/mkusaka/ghactivity/pull/487) were merged.
Each had seven distinct successful checks on its head across two apps and
an empty review page.

After verifying the historical workflow bytes and both CodeQL pins,
`scripts/public_actions_history.py` runs ten offline checks per PR. The
original Renovate branch cannot match a Renovo ledger. Mapping the branch
alone still holds a closed PR. A synthetic open, mergeable state with the
same seven checks still lacks review evidence. Only a synthetic review
allows the passing control. Changed app, conclusion, head or count holds
the check gate. A stale approved update and incomplete observation are
tested separately. The controls use historical inputs with simulated
policy. Live approval and production shadow verification remain separate.

## Joining an SCM response to publisher state

Use `renovo scm` for synthetic or independently captured open pull request
pages. Supply `platform` (github, gitlab, gitea or forgejo), positive numeric
`repository_id` and `bot_id`, target branch `base`, `desired` groups, a
`complete` flag and `pages` as an array of arrays. The trusted publisher's
`records` array stores `number`, `group`, `branch` and the approved `head`.
GitLab records use the project-local merge request IID. The basic form for
these four platforms omits `base_sha` and cannot establish the current
target commit. Verify it independently. The basic reader accepts one Git
object format per snapshot. All publisher heads, observed heads and any
supplied GitHub, Gitea or Forgejo `base.sha` must have the same width
(40 or 64 hexadecimal digits), including across multiple pages. The
reader also checks the widths of any GitLab diff commits. Omitting
optional base evidence still leaves the target unverified.

GitHub also has a [pinned replay
form](github-scm.md#offline-replay) accepting both `base_sha` and
`github_base`. GitLab has a [strict replay form](gitlab.md#offline-replay)
requiring both `base_sha` and `gitlab_base` plus detailed MR diff references.
The live GitHub and GitLab commands have separate
[approval contracts](compatibility.md#scm-input-contracts).

For [Bitbucket Cloud](https://developer.atlassian.com/cloud/bitbucket/rest/api-group-pullrequests/)
set `platform` to `bitbucket` and use canonical lowercase braced UUID strings
for `repository_id` and `bot_id`. Supply the independently approved target
commit in `base_sha` and collect each page's `values` array in `pages`.
Require full lowercase 40-digit hexadecimal hashes in ledger records and
both sides of each tracked PR. If Bitbucket returns abbreviated IDs, resolve
the exact references through a trusted reader before submitting a snapshot.
Never infer ownership from short hashes, display names or workspace slugs.
A different destination commit suspends the batch. A changed source commit
holds the tracked PR. The supervisor must check the base branch independently
even on empty pages, where no PR contains destination metadata.

For [Azure DevOps v7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/pull-requests/get-pull-requests?view=azure-devops-rest-7.1)
set `platform` to `azure` and use unbraced lowercase UUIDs for the target
repository and bot. Supply a full lowercase 40-digit `base_sha`, the plain
target branch name in `base` and the `value` array of each active PR page
in `pages`. Keep `refs/heads/` prefixes in API rows. Ledger branches omit
the prefix. A fork or different creator cannot establish ownership.
The last merge evaluation may lag current commits. Supply `source_refs`
as a flat list of [Git refs](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/refs/list?view=azure-devops-rest-7.1)
with `name` and `objectId` for the repository's Renovo branches only.
Preserve `isLocked` and `isLockedBy` when present. A locked branch or
a reported lock owner rejects the snapshot even when its SHA still
matches. Omitted lock fields provide no proof of write access. A
same-repository PR cannot use the target as its source. A fork with
that branch name remains foreign.
Missing tracked tips or mismatched merge metadata suspend the batch.
Verify the target tip separately and set `complete` to false on partial
pagination of either the PR or refs list.

For [Bitbucket Server and Data Center](https://developer.atlassian.com/server/bitbucket/rest/v819/api-group-pull-requests/)
set `platform` to `bitbucket-server`. Use positive numeric repository and
author IDs, a full lowercase 40-digit `base_sha` and the `values` arrays of
open pull requests. Both refs must have full `refs/heads/` IDs, repository
IDs and full commit hashes. The `state`, `open` and `closed` fields must
agree. Follow the service's next page starts through its last page before
setting `complete`. Do not use display IDs or branch labels as identities.

For AWS CodeCommit use `platform` set to `codecommit`, an unbraced lowercase
repository UUID and the exact same-account IAM user, role or STS assumed
role session ARN in `bot_id`. Match full ARNs, including session names.
Provide these additional fields through the trusted supervisor.

- `repository_metadata` contains the `repositoryMetadata` object from
  [GetRepository](https://docs.aws.amazon.com/codecommit/latest/APIReference/API_GetRepository.html).
  The ID, name, account and repository ARN must agree.
- `listed_ids` contains all canonical decimal strings from the
  [ListPullRequests](https://docs.aws.amazon.com/codecommit/latest/APIReference/API_ListPullRequests.html)
  pages for the selected open requests. Exhaust all next tokens, including
  any additional detail reads needed to select one base branch.
- `pages` contains arrays of [GetPullRequest](https://docs.aws.amazon.com/codecommit/latest/APIReference/API_GetPullRequest.html)
  response objects with the outer `pullRequest` field. Each listed ID
  needs one open detail with a single target. Missing details suspend the
  batch. Unlisted or repeated details are invalid.
- `base_sha` is the separately confirmed 40-digit lowercase target commit.
  Verify current refs before submission. The PR's source and destination
  commits describe the observed request and do not guarantee current tips.

For [Gerrit changes](https://gerrit-review.googlesource.com/Documentation/rest-api-changes.html)
use `platform` set to `gerrit`, the exact project path in `repository_id`,
a numeric account ID and a trusted, current target commit in `base_sha`.
Supply decoded query pages of open changes including the current revision
and its commit metadata. Strip the Gerrit response prefix before decoding.
The ledger's `number` is the change number and its `branch` field carries the
Gerrit Change-Id, an uppercase I followed by 40 lowercase hex digits.
The owner and current patch uploader must both match the bot. The reader
checks the patch set ref, exact commit and its sole parent. A trailing
`_more_changes` marker requires another page. Only include changes for the
selected project and base. Multi-parent changes are unsupported.

For [SCM-Manager](https://scm-manager.org/) use `platform` set to
`scm-manager`, `namespace/name` in `repository_id` and the exact user ID in
`bot_id`. Supply the Git repository response in `repository_metadata`.
Here `pages` holds the original HAL page objects, each with a zero-based
`page`, a consistent positive `pageTotal` and `_embedded.pullRequests`.
Only open and draft PRs with positive decimal IDs are accepted. PR rows
alone lack sufficient repository and head identity. The supervisor must
tie the pages to the selected repository and supply independent Git tips
for both source and target branches in `source_refs` as full `refs/heads/`
names paired with `objectId`. Require `base_sha` to match the target tip.

### Independent target observations

The [projection tests](../tests/scm_projection.rs) run ten synthetic
snapshots through the CLI and library. For example, `renovo scm < fixtures/gitea-replay.json`
returns an unchanged decision. A moved tip suspends the batch. Wrong
identity, malformed revisions, partial evidence and null values are errors.

| Fixture | Repository ID | Target evidence per row |
| --- | --- | --- |
| [GitHub](../fixtures/github-replay.json) | Numeric project and owner IDs | PR base SHA plus independent `github_base` |
| [GitLab](../fixtures/gitlab-replay.json) | Numeric project and namespace IDs | MR diff and independent `gitlab_base` |
| [Gitea](../fixtures/gitea-replay.json) | Positive integer | Projected `base.sha` |
| [Forgejo](../fixtures/forgejo-replay.json) | Positive integer | Projected `base.sha` |
| [Bitbucket Cloud](../fixtures/bitbucket-replay.json) | Braced UUID | `destination.commit.hash` |
| [Azure DevOps](../fixtures/azure-replay.json) | Unbraced UUID | `lastMergeTargetCommit.commitId` |
| [Bitbucket Server](../fixtures/bitbucket-server-replay.json) | Positive integer | `toRef.latestCommit` |
| [CodeCommit](../fixtures/codecommit-replay.json) | Repository UUID | Detail target's `destinationCommit` |
| [Gerrit](../fixtures/gerrit-replay.json) | Project path | Current patch set's sole parent |
| [SCM-Manager](../fixtures/scm-manager-replay.json) | Namespace and name | Independent Git target ref in `source_refs` |

GitHub, GitLab and SCM-Manager use their own target evidence shown above.
The other seven strict examples include the approved `base_sha`
and a separate `observed_base` object. The object contains the exact
`repository_id`, a plain `branch` name and the observed tip as `sha`.
The independent branch check runs even when there are no open requests.
Use nonzero, lowercase 40-digit hexadecimal object IDs throughout.
Gitea and Forgejo still require explicit head and base repository IDs and
ref names. In their basic mode, omit both fields. Both Bitbucket variants,
Azure, CodeCommit and Gerrit always require `base_sha`. Their original
replay inputs can omit `observed_base`, in which case the supervisor must
check the branch independently. Azure `source_refs` remain mandatory in
either mode. SCM-Manager always requires an independent target tip.

Gitea's [branch schema](https://github.com/go-gitea/gitea/blob/v1.24.6/modules/structs/pull.go#L65-L72)
and [response builder](https://github.com/go-gitea/gitea/blob/v1.24.6/services/convert/pull.go#L107-L191)
supply a scalar `repo_id` alongside the nested repository.
The [Forgejo Go SDK v2.2.0 branch type](https://pkg.go.dev/codeberg.org/mvdkleijn/forgejo-sdk/forgejo/v2@v2.2.0#PRBranchInfo)
also models both fields for [the PR base and head](https://pkg.go.dev/codeberg.org/mvdkleijn/forgejo-sdk/forgejo/v2@v2.2.0#PullRequest).
This is an offline projection check for both platforms. Preserve the
scalar when capturing either branch. Basic and strict projections may omit the
redundant scalar. If present it must be a positive integer equal to that
side's `repo.id`. A null, negative or inconsistent ID invalidates the
capture. A consistent fork remains foreign.

For both projections an open row may omit `merged_by` and
`merge_commit_sha` or supply nulls. Any non-null value conflicts with
the open state. Gitea populates both fields after a merge in the
[single-request](https://github.com/go-gitea/gitea/blob/v1.24.6/services/convert/pull.go#L266-L269)
and [list](https://github.com/go-gitea/gitea/blob/v1.24.6/services/convert/pull.go#L470-L473)
converters. The Forgejo SDK above declares both fields as nullable.
This conservative check is scoped to these two projections.

A missing page list is invalid. Represent a completed empty query as
`[[]]`, or one empty HAL page for SCM-Manager. Mark all partial captures
incomplete. A missing ledger item, pending CodeCommit detail, stale
observation or incomplete capture prevents a new proposal. A valid empty
query with a matching target, no pending records and an independent desired
group can produce a create decision. A decision does not reserve a branch,
guarantee that a ref is absent, or authorize any write. There is no local
pull request endpoint, so the local Git platform is outside this matrix.

These are Renovo input fields. No assumption is made that any deployed
version returns this shape. Authenticate the instance, repository, branch,
pages and observations separately. If target evidence is unavailable,
do not invent it from the expected revision. A replay cannot establish
that the observations were simultaneous or remain current.

### Existing request transitions

The [CLI transition tests](../tests/scm_projection.rs) exercise each of the
ten synthetic snapshots through two independent commands. The test
supervisor retains the trusted publication ledger, ownership and base
approval. It first runs `scm`, checks the request number, group and observed
head, then builds a separate `lifecycle` input. The commands do not
authenticate each other. A successful `scm` response cannot grant approval.

| Change to the fixture | Expected result |
| --- | --- |
| Desired version changes | SCM proposes an update. Lifecycle requests approval until the supervisor supplies the exact group and base. |
| Recorded head differs from the observed head | Hold manual changes even with approval. Retain the observed head as a precondition. |
| Ledger branch or Gerrit Change-Id differs | Hold foreign work even with approval. |
| Owned group leaves a complete plan | Propose closing the existing request with its recorded identity and observed head. |
| Group disappears during an incomplete scan | Hold the request and leave the dashboard untouched. |
| Duplicate remote request or desired group | Reject the entire input with no decision output. |

The cases verify decisions only. They do not exercise writes, prove live
ownership, establish review status or authorize a merge.

### Additional consistency checks

The local Git platform has no PR endpoint. Use local branch commands for
that workflow. An SCM snapshot specifying `local` is rejected.

The readers also check additional metadata when present. Tests use
synthetic records shaped after the linked vendor APIs.

- GitHub, GitLab, Gitea and Forgejo must have no terminal timestamps on
  open rows. GitLab project IDs must agree with the target. The GitHub
  and GitLab live readers also reject archived projects.
- Azure DevOps rejects disabled repositories, maintenance mode and a
  closing date or actor on an active PR. Bitbucket Cloud rejects a closing actor. Bitbucket Server rejects an inactive author
  or archived target repository.
- [CodeCommit merge metadata](https://docs.aws.amazon.com/codecommit/latest/APIReference/API_MergeMetadata.html)
  must have no merge commit or merging actor on an open target.
- A Gerrit patch set's optional `real_uploader` must also identify the bot.
  An owner and an apparent uploader alone cannot authorize an impersonated
  revision if the recorded real actor differs.

Only the supervisor can establish trustworthy pagination and provenance.
The join checks the actor, platform-specific repository and branch evidence,
and expected commit. A changed commit holds the PR for review.
Missing ledger entries on a reserved branch or missing open PRs for tracked
records suspend all actions until the operator reconciles the ledger with
the platform. A duplicate number across pages rejects the response.
Nested observation objects reject duplicate decoded keys, including
escaped spellings in author, repository and source evidence. Unrelated
fractional metadata remains readable. Lock input still requires integers.
These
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
   IDs, stored previous revision, current revision, the installation's numeric
   publisher `bot_id` and an independently managed allowlist of actor IDs.
   The publisher cannot approve a group even if included in that allowlist.
   Construct `VerifiedEdit` from the verified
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

## Retiring dashboard approvals

The trusted controller owns approval lifetime. The `lifecycle` command
receives a base and a group for each approval. It has no issue revision,
PR identity or history of previous plans in that approval. Replaying the
same approval after a group disappears and returns can produce an `update`
or `create` intention if the base and updates still match. Clearing the
dashboard alone does not revoke the approval.

1. Scope each accepted edit to its installation, repository, base branch,
   issue and revision. Keep active approvals separate from the record of
   edits already processed.
2. On a complete plan, retire approvals whose base or exact group is no
   longer present. Persist that change together with the plan checkpoint
   before processing another plan. Keep the processed revision so a retry
   or pending inbox recovery cannot reactivate an old approval. Use the
   desired groups even when no PR is open and no dashboard refresh occurs.
3. On an incomplete observation, hold work and keep the previous checkpoint.
   Missing rows in a partial scan do not establish removal. Accept no new
   approvals while the observation is incomplete.
4. If the identical group returns after confirmed removal, omit the retired
   approval. Under an approval policy a new PR or changed update set then
   requests a fresh edit. This applies whether the old PR is still open or
   has already closed.

`scripts/rehearse.py` exercises these transitions in disposable SHA-1 and
SHA-256 repositories. It also replays a retired approval as a negative
control to demonstrate the stateless command's limit. The rehearsal uses
synthetic PRs. The [Linux store tests](../tests/dashboard.rs) exercise
the durable filter separately, including restart and pending edit recovery.

## Durable approval consumption on Linux

`reconcile::dashboard::store::Store` provides a local approval inbox for one
trusted supervisor host. The supervisor provisions a **different private
directory for each SCM installation, repository, base branch and managed
issue**. The directory and its ancestors must be controlled by the supervisor,
outside checkouts, worker mounts, shared caches and published artifacts.
Use a dedicated service account, a canonical absolute path and directory
mode `0700`. The store checks ownership against the current process through
procfs. The state file must be a single-link regular file with mode `0600`.
Treat its contents and backups as confidential since they contain the issue
body, actor ID and revision history. Never store tokens in the issue body.

1. Call `Store::open(directory, repository_id, issue_number)`. Opening cannot
   create or reset any state. Call `initialize(posted_revision, &dashboard)`
   **once** when enrolling a newly posted, verified bot issue. For an
   existing enrollment, a missing ledger requires operator reconciliation.
   Do not silently initialize after an I/O error.
2. Verify the event as described above. Call
   `consume(&dashboard, &trusted_issue, &verified_edit)`. It locks the
   directory, rereads current state, checks the base and canonical body,
   validates the edit and compares its previous revision with stored state.
   It persists the accepted revision and pending batch before returning
   approvals. Concurrent consumers of one edit have a single winner.
3. Record the accepted edit in the supervisor's trusted lifecycle state
   using its scoped issue revision as an idempotency key. Before each
   lifecycle evaluation, [filter active approvals](#filtering-active-approvals)
   against the latest plan. Reconcile remote changes with fresh conditional
   checks. After verifying the bot's replacement
   dashboard, call `advance(expected_revision, posted_revision, &dashboard)`
   to acknowledge the batch and accept future edits. The same operation
   records a bot refresh when no batch is pending. Reusing an earlier
   revision is rejected.
4. On restart read `checkpoint()`. If `pending_previous_revision` is set,
   independently verify the issue, base, current editor authorization and
   latest body. Reconstruct the original dashboard from trusted planning
   state and use `recover(&dashboard, &trusted_issue, latest_body)` to derive
   the still-active subset of that edit. Recovery is repeatable until a
   plan retires a grant or the batch is acknowledged. An empty result can
   mean all grants were retired. Deduplicate by issue revision.
   If the bot already refreshed the remote issue, verify the earlier batch
   was durably recorded before acknowledging that refresh. If provenance or
   state is uncertain, hold further writes and reconcile manually.

The local commit writes a temporary file in the same directory, syncs the
file, replaces the ledger atomically and syncs the directory. A failed sync
can leave an uncertain outcome. Reopen and inspect the checkpoint before
retrying. Use local filesystems with reliable file locking, atomic rename
and directory sync. The lock coordinates cooperating processes on one host.
Prevent rollback or replacement of the storage independently. There is no
transaction spanning SCM writes and this file.

The ledger refuses malformed state, state larger than 4 MiB and additional
revisions after 4,096 unique IDs. Before reaching the limit, drain pending
edits, retire the issue and enroll a new managed issue with a new private
directory. Preserve the old ledger and reject events for the retired issue.

### Filtering active approvals

Call the Linux library method
`store.retain_for_plan(&issue, desired, verified)`. Supervisors upgrading
from the revision and base arguments must pass a fresh `TrustedIssue` with
both values, the current actor allowlist and the configured publisher ID.
The inbox schema and CLI input stay unchanged. A missing publisher ID
cannot authorize approvals. A complete observation retires grants for a
revoked editor or an editor who is now the publisher.
The supervisor must authenticate the installation, repository, issue,
branch, current revision, event and editor on its own. For each still
authorized edit supply a `VerifiedApproval` containing its numeric
`actor_id`, original edit `revision` and a reference to the approved base
and group. The expected revision is the **current** issue revision. It
can differ from the original edit revision after a bot refresh.

- Pass `None` for an incomplete plan or uncertain authorization data.
  The call returns no approvals and preserves the ledger. Suspend writes.
- Pass `Some(&groups)` for a complete desired set and include **all**
  independently reverified claims. A missing claim permanently retires
  the corresponding grant. Use `Some(&[])` for confirmed removal of all
  work. A changed base, changed group or withdrawn actor also retires the
  old grant. Omitting a group removes its outstanding checkbox from the
  accepted edit scope even if the issue still displays it.
- Supply only the returned subset to `lifecycle`. The filter never derives
  approvals from stored fingerprints. A duplicate claim returns at most
  one approval. A retired grant cannot return through `recover` or by
  replaying a previously valid approval. A new verified bot revision and
  a fresh authorized edit can approve returning work.
- A verified replacement dashboard passed to `advance` also withdraws
  grants absent from its rows, moved to a different base or explicitly
  marked as requiring approval again. Always render the full desired set.
  Call the filter even when the bot has no reason to update the issue.

The filter accepts at most 256 desired groups, 1,024 desired updates and
256 verified claims. Group fingerprints use SHA-256 over a domain tag,
a row count, the group name and sorted six-field update rows with
length-prefixed UTF-8 fields. The ledger records the actor and original
revision for each active fingerprint. The ledger must remain private
and trusted. A fingerprint does not authenticate a claim or prevent
rollback. Serialize all plan observations in the supervisor, including
multiple scans at the same issue revision. Persist the new plan checkpoint
only after the filter succeeds. On an uncertain outcome, replay the same
verified observation before processing a later one. The file lock does
not order external plans or update the supervisor's checkpoint.

The Linux integration test
`supervisor_supplies_only_active_grants_to_the_executable` uses a synthetic
trusted adapter, a private temporary ledger and the actual `dashboard` and
`lifecycle` commands. It rechecks the original edit on every scan, including
after a complete removal and a restart. The returning group requires a
fresh approval whether the old PR is open or closed.

Production still needs an SCM controller that authenticates dashboard edit
history, actor membership and complete plan ordering. Neither command can
establish those facts from stdin. The live GitHub review reader verifies a
separate PR approval scope and cannot authorize dashboard checkboxes.

Older v1 inboxes without stored approval scope remain readable through
`checkpoint()`. They cannot supply grants, recover pending approvals or
accept new edits until a verified bot refresh through `advance`. Reconcile
any earlier pending batch manually, preserve revision history, and request
fresh approvals. Do not delete or recreate the ledger. Older readers that
reject unknown fields cannot open a refreshed ledger.

## Check run evidence

A supervisor may require specific GitHub checks in addition to its
aggregate branch protection result. Set policy field `requiredGithubChecks`
to a list such as `[{"app_id":9,"name":"test"}]`. Each PR check then
needs a `github_runs` object with `total_count` and an aggregated
`check_runs` array of the latest observations. Bind each row to its
numeric run ID, app ID, exact name, head SHA, status and conclusion.
An incomplete list, duplicate ID, ambiguous name within an app, stale
head or required run without completed success holds the merge.
The input limits are 100 requirements and 1,000 rows per PR.

Use trusted API observations and separately check branch protection,
review requirements and repository identity. This additional condition
cannot make a failing aggregate status pass. It only affects merge
intentions. Revalidate on the server before executing any operation.

## Render a dashboard proposal

`renovo dashboard` reads the same snapshot as `lifecycle`. It returns the
expected base and a nullable proposal. Null means leave the issue untouched,
including when the scan is incomplete or the structured entries already
match. Otherwise the proposal contains an escaped Markdown body and the
lowercase SHA-256 of the exact UTF-8 bytes. The body can contain private
dependency names. Never log it in a public build.

Only supply verified open pull requests in `open`. Reconcile closed and
merged records in the controller before marking the observation complete.
Extra state fields such as `merged` on an open row are rejected.

For a desired group blocked by manual edits or a foreign PR, the structured
entry includes `hold` set to `manual` or `foreign`. Both rows are read-only.
Foreign PR numbers appear in a code span to avoid linking them as managed
updates. Changing or clearing the hold refreshes the proposal even when the
number and versions are unchanged. Ordinary rows omit `hold`, so existing
snapshots remain readable. Rust callers constructing an ordinary `Entry`
set `hold` to `None`. A displayed hold grants no approval or write authority.

This command cannot post an issue or authenticate a checkbox edit.
Keep the trusted issue ID, actor policy and revision in the supervisor.
Compare the observed body and revision before attempting an update and
use the approval store for authenticated edit processing.

### Join a GitHub App edit with a fresh issue read

On Linux, the supervisor can use
`reconcile::dashboard::github::Binding::consume_edit` on the original
authenticated [issues event](https://docs.github.com/en/webhooks/webhook-events-and-payloads#issues)
and a fresh issue response. Pin the installation ID and issue database
ID when provisioning the store. Pin the repository ID, issue number,
publisher, approvers and base separately in `TrustedIssue`.

Authenticate the exact delivery bytes before parsing. Bind the delivery
and fresh read to an independently established transition between two
unique revisions of this issue. Read through the configured repository,
never a URL in the payload. A delivery ID alone cannot prove which issue
revision preceded the edit. If the controller cannot establish that
transition, leave the edit pending for manual review. Body equality
alone cannot detect an intervening change followed by a revert.

The adapter accepts a body-only edit by a user on an open, bot-authored
issue in an unarchived repository. It rejects pull requests, mismatched
identities, duplicate decoded keys, changed bodies and responses over
one MiB each. The ledger checks the previous canonical body, actor and
exact checkbox positions before consuming the revision under lock.
Use the existing recovery protocol for an interrupted acknowledgement.
The adapter has no network access, webhook secret or write authority.

### Reading an approval checkpoint

After a controller restart, use `Binding::recover_edit` with a fresh
repository response and issue response from the configured App installation.
Pass the current installation ID from the authenticated client and refresh
the actor policy and trusted revision pair independently. Recovery rechecks
the repository ID and archive state, issue identity, author, open state,
body and pending revision. It reads an existing grant and cannot consume a
new edit. A controller lacking fresh observations must defer recovery.

The Linux store requires a named JSON record and rejects duplicate revision
IDs and duplicate editable fingerprints during decoding. Escaped JSON
spellings refer to the same decoded ID. This applies on every read, including
recovery and bot refresh. A rejected checkpoint cannot be advanced. Keep
the original bytes for operator review and restore only independently
authenticated state. The bounds are 4,096 revisions and 256 editable
groups, with active grants sharing the group budget.

An incomplete scan returns no approvals and leaves the checkpoint intact.
For a complete scan, the supervisor intersects the existing grants with
the desired groups and independently revalidated evidence on the same
base. Restoring a removed group or its evidence cannot restore a retired
grant. See the [approval model](../verification/README.md#approval-retirement)
for the assumptions behind this property.

### Inspect repository PR limits

`renovo inspect-best-practices --pr-limits` reads a strict JSON request
with `schema: 1`, a JSON5 `config` string and a trusted UTC Unix second
in `now`. Supply `open_prs` as the count of currently open managed PRs
and `created_prs` as up to 4,096 Unix-second creation times for managed
PRs, including PRs that have since closed. Exclude onboarding and foreign
PRs before passing these observations. Use null or omit an observation
when it is incomplete. Each timestamp represents one PR. Future
timestamps invalidate the whole request.

The probe resolves the two root limits for the bounded best-practices
profile. In this profile Pi inherits 10 concurrent and two hourly PRs,
while ESLint sets both limits to zero, which means unlimited. The pinned
hourly count starts at the current UTC clock hour and excludes timestamps
exactly at that boundary. This differs from supplying a rolling
`created_last_hour` count to the lifecycle API, which continues to use
the observation its caller supplies.

The response gives the remaining slots and an outcome for one ordinary
new PR. A null slot count means unlimited when the outcome is
`opening_fits`, or unknown when it is `missing_usage`. The response
preserves the policy's inspection holds. Nested quota overrides and
unsupported bundle settings remain outside this profile. A quota
observation does not verify completeness, reserve capacity, authorize
a new PR, or enable planner, package-manager, or publication effects.

### Carry plan completeness to lifecycle

`renovo plan-evidence` takes the same offline snapshot as `plan` and
returns the same plan fields plus `complete`, `schedule_filtered` and
`unusable_catalog`.
An enabled policy with a closed schedule sets `schedule_filtered` even
when no candidate has been looked up. An empty catalog or one containing
only versions the selected provider cannot decode sets `unusable_catalog`.
A valid current, older or policy-excluded version still provides coverage.
Diagnostics also make the plan incomplete. The original `plan` report format remains available.

Pass a false plan completeness bit through to `lifecycle`. A true bit
only covers the recorded checks in this planner pass. Combine it with
independently verified lookup coverage, SCM pagination and artifact
results before pruning any PR. A manager exclusion or an explicitly
disabled policy keeps its ordinary planning behavior. Match the scope
of the managed PR inventory to the plan before using it for pruning.
The new command uses only the supplied offline snapshot and performs
read-only planning.

### Scoped per-member merge intent

The lifecycle snapshot can contain an explicit `group_merge_intents`
array. This is an independently reviewed observation supplied by the
trusted supervisor, not a field accepted from a repository configuration
and not permission to perform a merge. Each entry binds one desired group
name and the exact base SHA to every member. Members contain the existing
update key fields (`file`, `manager`, `datasource`, `name`, `current`,
`next`) and the resolved configuration's `automerge`,
`platform_automerge`, and `automerge_type` observations. Unknown groups,
stale base or member values, duplicate members and omitted groups reject
the entire explicit scope. A missing explicit observation cannot
silently inherit the broad global flag.

Renovate's pinned branch generator requires every member to request
automerge. Renovo preserves that all-member rule and additionally intersects
it with the trusted supervisor's existing `policy.automerge` permission.
It reports the resulting `merge_intent` separately from the lifecycle
action. A requested result identifies platform-native or Renovo-managed
PR mode; checks, reviews, base/head identity, ownership, drafts, manual
edits and incomplete state still govern the action. No configuration flag,
scope observation or returned report authorizes a write.

For the currently supported PR path, every member must agree on PR type
and platform-native versus managed mode. Pinned Renovate instead takes
the remaining merge settings from the first sorted upgrade. Renovo holds
mixed or unsupported modes as an intentional security boundary until
their specific execution paths and exact ordering are independently
implemented. Legacy snapshots that omit the optional scope retain the
trusted-adapter behavior; explicit null or an incomplete scope is invalid.
No remote merge is executed by this inspection.

The `group_merge_oracle.py` comparison calls the pinned Renovate branch
generator on a fixed two-member group. It checks individual configuration
effects, the all-member automerge result, both PR modes, a member opt-out,
mixed mode holds, trusted-policy denial and reversed input order. The
independent maintenance branch is not part of the ordinary update group.

Local verification of this slice: Ohm targeted Nextest ran 526 tests
successfully (13 environment-dependent tests skipped); target Clippy
reported no warnings with warnings denied. The fixed branch-generator
comparison exercised seven groups and 14 members with zero unexpected
differences, two documented unsupported-mode holds and one trusted-policy
hold. This evidence establishes only the scoped offline merge-intent
contract; it does not close the complete lifecycle acceptance gate.

### Reviewed root npm configuration profile

A trusted snapshot producer may instead supply
`repository_merge_profile: {base, config, manifest, config_sha256,
manifest_sha256}`. The config and manifest are exact UTF-8 source strings
and the lowercase SHA-256 values cover their bytes. This alternative
rejects a stale base/digest and cannot coexist with explicit
`group_merge_intents`. Hashes detect drift, not provenance: the producer
must independently bind these reviewed bytes to the repository and commit.

The profile derives each member's merge flags from the local alias,
dependency section and stable, forward update type. It accepts only
unambiguous ordinary root `package.json` declarations and preserves the
exact current value and range operator. It rejects changed operators,
prereleases, alternate versioning, duplicate/unknown members and
unsupported manifest or configuration structures. The scope is bounded
to 4,096 members; every desired member is matched exactly once. It
intersects the resulting all-member preference with the same trusted
policy and the existing PR identity/check constraints.

This is not a full-config executable planner. Group construction, release
availability, age/schedule checks, reviewed artifact and lock validation,
the actual installed version of a range, and authorization remain separate
supervisor obligations. The projection does not enable unsupported
package manager jobs or make the unmodified full configuration accepted
by the planner.

The public-profile reference oracle uses the original pinned ESLint and
Pi JSON5 and root manifests, injects two synthetic patch candidates per
repository into Renovate's branch generator, and compares the resulting
merge intent to the native offline lifecycle command. It repeats the
comparison using native canonical migration and trusted automerge both
enabled and disabled, without creating a PR or fetching a target.

Local verification: Ohm targeted Nextest passed 529 tests (13
environment-dependent skips); target Clippy passed with warnings denied.
The native fixed-public-profile oracle covered both original JSON5
policies, four selected members and eight lifecycle decisions
(raw/canonical migration crossed with trusted allow/deny), reporting
zero unexpected differences. This is evidence for the scoped profile,
not for full-plan or production-write conformance.

### Reviewed root repository lifecycle policy

The trusted producer may further restrict the lifecycle snapshot using
`repository_lifecycle_policy: {base, config, config_sha256}`. The raw
configuration must match the reviewed base, its lowercase SHA-256 digest,
and the validated root-only `config:best-practices` subset. The digest
checks drift rather than establishing provenance or permission.

The repository's pinned default concurrent/hourly limits are 10 and 2;
explicit 0 means unlimited. Each effective limit is the intersection
of the repository and trusted limits, treating zero as unbounded. Unknown
usage under a positive hourly limit prevents a new PR, and existing
owned PRs still occupy concurrency until closed. Quota constrains only
new creation; it cannot alter an existing branch's checks or ownership.

The repository dashboard preference (default enabled, with boolean or
enabled-only object overrides) intersects the trusted adapter's
dashboard permission. Root boolean `dependencyDashboardApproval` can
add an approval requirement but cannot erase an independent trusted
global or major-update approval. Any required approval with a disabled
or unpermitted dashboard rejects the whole explicit policy. The exact
base/group approval and all existing completeness checks still apply.
Rule-specific quota or dashboard approval and unimplemented presets
remain unsupported, rather than being silently treated as root flags.
No dashboard, PR or other external write is executed here.

The fixed root-policy oracle measures the two original public JSON5
configs and synthetic default, opt-out, approval and explicit limits in
Renovate's branch generator/dashboard reader. It compares native offline
lifecycle creation, quota holds, visibility, stale-owned/foreign
decisions and exact approval outcomes across trusted policy and usage
combinations. A contradictory approval/display pair is a separately
counted intentional hold.

A snapshot that includes both the repository merge profile and root
lifecycle policy must supply the same exact raw configuration and digest
to both. This prevents internally contradictory repository decisions at
the same base. The explicit reviewed per-member observation alternative
has no raw source field and remains separately supervisor-owned.

Local verification: Ohm targeted Nextest passed 579 tests, including
lifecycle, GitHub lifecycle, dashboard, SCM projection, best-practices
and planner migration (13 environment-dependent skips). Target Clippy
passed with warnings denied. The pinned root-policy comparison covered
two public and four synthetic profiles across 288 actual native
lifecycle comparisons with zero unexpected differences; 24 conflicting
approval/display combinations were rejected intentionally. The pure
limit and display/approval intersection has its own production
condition module and unit truth-table tests.
