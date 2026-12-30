# Read-only GitHub reconciliation

Run `renovo github-scm` from a trusted supervisor. It joins observed open
pull requests to the approved ledger using the same reconciliation logic as
the [offline snapshot reader](lifecycle.md). It performs no remote writes.
The output is a private array of proposed decisions. An error or hold must
stop the corresponding action.

## Supervisor envelope

Send a single private JSON object on stdin. Keep it out of workers, repository
files, command arguments, environment variables and logs. The object accepts
these fields only.

| Field | Meaning |
| --- | --- |
| repository | Canonical GitHub.com owner and repository separated by a slash |
| repository_id | Approved positive numeric repository ID |
| owner_id | Approved positive numeric owner ID |
| bot_id | Positive numeric user ID of the PR author in the publisher ledger |
| base | Target branch, a single conservative ASCII path component |
| base_sha | Approved current target commit, 40 or 64 lowercase hexadecimal digits, with a single width throughout the live snapshot |
| desired | Array of planned groups |
| records | Trusted ledger entries containing number, group, branch and head |
| expected_pulls | Optional complete list of GitHub REST ID and number pairs from the publisher ledger |
| complete | Set to false for any incomplete planning input or failed job |
| bearer | Short-lived repository credential with read access to metadata, contents and pull requests |

The supervisor must issue the credential specifically for this repository
and authenticate the envelope. The reader checks returned identities and
does not introspect the token's permission grants. Use a distinct credential
for any later staging or publication operation.

For a ledger with one entry numbered 2, a controller can bind its identity
across scans using `"expected_pulls":[{"number":2,"id":102}]`. The ID is
the positive numeric REST ID from an independent receipt. Supply exactly
one pair per ledger entry. Null, duplicate IDs or numbers, extra entries
and partial lists fail before the first GET. If a pinned PR disappears or
its ID changes, the scan stops before any source branch lookup. Other open
PRs still participate in both page reads. Omit this optional field only
when the ledger has no independent IDs. The same pair can be supplied
to [draft recovery](publication.md) as a single `expected_pull`.

## Consistency checks

1. Confirm the [repository](https://docs.github.com/en/rest/repos/repos)
   ID, exact full name and owner ID and read the approved target tip.
   The repository GET and each PR ref in the approved repository must
   explicitly report both `archived` and `disabled` as false. Missing
   or null flags leave availability unverified.
2. List [open pull requests](https://docs.github.com/en/rest/pulls/pulls)
   filtered by base, sorted by ascending creation time. Continue through
   an empty page. Each live row requires both a positive GitHub PR ID
   and its positive repository-local number. Reject repeated IDs,
   repeated numbers, repeated source branches in
   the same head repository, a nonempty page after a short page, stale
   base metadata or a different target repository. A fork cannot claim
   the approved full repository name under a different numeric ID.
   An open PR cannot report a completed merge or use the same project
   and branch as both source and target.
3. Verify the [branch tip](https://docs.github.com/en/rest/branches/branches)
   of each matching ledger entry in the same repository, for the bot only.
   Only trusted branch names under `renovo/` can cause a source tip read.
   A fork cannot direct a request. A missing ledger PR or disagreement
   between a branch tip and an observed PR holds the batch.
4. Repeat the complete list, comparing one page at a time against the
   original ordered rows through the empty terminal page. Reject changes
   to the order, PR ID, author, repository or ref data. Ignore titles, descriptions
   and other display metadata. Recheck the same approved source tips, then
   the target and repository. A source tip mismatch on either pass holds
   the batch even if both PR lists agree. If an approved
   head has changed coherently in the PR and branch, hold that PR for
   manual review. Recheck identities and SHAs in any later writer.

These reads cannot provide a transaction or detect a transient change that
reverts between reads. The adapter accepts at most 4 MiB of input, 64
tracked branches and 1,000 open PRs, using 50 rows per page. Two repository
reads, two target reads, at most 42 page reads and at most 128 source tip
reads share the same collection budget. It permits
64 MiB of aggregate responses, with at most 16 MiB for each response,
a 20-second request timeout and a 90-second limit for starting new reads.
Exceeding a limit returns an error. Transport and parsing failures never
produce a partial decision set. Tests in `src/scm/github.rs` use synthetic
responses, including repeated pages, changed observations and forks.

### REST response checks

Use raw GitHub REST response fields. Normalized connector output can omit
repository availability or replace nested ref objects with strings.
The repository-local PR number remains the ledger key. The independent
global ID detects substitutions during live pagination and refresh.

A read-only sample of the first three open PRs in `renovatebot/renovate`
(sorted by ascending creation time) returned numbers 34521, 35865 and
36341. All had distinct positive global IDs, explicit availability flags
on both repositories and null terminal timestamps. The `merged` Boolean
was absent. One was local and two were from forks. A second list read
matched the selected identities. The `mkusaka/renovo` main query was empty
at `1c1096287739` and the target branch response used a 64-digit SHA. These observations
check response shapes only. No PR contents, credentials or remote
publication approvals are stored. The empty query cannot demonstrate
ownership of a live PR.

## Offline replay

Run the synthetic example without a credential or network access.

```sh
renovo scm < fixtures/github-replay.json
```

The [fixture](../fixtures/github-replay.json) has one unchanged tracked PR.
Use the ordinary offline GitHub envelope plus both of the following fields.

- `base_sha` is a trusted, independently approved commit with 40 or 64
  lowercase hexadecimal digits. The branch, PR bases, PR heads and ledger
  heads must all use the same width. Other platforms retain their own rules.
- `github_base` contains the approved `repository` and numeric `owner_id`,
  a `repository_metadata` object from the repository GET, and a `branch`
  object from the target branch GET. The approved repository ID remains
  in the outer envelope.

A stale branch tip holds the entire batch even when the PR list is empty.
Every row must carry the observed `base.sha`. Repository IDs, canonical
names, owner IDs and the target branch must agree. The same explicit
availability checks apply to strict offline evidence. Mismatched identities,
malformed SHAs or only one of the two fields cause an error. Supplying
neither retains the basic offline reader without target verification.
Explicit null values cannot select this fallback.

The supervisor must authenticate the captures and verify freshness,
pagination and source tips. Offline replay cannot establish when the data
was read. Never copy the credential into either the snapshot or its output.

## Main push canary

Only a push to the upstream main branch runs the isolated read-only job.
It builds with checkout persistence disabled. The final supervisor step
accepts a job token limited to contents and pull request reads and sends
it over stdin to a child with an empty environment. The supervisor removes
the token from its own environment before validating event fields. A failed
pipe write or timeout ends the run with no file fallback or automatic retry.
The event supplies the approved owner ID, repository ID and revision.
The actor ID is a placeholder and cannot establish publication authority.
Each successful canary collection uses 6 to 46 GETs with no matching
source branch. Across three observations and three stale-identity
controls this costs 22 to 142 GETs. The supervisor limits each invocation
to 120 seconds. A stable but untracked `renovo/` source holds the batch
and prevents the complete canary from reporting a create proposal.

An intentionally incomplete synthetic plan must return exactly one
`hold_incomplete` decision after both remote observations. A second read-only
invocation with the same empty ledger, target revision and synthetic
group marks the plan complete. It must propose exactly one `create`
decision without calling a writer. The third observation adds one
synthetic ledger entry for the same group to the complete plan. It
uses the maximum unsigned 64-bit PR number and a revision-scoped branch.
The reader must report exactly one `hold_incomplete` with both `number`
and `expected_head` null. A matching open PR fails the control, even
if another condition also holds the batch. This checks loss of an
expected open PR without assuming that the chosen number is unused.
A moved tip or inconsistent response fails the job. The run cannot exercise draft creation,
updates or merging. Review the newest main run if an older revision moved.

### Live negative controls

After the three observations the canary restores the empty ledger
and complete plan. It then changes only the approved repository
ID, only the owner ID and only the base commit in three separate requests.
The destination URL remains the same. Each request must produce a stale
snapshot error and no decision data. A failed transport cannot satisfy
the check. No staging, PR or merge command runs in this job.

## Historical ownership controls

The offline [Actions history replay](provider-interop.md) checks PRs
[477](https://github.com/mkusaka/ghactivity/pull/477) and
[487](https://github.com/mkusaka/ghactivity/pull/487). The repository
metadata projection matches both nested repositories on both PRs.
The independent branch tip is simulated from the historical base SHA.
The real closed rows are rejected by the open-PR reader. Simulating
an open PR on the original Renovate branch produces a foreign hold.
Only mapping its source to the synthetic ledger branch yields unchanged.

Further controls change the author, fork, repository ID, owner,
archive flag, recorded head, target SHA or pagination. A duplicate PR
or inconsistent identity invalidates the snapshot. A moved target
holds the entire plan. These runs cannot establish current ownership
or authorize a write.

### Recovering ownership and retiring a group

Nine further observations per PR exercise the same read-only CLI
against a synthetic ledger and the two historical CodeQL updates.
Each observation stands alone. No real PR is reopened or closed.

| Evidence | Expected decision |
| --- | --- |
| Mapped open PR without a publisher record | `hold_incomplete` |
| Publisher record without an open PR in the response | `hold_incomplete` |
| Complete observation with both absent and the group desired | `create` |
| Matching group with both updates in reverse order | `unchanged` |
| Incomplete plan missing one or both updates | `hold_incomplete` in both cases |
| Group withdrawn but PR belongs to a different author | `hold_foreign` |
| Group withdrawn but the observed head moved | `hold_manual` |
| Complete withdrawal with matching owner, branch and head | `close` |

The first three decisions must have no PR number or head precondition.
The remaining decisions carry the observed number and head. The moved
head control substitutes the recorded merge SHA to ensure the CLI
reports the newly observed revision instead of the stale ledger value.
The two native replays passed all 21 SCM and 10 lifecycle checks per PR.
No authenticated API call or publication was part of this comparison.

### Live response boundaries

The live reader projects each pull request from a named JSON object. Its
head, base, repository, author and owner must also be objects. A missing
`closed_at` or `merged_at` is incomplete evidence. An open pull request
must explicitly supply null for both. The reader rejects a 51st row
while decoding each page, including on the confirmation pass. It still
requires the terminal empty page and rejects trailing input.

These checks apply to the live pull list. Offline snapshots retain their
existing compatibility rules. A valid list does not authorize a write.
