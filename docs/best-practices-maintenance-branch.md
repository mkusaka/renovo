# Original best-practices maintenance branch source evidence

Status: source-only. It is not a Renovo branch implementation, generated
lockfile, complete repository plan, SCM status, or write authorization.
Reference: Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The two original raw configurations, manifests, and lock files are read via
the pinned public-corpus hashes; the exact full ordered packageRules digest
is checked. No network, commands from packages, registry requests, package
manager or provider execution are required.

```sh
python3 -B scripts/maintenance_branch_intent_oracle.py RENOVATE_ROOT PUBLIC_CORPUS
```

`--show-rows` includes the raw source-projected results. The fixed oracle
uses actual `extractPackageJson`, `flattenUpdates`, `branchifyUpgrades`,
`isScheduledNow`, `calcLimit`, and `calculatePackageManagerMinimumReleaseAgeMs`.
The 15 configurations (2 hash-bound originals and 13 synthetic controls)
produce 13 maintenance proposals and 143 schedule decisions at explicit
instants (seven UTC/Monday/monthly and four Asia/Tokyo boundary controls).
Two-stage packageRules match traces are independently compared against
actual `flattenUpdates` results; neither original full catalog applies a
rule to the maintenance update.

| Source property | ESLint original (Yarn lock) | Pi original (pnpm lock) |
| --- | --- | --- |
| Branch | `renovate/lock-file-maintenance` | same |
| Proposal update identity | `package.json`, manager `npm`, maintenance true; **no dependency, datasource, target version or new declaration value** | same |
| Source schedule | `* 0-3 * * 1` UTC (Mon 00:00 inclusive, 04:00 exclusive) | same |
| `updateNotScheduled`, `recreateWhen` | true, always | same |
| Auto-merge, platform, type | false, true, PR | true, false, PR |
| Repository concurrency/hourly | 0/0 (unlimited policy) | 10/2 |
| Dashboard and PR-approval flags | false/false | false/false |
| Post update options | `yarnDedupeHighest` | empty |
| Configured branch minimum release age | `7days` | `7 days` |
| Manager minimum age / sync | `3 days` / false | `3 days` / false |
| `calculatePackageManagerMinimumReleaseAgeMs` | null (no synchronized minimum passed by Renovate) | null |

The branch proposal is independent of schedule eligibility and actual lock
presence. A synthetic missing-lock case still has a proposal; it must not
be treated as an artifact. A synthetic weekly maintenance rule explicitly
requesting merge/approval applies on both rule passes. A grouped singleton
uses the `lock-file-maintenance-` group slug in its branch name but loses
its presentation group name. Disabled, monthly, unbounded schedule and
UTC/Tokyo start/stop controls remain distinct. Source manager-scoped age
policy wins over package rules; sync off is null, not a zero-age command,
and sync on with unequal base/manager durations passes their maximum.
Actual package-manager enforcement, package-manager configuration and
network/release availability were not executed. In particular, do not infer
that the raw 7-day ordinary version policy protects a maintenance refresh.

For the two exact full catalogs, a maintenance update has no package name,
dependency name or type, datasource, source URL or current version/value.
The known non-matching rule partition is:

| Catalog | absent-identity selector | other literal manager | distinct `isLockfileUpdate = true` | unresolved | matched (first, second) |
|---|---:|---:|---:|---:|---|
| ESLint 793 | 788 | 4 | 1 | 0 | 0,0 |
| Pi 796 | 789 | 6 | 1 | 0 | 0,0 |

`lockFileMaintenance` is not a per-dependency lockfile update. A future
narrow native projection should reuse the same `ReviewBasis` and exact raw
catalog digest, validate the chosen actual Yarn/pnpm lock graph and trusted
runtime/root quotas, and expose a distinct maintenance branch identity. It
should verify the known non-match partition rather than construct a fake
ordinary dependency or invoke arbitrary matchers. Unknown root/nested
maintenance overrides, branch collisions, manager/workspace ambiguity or
runtime policy must hold. `inside_window` is schedule observation only:
source `update/branch/index.ts` additionally checks existing branch/PR,
dashboard requests and rebase state. None of those external facts can be
inferred from the local proposal. No implicit artifact changes or write
allowance, even when a trusted operator wants an automerge preview.
