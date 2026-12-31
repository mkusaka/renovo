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
retry. A separate independently reviewed hash-set recovery and actual
remote staging authority are not added by this mode. The strict
legacy verify/branch/local review/recovery contract remains separate.

## Reproducible independent fixture

```sh
python3 -B scripts/pip_hash_set_oracle.py --binary target/release/renovo \
  --branch --pip-python /trusted/python
```

The optional local branch mode uses two disposable SHA-1/SHA-256 Git
layouts, compares exact committed candidate bytes and retries, dirty
worktree/index, generic stage/restore and legacy-recovery holds,
and withdrawal. The independent fixed Pip 26.3 comparison then uses
the actual root candidate's committed requirements bytes for its new
version downloads (three supported synthetic target platforms) and
the original requirements for the old downloads; all inputs are inert
metadata-only wheels, no index, package installation, interpreter
import or package execution. Native regressions additionally exercise
root/nested/conventional requirements layouts, independently valid
but stale old/new receipt bytes, hidden alternate tracked
project/constraints/lock/runtime owners, case-folded aliases,
nonregular entries, incomplete artifact sets and changed HEAD.
Static tests and source formatting are separate from the native and
actual offline Pip evidence below.

## Verified native and actual offline Pip record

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
