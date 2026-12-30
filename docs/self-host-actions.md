# Pinned workflow self-check

The packaged binary check in [self_host.py](../scripts/self_host.py)
uses the repository's CI, reference and candidate workflows as read-only
fixtures. Run it from the repository root with an already built binary.

```sh
python3 -B scripts/self_host.py --binary target/release/renovo
```

The script counts full action commits and exact pinact labels independently
of the Rust provider. For each distinct pin within a file it binds the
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

The initial inventory spans 19 references and 10 file-specific reviews.
Counts are derived on each run. The parser intentionally checks the
repository's pinact convention. Local `./` references are excluded from
commit approvals. Empty, dot and parent segments or a revision suffix
on a local path fail this inventory. The script never edits workflows,
calls GitHub or creates a grant.
