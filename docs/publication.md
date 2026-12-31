# GitHub draft boundary

An operator can call `renovo github-draft` for a commit already staged by an independent writer. The input is one private JSON object on stdin, capped at 16 KiB. All fields must come from a trusted supervisor. A repository snapshot or worker cannot authorize this operation.

- `repository` identifies a GitHub.com owner and repository with canonical capitalization.
- `repository_id` and `owner_id` are positive JSON integers from the
  independently approved destination. All three GitHub publication commands
  now require them. Existing callers must add both before upgrading.
- `bot_id` is the independently approved positive GitHub user ID for the PR author. Both `github-draft` and `github-status` require this field. Set it from the authenticated publisher identity before upgrading. The read-only recovery token can belong to a different account.
- `base` is a simple branch name without slashes. `revision` is its approved full lowercase object ID. Use either 40 or 64 hex digits consistently for all local and remote objects. Each endpoint must support the selected Git object format.
- `tree` is the approved tree ID from the local branch plan. `commit` is the exact staged single-parent commit ID.
- `bearer` is an ephemeral repository-scoped credential for reading contents and creating pull requests. Never pass it via arguments, repository files, environment, or logs. This process has no need for registry or Git write credentials.

The publisher verifies commit ancestry and tree and lists pull requests
in all states for the staged head across all bases. A retargeted PR
blocks a retry even when the new base has the same commit. Each query
must return at most one PR and an empty second page. The same positive
GitHub pull request ID, repository-local number, author, draft state and
ref identities must be observed before and after checking the two branch
tips. The writer also matches the ID in a creation response to the fresh
list. The CLI reports the repository-local number. When the supervisor
has already recorded a trusted GitHub PR ID and number, bind both across
retries by sending `"expected_pull":{"id":101,"number":7}` with
`github-status` or `github-draft`. Use the positive numeric REST ID,
not a GraphQL node ID. A missing PR or either changed identifier now
stops the operation. A bound retry cannot create a replacement PR.
Omit the field for an initial creation or an unbound lookup after a
lost response. Explicit null, partial records and use during staging
are rejected.

The author and branch owners have distinct roles. The PR's `user.id`
must match `bot_id`. Both `head.user.id` and `base.user.id` must match
`owner_id` and the corresponding nested repository owner. Missing or
contradictory ownership stops recovery even with matching refs and SHAs.
Open PRs must have explicit null `closed_at` and `merged_at` timestamps.
The GitHub list can omit `merged`, but if present it must be boolean
false. The optional `merged_by` actor must be absent or null. A test
merge SHA alone is valid on an open GitHub PR. A closure between
creation and confirmation is an uncertain write.
Use the read-only recovery procedure and review the existing PR.

An exact existing open draft returns its number without a write. Creation
requires two matching empty observations. The supervisor must bind the
writer credential to the approved bot before invocation. The publisher
checks the author again on the POST response and confirms the PR through
a fresh list after rechecking both refs. These checks cannot undo a
write or make GitHub operations atomic. An error may follow a successful
write, including when a new PR is temporarily missing from list results.
Use the read-only recovery procedure below. The publisher never updates,
closes or merges a PR.

Transport uses a fixed HTTPS host, no inherited curl configuration, redirects or proxy environment, bounded responses and a header pipe. The local tests exercise simulated REST responses. No live PR, credential or repository was used for these tests. The draft command requires a separate writer for Git objects.

The offline SCM join supports snapshot fields from GitHub, GitLab, Gitea,
Forgejo, Bitbucket Cloud, Bitbucket Server, Azure DevOps, AWS CodeCommit,
Gerrit and SCM-Manager. The [GitHub.com reader](github-scm.md) can obtain a bounded snapshot for the same reconciliation logic. A [GitLab.com observer](gitlab.md)
can inspect an approved branch pair using a separate read credential. See [publisher state](lifecycle.md). Draft creation is limited
to GitHub.com. The publisher requires a separate approved repository scope.
It never receives the registry broker's grants.

## Reconstructing an npm manifest

For a group that updates two or more exact pins in a single npm
`package.json`, `patch` can reconstruct the expected bytes in one source
pass. The regular native locator still parses the entire original and
validates each target's manager, datasource, name, file and current value.
Each requested package name must occur only once in the plan. Each
target must match a single literal span. Selected spans must be
disjoint. Missing, ambiguous, unchanged and stale edits fail the group.

Only stable, unprefixed three-component numeric versions qualify. A
replacement cannot change JSON punctuation or another token's identity.
The writer appends unchanged source slices and new literals in source
order, keeping aliases, formatting and unrelated fields intact. It
returns nothing until every target has been checked. This requires one
output buffer, the file's extracted hits and an index of requested edits.

Sequential replay remains active for multiple files, ranges, mixed
managers, custom edits, Bun and all package manager identities
(`npm`, `bun`, `pnpm`, `yarn`, `@yarnpkg/cli-dist`). In particular, moving
Yarn across major versions can change the effective package name used by
the next edit. An audit observer still sees each native transformation in
the requested order and can veto any intermediate step. The existing
1,024-edit audit bound and 16 MiB ordinary CLI snapshot limit still apply.

Validation always reconstructs from the trusted snapshot and compares
the complete proposed file map and exact bytes, even after a successful
dry run. Neither a plan nor a patch authorizes a push or a draft PR.
Revision, path, artifact and Git checks remain in their original stages.

### Direct patch comparison

Using `dense_fixture(512)` from `scripts/scale_gate.py` as stdin to
`renovo patch all`, two fresh invocations per unoptimized Ohm/mold
build produced the same 11,198 stdout bytes. The SHA-256 was
`e5416cfa67adc64ff5d8de6dff390bfa2ef312239b12c371a4f37f430466bfcc`.
The decoded map also matched an independent substitution of all 512
fixture versions from `1.0.0` to `1.1.0`.

| Reconstruction | Wall time, run 1 | Wall time, run 2 |
| --- | ---: | ---: |
| Sequential | 6.9861 s | 9.8413 s |
| One native pass | 0.1093 s | 0.0642 s |

These two samples include process startup and planning under variable
host load. They do not estimate release performance or Git and network
costs. The scale gate also checks a 4,096-pin patch and replans the
result to ensure no updates remain.

### Destination identity

The supervisor must grant metadata reads on the approved repository.
The client confirms the numeric repository ID, numeric owner ID and
canonical full name on entry, immediately before every POST, and before
returning success. The base and head repository objects in a PR must
also match. This detects a transferred project or a name reused after
deletion. A read cannot lock a subsequent write. Restrict the token to
the reviewed repository ID and reconcile an uncertain POST with the
read-only command before retrying.

## Staging an approved commit

`renovo github-stage` uses the private repository and commit approval
fields with a separate credential. It does not require `bot_id`. Only the staging service receives repository contents write
permission. Its `commit` is the approved **local** commit on the exact
content-addressed branch. The controller must approve the source repository,
destination repository and complete tree together. Do not direct a private
tree to a public repository. The command reads only committed regular UTF-8
blob changes with unchanged modes. It rejects additions, removals, symlinks,
mode changes and a mismatched parent, branch or tree. Generic staging
also holds a changed requirements/constraints path if either immutable
blob contains protected hash options; an arbitrary approved Git tree is
not an authenticated package-artifact receipt. The local legacy verified
Pip branch and withdrawal are separate operations.

The writer verifies the remote base, builds a tree over the remote parent
and compares the server's tree ID to the local approval before creating a
commit. It checks the single parent and rechecks the base before issuing a
create-only ref request. Retries accept an existing matching tree and parent.
The response contains the remote commit ID. Review that ID and provide it
to the separately scoped draft service. The remote commit may differ from
the local one because GitHub supplies the author and time.

Git object creation can leave unreachable objects after interruption. A base
move detected after ref creation can leave a staged branch requiring review.
There is no force update, automatic cleanup of divergent branches or merge.
The transport sends proposed content and the validated token through curl's
private configuration pipe. Input approval is limited to 16 KiB. Staged
changes are limited to 256 files, 8 MiB of content and 8 MiB of encoded
request data. The tests simulate REST responses and do not exercise live
GitHub writes.

### Administrative migration drafts

Start with a [checked migration branch](planner.md#checked-local-migration-branch).
Inspect the entire change before approving its tree, including retained
comments and values. Run `renovo stage-check BASE TREE LOCAL_COMMIT` without
credentials, keeping local HEAD at BASE. For a supported standalone Renovate
config path, both that check and `github-stage` regenerate the migration from
committed bytes. They require one file and an exact match. A mixed update,
a formatting-only deviation, a manual edit or a stale HEAD stops staging.
This check covers the supported migration paths only. Embedded configuration
and custom filenames still need independent review.

After separate authorization, use the staging and draft sequence above.
The draft service checks the approved tree and parent remotely. It cannot
repeat local migration validation, so bind its approval to the verified
stage result. A generic draft title does not distinguish an administrative
change. Keep its review separate from dependency update approvals.

## Recovery after a lost response

Before staging, run `renovo stage-check BASE TREE COMMIT` in the trusted
local repository. It reads the approved objects without credentials. If a
staging response is lost, replay the same approval against the same local
commit. Confirm the returned remote ID before authorizing the draft.
If the matching remote branch exists, recovery reads its commit, checks
the exact tree and single parent, and rereads the target, staged ref and
target again. Any mismatch stops this retry without a POST. If the branch
is absent, staging can still create it. Revalidate approval before
invoking the writer even when the previous response was lost.

After a draft timeout, invoke `renovo github-status` with the same approval
fields and a separate read-only credential for repository contents and PRs.
It issues GET requests only. A matching open PR returns its number and draft
state. A null pull_request means no matching PR was observed while both
refs pointed to the approved commits. Revalidate before retrying. A closed
PR, ambiguous history, moved ref, unavailable API or changed tree stops
recovery. Never turn this observation into merge authorization.

If a reviewer has marked the PR ready, status reports `draft: false`.
The writer rejects reuse if draft state is false or missing. It leaves
the existing PR unchanged.

Before reporting a new or reused draft, the writer checks both branch tips
again. A move after the POST returns an error even when the POST response
matched the approval. An open PR can already exist in this case. Use the
read-only recovery flow and obtain a fresh approval for any changed tree.
GitHub can still move a ref after the last observation.

## Local submodule updates

`renovo branch-gitlink BASE_SHA` reads a private JSON approval containing
`revision`, `path`, `current` and `next` on stdin. The supervisor must
independently bind the path to the intended submodule repository and
verify the target commit. Supply full lowercase object IDs of the same
width as the parent repository. The command accepts one existing mode
160000 entry at a conservative relative path. It compares the original
entry and HEAD, builds the replacement tree using a private index and
uses the same create-only ref transaction as manifest updates. A retry
checks both refs together before returning the existing commit.

No submodule URL is read, no objects are fetched and no submodule is
initialized. The parent may lack the target object, so this operation
cannot verify its existence, origin or ancestry. It never edits a
`.gitmodules` branch field. The blob-only GitHub staging path rejects
this tree change. Use this command for reviewed local output only.

## Withdraw and restore a local proposal

Serialize administrative ref and worktree changes with branch creation,
staging and recovery in the trusted local repository. Read the base,
tree and commit from the trusted staging record. With HEAD still at
the approved base, use these commands for a local rehearsal.

```sh
renovo withdraw-local "$base" "$tree" "$commit"
renovo restore-local "$base" "$tree" "$commit"
renovo stage-check "$base" "$tree" "$commit"
```

Withdrawal atomically moves the proposal from the local branch namespace
to `refs/renovo/recovery/BASE/TREE`. Restoration reverses that transaction.
Local branch creation and idempotent retries require an absent recovery
ref for that base and tree in the same transaction. A withdrawn proposal
therefore stays on hold until an explicit restore.
Branch creation, retry, staging and recovery reject symbolic refs in either
slot, including dangling links. Both `stage-check` and `github-stage`
require the direct candidate tip and an absent recovery ref before and
after assembling the local changes. A collision holds staging even if
the candidate still points to the approved commit. These local checks
do not lock the refs during a subsequent remote request.

Both directions verify HEAD, require the recorded tip, tree and single
parent, reject checked-out candidates and require an absent destination.
If the operation is interrupted, inspect both refs before deciding which
direction to retry. A collision leaves the existing destination intact.
Do not mirror recovery refs. Neither operation contacts a remote,
withdraws a PR or revokes a publication approval.

## Offline publication rehearsal

Every stage, draft and status ref observation must return the expected
full ref name, a commit object and the approved object ID. A matching ID
on an unrelated branch or a non-commit response stops reconciliation.
This includes the create-only ref response and the last read after a write.
A hold after submission is not proof that the server did not write.

Run on Linux as a non-root user with Bubblewrap, Git, Python 3 and an
independently reviewed binary. The harness binds a synthetic transport
over curl in a disposable mount namespace. It uses no real credentials
or external requests. Bubblewrap must create a private network namespace
before any simulated publication runs.

```sh
for format in sha1 sha256; do
  python3 -I -B scripts/rehearse_publication.py --binary "$BUILD" --object-format "$format"
done
```

Each simulated transport records its process IDs before checking the
working directory, environment or authorization header. A rejected
transport therefore cannot satisfy a test that requires zero requests.
Missing, zero, negative, overflowing and incorrectly typed actor IDs must
stop both read-only recovery and draft publication before the first GET.
Only the stage role may post trees, commits or refs. Only the draft role
may create a PR. The harness compares exact JSON types and rejects
duplicate fields. Per-invocation write counts include lost responses.

The test loses the ref and draft creation responses, retries with the
original approvals and checks the read-only recovery path. The top-level
counts describe this lost-response sequence. A separate `acknowledged`
sequence delivers both creation responses and requires `created: true`
from both writers. The stage must reread both refs. The draft must reread
both refs and observe the same PR followed by an empty terminal page.
Each sequence requires exactly one tree, commit, ref and draft POST.

For an optional upgrade rehearsal, provide a distinct, independently
reviewed build that supports the same approval and repository identity
checks. The namespace mounts it read-only as the previous writer.

```sh
for format in sha1 sha256; do
  python3 -I -B scripts/rehearse_publication.py --binary "${BUILD:?}" \
    --previous "${PREVIOUS_BUILD:?}" --object-format "$format"
done
```

Only the two calls that lose their responses use the previous build.
The current build handles local planning, all retries, status queries,
acknowledged writes and negative controls. The summary includes
`previous_writers` with `stage` and `draft` in that order only for this
mode. The driver rejects identical builds. A single-build run provides
no evidence of upgrade compatibility.

The `held` controls exercise wrong names, object types, author changes, closed
or merged evidence, pagination drift and movement after draft submission.
During stage recovery, moving the base before or after checking the
staged ref, or moving the staged head itself, must stop the retry without
another POST. A non-null merge actor also blocks a recovery read and
invalidates a previously acknowledged draft on its confirmation list.
A missing author or a bot profile without a numeric ID blocks recovery.
The harness substitutes another ID with the same login in both the creation
response and the independent list that follows it. Each substitution
must stop the writer after a single POST. A changed pull request ID with
the same number also stops both recovery reads and creation confirmation.
A simulated lost postcondition
also checks that the writer cannot report success or send a second POST
when the new PR is missing. These checks cover client behavior against
scripted responses. Live GitHub permissions, rate limits and write races require
independent testing.

### Root inventories for leaf updates

Bun, Yarn and pnpm leaf checks stream root entries one record at a
time. This includes directories such as `.yarn` even when every file
below them has an unrelated name. Inventory and record limits match
the recursive checks (8 MiB of names including terminators, 4,096
bytes per path). Names are compared as bytes with ASCII case folding
for reserved files. Oversized inventories and incomplete records hold
the update. The check stops at the first conflict and reaps Git.

## Local review branches for development pins

A trusted supervisor can stage a same-version pin proposal on a
content-addressed **local** review branch. The three entry points are

- `branch-npm-dev-pins BASE_SHA EXPECTED_SHA256 [--selected]`
- `branch-pnpm-dev-pins BASE_SHA EXPECTED_SHA256 [--selected]`
- `branch-yarn-dev-pins BASE_SHA EXPECTED_SHA256 [--selected]`

Use the [committed verification envelope](public-replay.md#binding-a-consistency-check-to-a-local-commit)
on stdin. Only `schema: 1`, `candidate_manifest` and `candidate_lock`
are accepted. An explicit base and a lower-case 64-digit SHA-256
approval must come from the trusted supervisor through the command
arguments. Never derive approval from unreviewed worker output or
repository configuration. The digest is a public commitment to exact
bytes. It cannot authenticate a caller. Keep this CLI, Git directory and
write permission outside the worker's environment.

Compute SHA-256 over the following **ordered** UTF-8 fields, each
preceded by its byte length as an unsigned 64-bit big-endian integer.
Use the original bytes without normalization, including final newlines.

1. The literal `renovo-dev-pins-v1`.
2. The manager's lock filename, exactly `package-lock.json`,
   `pnpm-lock.yaml` or `yarn.lock`.
3. The literal `all` or `selected` matching the command mode.
4. The full lower-case Git base object ID in ASCII.
5. The original committed Renovate configuration.
6. The original committed `package.json`.
7. The original committed lockfile.
8. The independently approved candidate `package.json`.
9. The independently approved candidate lockfile.

The same graph, scope and repeatability checks as `verify-*-dev-pins
--head` must pass before any write. A matching digest cannot override
a validation failure. The Git transaction compares the committed
originals and current HEAD and preserves the checkout and index. It
creates only the two-file review change, reuses an identical branch
and respects withdrawal and recovery. No push, merge, installation,
new registry resolution or remote operation is performed. The
supervisor remains responsible for original graph provenance, review
and all subsequent policy decisions.

Branch tests use only synthetic data in disposable repositories with
no remotes. The public snapshot replay remains read-only for these
proposals and does not exercise branch creation.

### Computing the approval on a trusted host

First check the exact base commit and obtain its configuration, manifest
and lockfile in a trusted review directory. Establish the original graph
provenance and independently determine the **entire** expected replacement
pair, including formatting and unchanged sections. The approval tool
does not perform these steps or read the proposal queue. Never use
unreviewed files from a worker, repository script or preview command as
the approved pair.

After review, the operator can run this example for an npm subset in a
trusted, immutable directory outside all worker mounts. The file names
are examples and `BASE_SHA` is an independently verified full commit ID.

```sh
python3 scripts/review_pin_digest.py \
  --manager npm --mode selected --base "$BASE_SHA" \
  --config reviewed/renovate.json5 \
  --original-manifest reviewed/before/package.json \
  --original-lock reviewed/before/package-lock.json \
  --approved-manifest reviewed/approved/package.json \
  --approved-lock reviewed/approved/package-lock.json
```

Use `--manager pnpm` or `--manager yarn` for those lockfile formats.
Choose `--mode all` for a command without `--selected`. The helper opens
explicit, nonempty, regular UTF-8 files and preserves original newlines.
It requires a system with no-follow file support. Keep parent directories
under trusted control. Output is a single digest. The helper never
invokes Git, executes a package manager or requests a branch.

Record the digest, mode, manager, base and independent review decision
together in the supervisor's trusted approval store. A separate authorized
operator can pass that stored digest to the branch command when processing
a proposal. Keep approval data and credentials out of the proposal.
Neither a successful hash computation nor an untrusted matching digest
constitutes authorization.

The repeatable interoperability check is
`cargo nextest run --locked --test manager_pins`. It requires Git with
SHA-256 repository support and Python 3. The test supplies independently
specified synthetic file pairs to the Python helper and the Rust CLI.
Each manager runs in a fresh local repository with no remotes, in full
mode on SHA-1 and selected mode on SHA-256. A byte mismatch, stale HEAD
or reused approval after an empty commit must fail without changing refs.

For repositories, pull requests, Git commits, trees and refs, the writer
only deserializes the fields used to check identity, state and ancestry.
The tree creation reply contributes its SHA without retaining the full
tree. A response for an unknown route fails closed. Duplicate
decision fields cause an error. The raw response still counts toward
the one MiB transport cap, including ignored PR bodies and profiles.

### Repository availability at publication

The GitHub publisher requires explicit false values for both `archived`
and `disabled` on the repository metadata and both PR repositories.
Missing or malformed status fields stop validation. An unavailable
repository cannot be accepted by matching its name and numeric IDs alone.
The networkless publication rehearsal changes each flag immediately
before a draft POST and verifies that no write follows.

### Named GitHub records

The supervisor approval must be a JSON object. Commit parents, references,
repository owners, user identities and branch tips also require named
fields in GitHub replies. A list of positional values cannot stand in for
an object. Collection endpoints still require arrays of records. Extra
display metadata remains outside the projection.

### Reviewed paired artifact rehearsal

In addition to the original manifest-only rehearsal, the fixed paired
npm graph can follow the same isolated publication path. This uses the
checked-in `npm_graph.json` receipt fixture (SHA-256
`15e1d7e38bbff1c221f0f0312a52c2db54937ea1c46097197982ca304fecaa9d`),
independently checked by `npm_graph_oracle.py`. The local CLI must
accept the paired artifact review, create the exact new package.json
and package-lock.json as one commit, and return a two-file stage check.
The synthetic GitHub tree request is checked against **both complete
file contents**. The ordinary manifest-only transcript remains mandatory.

The exact optimized executable SHA-256
`c5628edbf92aa0283f203334a21a131f5ecf59f5b2db03ceb7dd511cd4c10c39`
(local source `0db511b94dfb25358bcdb0ee65ab2c68f0b4397b1ca0ad89491e6864721e6a26`)
passed the paired transcript in both SHA-1 and SHA-256 Git repositories:
each 7 client processes / 66 exchanges for lost-response recovery (one
tree, commit, ref and draft POST each), 2 additional acknowledged clients
/ 30 exchanges, and 79 held clients / 364 exchanges. The latter includes
the existing eight deliberately inconsistent creation responses. HEAD,
committed originals, worktree status and candidate bytes were checked.
The 76 local rehearsal unit tests passed.

Reference CI now also runs the paired transcript with its existing
rootless Podman backend. Locally, the ordinary Bubblewrap startup was
blocked by the kernel's NETLINK_ROUTE restriction, so
`python3 -B scripts/rehearse_paired_publication_private.py --binary BINARY`
was used successfully: a freshly created private user/network namespace,
an independently distinct mount and PID namespace, only loopback and
zero route entries, no capabilities, no-new-privileges, a read-only mock
curl and binary, no host workspace or credentials. No network fallback,
real GitHub request, workflow execution or external publication occurred.

This is a synthetic receipt-to-local-Git-to-publication recovery witness,
not an assertion that every original full-tree branch has an approved
artifact, a real remote, or permission to publish.
