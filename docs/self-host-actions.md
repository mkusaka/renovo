# Pinned workflow self-check

The packaged binary check in [self_host.py](../scripts/self_host.py)
uses the repository's CI, reference and candidate workflows as read-only
fixtures. Run it from the repository root with an already built binary.

```sh
python3 -B scripts/self_host.py --binary target/release/renovo
```

The script counts full action commits and exact pinact labels independently
of the Rust provider. It rejects zero object IDs and conflicting commits
for the same repository and version label before invoking digest review.
Repository names are compared case-insensitively, including when multiple
actions live under different subpaths. For each distinct pin in a file it binds the
source SHA-256, label, old commit and reference count to a synthetic target
commit. It requires the policy review to contain only status, group, type,
age and group size. A positive review cannot return a patch. The script
does not establish that a target exists in the upstream repository.

The normal planner receives future action tags alongside the current runner
and Node.js inputs. Only the expected runtime and runner dependencies may
be extracted. The plan must contain no updates. Four in-memory replays
change every pinact label to use each supported annotation prefix in turn.
They must give the same result. A separate workflow and composite action
exercise local references, a local setup-node lookalike and shell text that
resembles a remote action. No local target is read or executed.

## Updating workflow pins

For workflow changes, run `pinact run -u` in the repository root and review
the diff. The update command can edit workflow files. For a read-only online
check of tag comments against upstream commits, use
`pinact run --fix=false --verify-comment`. For a local syntax check use
`pinact run --fix=false --no-api`. That last command only checks pin syntax.
The Renovo self-check never invokes pinact, queries GitHub, edits files or
creates a grant. It cannot establish which release is latest.

The inventory covers the repository's block-form `uses:` lines and exact
`# vMAJOR.MINOR.PATCH` comments. Local `./` references are excluded from
commit approvals. Empty, dot and parent segments or a revision suffix
on a local path fail this inventory. Re-run the self-check after updating.

## Recorded self-check

With `taiki-e/install-action` at
[`v2.91.13`](https://github.com/taiki-e/install-action/commit/fe39cc19c8f6b1bc171c48a13a5da942d7cdecbd)
in all three files, the native CLI accepted the following inventory.
The six distinct repository and tag pairs matched their GitHub refs
in a separate read-only check. Counts are derived on each run.

| Workflow | Pinned references | File-specific digest reviews |
| --- | ---: | ---: |
| CI | 3 | 2 |
| Reference | 7 | 3 |
| Candidate | 9 | 5 |
| Total | 19 | 10 |

The report also recorded five distinct runner and runtime inputs, four
annotation replays and two local-reference files. The two Cargo projects
contributed 16 direct registry dependencies and zero updates with only
the locked releases supplied.
