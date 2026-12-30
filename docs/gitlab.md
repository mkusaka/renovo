# Inspect a GitLab.com merge request

Use `renovo gitlab-status` in the trusted supervisor with a private input pipe. Supply exactly one JSON object, up to 16 KiB. The GitLab approval adds a required numeric project ID to the GitHub approval fields. Keep this object separate from repository files, worker input, command-line arguments, environment variables and logs.

| Field | Meaning |
| --- | --- |
| project_id | Positive integer project ID verified independently by the supervisor |
| repository | Exact path with namespace, for example `example/team/project` |
| base | Target branch, for example `main` or `release/stable` |
| revision | Approved current commit on the target branch |
| tree | Approved tree used in the source branch name |
| commit | Approved source commit with revision as its only parent |
| bearer | Short-lived project credential with read API access |
| expectation | Optional MR precondition from the authenticated publisher ledger |

Object IDs must be lowercase, nonzero, 40-digit hexadecimal values. Path components accept ASCII letters, digits, hyphens, underscores and dots with conservative length and punctuation checks. Run `renovo stage-check BASE TREE COMMIT` in the trusted local repository before invoking the inspector. It verifies the branch, tree and parent against the approved local commit. The GitLab [Commits API](https://docs.gitlab.com/api/commits/) and branch API report the commit and its parents without a documented root tree ID. The observer uses the tree in the branch name and compares the full approved commit ID. It cannot verify a remote Git tree independently.

## Binding a retry to the ledger

Omit `expectation` for descriptive inspection. The inspector then compares
the MR across observations without claiming the author is the approved bot.
To enforce a publication precondition, supply one of these objects in
`expectation` on the same private pipe.

- `{"mode":"absent"}` requires no matching MR across all target branches
  and states, including prior closed requests.
- `{"mode":"existing","id":121,"iid":42,"author_id":6,"draft":true}`
  requires a specific global MR ID, project-local IID, approved bot user
  ID and draft status. Supply all four independently from the ledger.
  A missing MR, different author, replacement or draft promotion stops
  the retry even if the approved source SHA remains unchanged.

Both modes are read-only. A successful check cannot reserve the branch
or authorize a subsequent write.

## Observation

1. Resolve the [project](https://docs.gitlab.com/api/projects/) by the encoded path and compare both the returned path and numeric ID to the approval. Require an explicit `archived: false`. Use the approved numeric ID for subsequent requests.
2. List [merge requests](https://docs.gitlab.com/api/merge_requests/) in all states for the source branch `renovo/{revision}/{tree}` across all target branches, with a two-row limit. A retargeted MR must remain visible even when both targets point to the same commit. Accept either no result or one open result with matching project, source and target project IDs, branches and source SHA. Require positive global MR, project-local MR and author IDs, and an empty second page. Both reads must include explicit null values for `closed_at` and `merged_at` on an open result. A missing field leaves the state unconfirmed. Hold ambiguous, closed, merged, stale and forked results.
3. Check both [branches](https://docs.gitlab.com/api/branches/) even for an empty list. Require exact branch names and tips and the single approved parent on the source commit.
4. Repeat all three steps. Both passes must agree on MR presence, identity,
   author, draft status, reported detailed merge status and the approved refs. Descriptions and titles do
   not affect this comparison. The ten GETs share a 64 MiB response budget
   and the adapter starts no new request after 90 seconds. The stable
   author ID establishes consistency only. The supervisor still needs
   independent evidence of bot ownership.

An open result must not include a closing actor or a merge commit SHA.
GitLab's [merge status fields](https://docs.gitlab.com/api/merge_requests/#merge-status)
can report unavailable source commits (`commits_status`), a request that
is no longer open (`not_open`) or a diff still being produced
(`preparing`). Any of these, or an explicit `rebase_in_progress: true`,
stops inspection even if both reads agree. The list API may omit rebase
information, so a successful observation cannot rule out a concurrent
rebase. A running pipeline or a `merge_user` field alone does not mean
the request has merged. GitLab can set that user for auto-merge.

Success returns only `head`, `base` and `merge_request`. The last value is either null or an object with a positive `iid` and a Boolean `draft`. Missing branches, invalid payloads, transport errors and mismatches return an error. Treat every failure as a hold. These reads are sequential, so the result is a point-in-time observation and grants no write authority.

The adapter uses HTTPS GET requests to the GitLab.com projects API only. Redirects are disabled. The [bearer header](https://docs.gitlab.com/api/rest/authentication/) goes through the transport's private stdin. The adapter has no endpoint override and performs no remote mutation. Tests in `src/gitlab.rs` simulate API responses without contacting GitLab. Live project access and private deployment support require separate validation.

## Rehearse the status inspector without a credential

Use a trusted build from the repository root.

```sh
target/release/renovo gitlab-status-replay < fixtures/public-gitlab-status.json
python3 -B scripts/public_lifecycle.py --binary target/release/renovo
```

The first command reads a [synthetic capture](../fixtures/public-gitlab-status.json)
and returns `offline: true` and an `observation` containing the base and
head SHAs and draft IID 42. The second command is the reference workflow's
lifecycle stage. It includes 24 status checks covering both expectation
modes, incomplete transitions, and missing branch data on each pass
even with an empty MR list, plus the separate SCM replay below.

The version 1 envelope contains `schema`, a `scope` with the supervisor
fields except `bearer`, and exactly ten ordered `responses` with `path`
and `body`. Each path must match the next relative GET path constructed
by the inspector. The replay never opens a network connection. A supplied
bearer field, unexpected path, duplicate key, missing response or envelope
larger than 256 KiB invalidates the replay. Keep real credentials and
private captures out of fixtures. An offline result cannot establish
current remote state or grant write authority.

## Offline replay

Run `renovo scm < fixtures/gitlab-replay.json` for a synthetic replay. It
needs no credentials and makes no requests. The basic GitLab list input
continues to work without target revision evidence. A basic list can omit
`diff_refs`. An explicit null means the diff is unavailable and holds the
batch. If present, all three diff hashes must use the same object format
as the row and publisher heads. A different valid diff head holds the
batch. The diff start and ancestor cannot establish the current target.
Basic and strict lists both reject terminal evidence on open rows and
hold while GitLab reports an unstable source or a rebase in progress.

For a strict replay, supply both `base_sha` and `gitlab_base`. Supplying only one, null values
or evidence for a different platform is an error.

- The trusted approval specifies the numeric project ID, namespace ID,
  full project path, target branch name and expected SHA. The supervisor
  must authenticate each separately captured response.
- `gitlab_base.project_metadata` must identify the same active project and
  parent namespace, including nested groups. `gitlab_base.branch` must be
  the observed target branch from that project. The branch tip is checked
  even if there are no open merge requests.
- Each row in `pages` needs a detailed merge request with `project_id` and
  populated `diff_refs`. Use the project-local IID for the ledger. A list
  response alone can omit the diff. Missing evidence is an error.
  Source project IDs must be positive even for other authors. The same
  source project and branch cannot occur twice or equal the target.
  Distinct forks can use the same branch name. If supplied, global MR
  IDs must be positive and unique across pages. Only the last page can
  be empty.
  The source SHA must agree with `diff_refs.head_sha`. Both the diff start
  and common ancestor must equal the approved base. This conservative
  rule holds diverged or outdated diffs, including otherwise valid merges.
  The same three unstable merge statuses and an explicit rebase suspend
  the batch. Closing actors or merge commit SHAs invalidate the open row.

A stale branch tip or a disagreement among valid commit IDs marks the
observation incomplete. Existing ownership checks still apply. The common
ancestor does not establish a current target tip. The branch and merge
requests can change between reads and after capture. Replay cannot prove
simultaneous observations, page completeness, current remote state or
authority to write. Obtain fresh evidence before any publication decision.

### Public API example and hold decisions

The offline lifecycle stage runs
`python3 -B scripts/public_lifecycle.py --binary target/release/renovo`.
It checks a SHA-256-pinned [field projection](../fixtures/public-gitlab.json)
of the [single merge request example in GitLab's API documentation](https://github.com/gitlabhq/gitlabhq/blob/d7b9a6176ab4e279465ba3ee09922cde2b74de47/doc/api/merge_requests.md#L1173).
The projection excludes text, contact details and URLs. This is a published
example. It provides no live authentication, bot identity or proof of freshness.

To verify the projection independently, read lines 1174–1318 of the
pinned Markdown source (Git blob `a76a99154fcc326c7388d15800efe574a30ee943`).
Ignore inline example comments and the final trailing comma. Compare each
fixture field at its original JSON path, including only the numeric ID
from the author object. The source reports `closed_by` and
`merge_commit_sha` as null and `detailed_merge_status` as `mergeable`
on lines 1190, 1219 and 1217 respectively. It omits `rebase_in_progress`.
The replay verifies the SHA-256 of the projected file before modifying
any fields for synthetic cases.

The synthetic ledger uses the example's local IID and commit. Its branch
differs, so the first decision must be `hold_foreign`. The next twelve
controls use a synthetic matching branch to isolate each condition. They
check an unchanged decision, foreign author and fork holds, two stale diff
holds, a manual head change, an absent MR, unavailable commits, an
active rebase, and rejection of duplicate or closed evidence.

Thirteen additional offline observations exercise ledger recovery and
retirement. The example's project-local IID is 133 and its global ID is
155016530. Using the global ID as the publisher record number must produce
an unbound `hold_incomplete`, as must losing the record while the managed
branch remains visible. A `create` proposal needs a complete observation
with both the record and open MR absent.

When a group disappears, an incomplete scan, fork or changed head must
still hold. The manual-edit case moves both the observed SHA and the diff
head, leaving the publisher's recorded head unchanged. Retargeted or merged
rows invalidate the open list. The final cases include a second MR and an
empty terminal page. A repeated source or global ID invalidates the batch,
and a stale diff on the other MR suspends the closure. Only the consistent
control proposes `close` for IID 133. These are independent synthetic
inputs. Rejections require an exact diagnostic and empty stdout.
The GitLab replay never invokes the live command.

### Response shape and retention

Project, branch, commit, author and merge request records require named
JSON fields. The live approval, offline replay envelope and individual
trace entries also require objects. The source-branch query retains at
most one projected merge request. A second result makes the source
ambiguous even if both rows refer to the same target. Extra rows are
consumed without projecting descriptions or retaining a candidate list.
An empty first page still requires the terminal page and the approved
branch tips on both passes.
