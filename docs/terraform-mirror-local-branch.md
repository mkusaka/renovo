# Explicit reviewed local Terraform provider mirror branch

`branch-terraform-provider-lock GROUP BASE_SHA` takes the same complete
[independently reviewed mirror proposal](lockfile.md#reviewed-terraform-mirror-provider-lock-proposal)
as `verify-terraform-provider-lock`. Only the sealed proposal from the
existing canonical provider root and explicit complete platform
receipt verifier can enter the separate local publisher. It does not
run Terraform, resolve a provider, install or execute a provider,
contact a registry, or authorize remote activity. The supervisor must
still authenticate the exact provider archive/ZIP inventories,
registry identity, hash receipts, selected platform roster,
configuration root and any external execution influences.

## Closed committed root

The local Git admission requires one exact non-override literal
`.tf` provider root and its sibling `.terraform.lock.hcl`. Both
regular committed blobs must equal the full independently reviewed
original snapshot, and the actual HEAD must equal that original
revision. The full committed tree must be compatible with the narrow
standalone profile: other `.tf`/`.tf.json`, variable files,
HCL/alternate lock files, override files, state/plan files, Terraform
runtime/CLI configuration, plugin/module/vendor directories, OpenTofu
or wrapper/tool controls, extra project roots and nonregular entries
hold. An omitted or deleted working-tree marker is still visible in the
immutable tree. This is deliberately conservative and does not claim
that every such alternate file necessarily influences the selected
root. Ordinary unrelated regular documents or source files without
these controls remain permitted.

Portable ASCII input is required, with full case-folded spelling
uniqueness at every tracked path/ancestor, no file-directory aliases,
reserved device names or trailing-space/dot aliases. The local roster
scan is bounded to 4,096 tracked files, 512 bytes and 32 components per
path, and 8 MiB of alias-name data, in addition to the shared streaming
tree limits. The existing provider mirror verifier supplies exactly
the selected new manifest and lock; all nonselected provider versions,
constraints and canonical h1 rows remain unchanged. The sealed
receipt still requires old and new archive evidence for every
requested platform, even if platform h1 values deduplicate.

The existing private-index content-addressed create-only branch/CAS
then verifies the original blobs and current HEAD again, preserving
staged and unstaged state and avoiding candidate checkout. An identical
retry returns the same commit. Generic `stage-check` and
`restore-local` still hold this artifact-specific change. The local
withdrawal remains available, and its durable recovery ref prevents
ordinary retry from re-creating the branch. Separate independently
reviewed stage/recovery or actual provider worker authority has not been
introduced.

## Independent fixture comparison

```sh
python3 -B scripts/terraform_lock_oracle.py --terraform /trusted/terraform \
  --binary target/release/renovo --branch
```

The additional branch mode uses the same fixed official Terraform
1.17.3 local filesystem mirror comparison containing only inert
synthetic provider ZIP data. Three admitted exact pair layouts (two
Linux platforms, nested qualified mixed platform/both-provider update,
deduplicated platform h1) become disposable local SHA-1/SHA-256 Git
candidates. The oracle checks exact committed bytes, same-commit
retry, unchanged dirty worktree/index, the generic stage and restore
holds and withdrawal. It independently replays only the SDK
`providers lock -fs-mirror=...` command with the complete matching
platform roster and committed candidate bytes; the lock must remain
identical. The incomplete-platform receipt must still hold before any
local branch operation.

Native negative fixtures exercise hidden committed root/config/state
controls, path aliases, other independently valid but wrong original
pairs, stale HEAD, override inputs, missing platform evidence and
nonregular tracked entries. No actual provider executable, Terraform
init/plan/apply, real registry, credentials, user repository or remote
stage participates in this comparison.

## Verified native and SDK record

At exact combined native source
`049ff54860b425c9db0dc603e119ca5657cdd86fe41eda34727ec7dc815bc2af`
(immutable private debug binary SHA-256
`54e05d2570848e496b8bcecd233ff47ec64134933fd1e955cbb6d3744f74f7bb`),
official Rust 1.101.0 Nextest passed 85/85 focused tests across thirteen
binaries (558 skipped or filtered); the private, package-clean target,
all-feature focused Clippy with warnings denied, formatting and diff
checks passed. Python 3.12/3.13 static SDK-oracle suites each passed 9/9.

The actual fixed Terraform 1.17.3 `--branch` run independently
constructed and repeated all seven reference locks, verified the three
admitted native exact pairs and frozen repeats, the three empty replans,
three stale/ordinary holds and incomplete platform receipt rejection.
All three added explicit local reviewed branches had the exact
two committed candidate blobs, identical retry commit, independent
mirror lock repeat, unchanged worktree/index and successful withdrawal.
Generic stage/restore and ordinary withdrawn republish each held
three times; the incomplete-platform branch request also held. The run
used only the isolated synthetic filesystem mirror and
`providers lock -fs-mirror`; no provider execution or remote operation.
