# Explicit reviewed local same-identity Pip hash-set branch

`branch-pip-hash-set GROUP BASE_SHA` receives the same complete
independently authenticated [schema-1 hash-set receipt](lockfile.md#same-identity-multi-platform-hashed-requirements-preview)
as `verify-pip-hash-set`. It reruns the same verifier of exact PEP 503
canonical identities, stable selected versions, source/replacement
digests, complete ordered old/new archive receipts, bound unique
hashes and identical old/new wheel-tag identities. Non-target
declarations, hashes, spelling, layout and comments remain untouched.
Only the sealed hash-set proposal, not an arbitrary file map or a
legacy artifact receipt, may enter this separate local constructor.

## Closed actual committed input

Admission requires exactly the one reviewed literal `requirements*.txt`
file, selected original and committed bytes, and current base HEAD.
The complete tracked tree must meet the narrow standalone file profile.
Other requirements or constraints files/directories, Python project
metadata and solver/lock files, Pip configuration, runtime/tool
controls, environment/cache/vendor/wheel/build directories, hidden
alternate owners, nonregular entries or aliases hold. A conventional
`requirements/` directory may contain the one selected file; another
unreviewed requirement under that directory does not grant authority.
Unrelated regular code and documents remain allowed. This is a
conservative recognized-input boundary, not a claim to understand
every possible Python runtime configuration or dependency source.
The independently trusted supervisor still owns artifact provenance,
completeness and target dependency compatibility.

Portable ASCII paths, exact full case-folded uniqueness for every
tracked file and ancestor, no file/directory alias, reserved device,
or trailing-dot/space spelling are required. The roster is bounded to
4,096 tracked files, 512 path bytes, 32 path components and 8 MiB of
alias name data in addition to the existing streaming tree bound.
The supplied snapshot is compared against the actual committed blob;
omitting an alternate tracked owner or deleting it from the worktree
does not authorize the branch.

After the independently reviewed receipt and immutable roster pass,
the existing private index and create-only content-addressed local
ref operation constructs the exact single file modification, rechecks
the original bytes and base, preserves worktree/index and returns the
same commit on an identical retry. It never checks out the candidate,
runs Pip or Python package code, retrieves an artifact or opens a
remote. Generic stage and recovery hold hashed requirements, and
legacy typed recovery does not accept the new receipt. Local withdrawal
remains available; withdrawn candidates cannot be recreated by a
retry. Actual remote staging authority remains separate. The strict
legacy verify/branch/local review/recovery contract remains separate.

## Explicit reviewed local inspection/recovery

`stage-check-pip-hash-set GROUP BASE_SHA TREE COMMIT` accepts the same
complete schema-1 hash-set receipt on private stdin. It reruns the
distinct sealed hash-set verifier and full immutable closed input
roster, verifies current base HEAD, exact original source and the
live direct candidate ref with no recovery ref. The exact tree and
sole parent must agree, the complete raw diff must consist of that
single regular-file modification with unchanged mode, and the immutable
candidate source must equal the exact independently reconstructed
replacement. HEAD and candidate/ref identity are checked again after
reading. The result is read-only, includes `reviewed_only: true` and
`remote_stage: false`, and is not a lease or remote approval.

`restore-pip-hash-set GROUP BASE_SHA TREE COMMIT` independently rechecks
the same receipt and closed original roster, then requires the exact
withdrawn recovery ref, absent live branch and matching whole
candidate diff, bytes, parent and tree. The existing atomic local
ref transaction verifies current HEAD, creates the exact original
candidate branch and deletes its exact recovery ref. A candidate
cannot be restored again when it is already live. Neither generic
nor legacy local restore accepts arbitrary or newer-mode authority;
both old and new receipt types remain distinct. Generic remote
stage stays held after typed observation or recovery. There is
no package execution, registry lookup, full dependency resolution
or remote mutation in either mode.

## Reproducible independent fixture

```sh
python3 -B scripts/pip_hash_set_oracle.py --binary target/release/renovo \
  --branch --stage-check --restore --pip-python /trusted/python
```

The optional local branch mode uses two disposable SHA-1/SHA-256 Git
layouts, compares exact committed candidate bytes and retries, dirty
worktree/index, generic stage/restore and legacy-recovery holds,
and withdrawal. Optional typed stage/recovery binds the same complete
receipt, denies withdrawn observations, restores the exact same
candidate, observes it again and still holds generic stage. The
independent fixed Pip 26.3 comparison then uses
the actual root candidate's committed requirements bytes for its new
version downloads (three supported synthetic target platforms) and
the original requirements for the old downloads; all inputs are inert
metadata-only wheels, no index, package installation, interpreter
import or package execution. Native regressions additionally exercise
root/nested/conventional requirements layouts, independently valid
but stale old/new receipt bytes, hidden alternate tracked
project/constraints/lock/runtime owners, case-folded aliases,
nonregular entries, incomplete artifact sets and changed HEAD. Typed
stage/recovery regressions additionally cover wrong candidate
diff/bytes/mode/tree/sole parent, symbolic refs, a different valid
original review, mismatched legacy/new receipt types, and an exact
candidate omitting a real committed competing owner.
Static tests and source formatting are separate from the native and
actual offline Pip evidence below.

## Verified native and actual offline Pip record

The first evidence covers the explicit hash-set local branch;
the separately verified typed stage/recovery evidence follows.

At exact combined source
`3f290cb973f90bbec050634ed9cb55472a065323327cb2614e121bceb9846204`
(immutable debug executable SHA-256
`e1900ef4a1c74af7a0d43e1b3a69aea6db665542bf2b9b52b76862859ddbb7a3`),
official Rust 1.101.0 private package-clean Nextest passed 100/100
focused cases across fourteen binaries (551 skipped/filtered), focused
all-feature Clippy with warnings denied, format and diff checks passed.
Python 3.12/3.13 static oracle suites each passed 12/12.

Actual pinned Renovate source extraction agreed on all four declarations
with Node 24.22.3. The independently verified exact native preview,
stale-hash hold and empty replan remained unchanged. Both disposable
SHA-1/SHA-256 explicit local candidates matched their exact committed
source and returned the same commit on retry. All two local withdrawals
succeeded; generic stage/restore, legacy-review restore and withdrawn
republish held twice each.

The fixed official Pip 26.3 wheel size 1,950,951 bytes and SHA-256
`f3b60b20ffaadd4415ed7957212a38ac63fa4c5fa375bd0f4a797777940fad13`
were independently rechecked before provisioning the private Python
3.12 tool environment. Its actual `--branch --pip-python` comparison
performed all six admitted offline hash-constrained downloads of the
seven inert wheel fixture inputs, including three downloads using the
actual new committed candidate requirements bytes, and rejected both
deliberately mismatched hash cases. No package installation, worker
or external index request occurred. These results establish this
bounded local reviewed branch and offline artifact acceptance, not a
general Python resolver or remote publication capability.

### Verified typed local hash-set inspection/recovery

At exact combined source
`647a53b04425b9d92cf332520ddb21e884583b73a13175f0949942778a358711`
(immutable debug executable SHA-256
`cba931705d3f34fd302c9ccdb9b5da85a852eb4bf811133e2c7f98fff7382701`),
official Rust 1.101.0 private package-clean Nextest passed 142/142
focused tests across fifteen binaries (552 skipped/filtered), including
the new exact hash-set stage/recovery, wrong receipts/paths/modes/bytes/
parent/ref, omitted committed input and changed HEAD cases. Focused
all-feature Clippy with warnings denied, formatting and diff checks
passed. Python 3.12 and 3.13 fixture suites each passed 22/22.

Actual pinned Renovate source Node 24.22.3 recapture and fixed Pip
26.3 `--branch --stage-check --restore` comparison retained the two
exact local hash-set branches and same-commit retries; two local
withdrawals, generic stage/restore holds, incompatible legacy restore
and withdrawn republish each held/succeeded as specified. Both live
typed observations succeeded; both withdrawn observations held.
Both exact independently reviewed receipts restored their same local
commits, both restored typed observations and same-commit retries
passed, both generic stage checks after restore held, and all four
attempts to restore a live candidate held. All six actual offline
hash-constrained downloads passed (three using the exact committed
new candidate requirements) and two deliberately wrong hashes were
rejected. Package install, worker and external index counts remained
zero. The separate strict legacy fixture also retained exact local
branch, two reviewed observations, one exact reviewed restoration
and the local retry, with generic stage/restore unchanged held.
