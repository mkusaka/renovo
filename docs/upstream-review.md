# Reviewing upstream changes

The [source inventory](upstream.md) records module names at the reviewed
Renovate pin. The [provider inventory](provider-inventory.md) compares
names with the offline fixtures. Run `python3 -B scripts/drift.py` to read
the upstream main commit and compare both recursive trees. The summary
reports aggregate counts. No upstream code runs and no credential or
repository write is required.

## Reproducing a comparison offline

Obtain each public GitHub recursive tree response independently for the
exact commit being reviewed. For this observation the two inputs are
the [reviewed tree](https://api.github.com/repos/renovatebot/renovate/git/trees/f9ee0f07010bbb1d12c10a3119d24c4d916ff114?recursive=1)
and the [candidate tree](https://api.github.com/repos/renovatebot/renovate/git/trees/d20d23f28f297b4ff3308e6bb60e7effc05e2a58?recursive=1).
Save the JSON responses as `reviewed.json` and `candidate.json` outside
the checkout. Supply their paths in `REVIEWED` and `CANDIDATE`.

```sh
python3 -B scripts/upstream.py --tree "$REVIEWED"
python3 -B scripts/upstream.py --tree "$REVIEWED" \
  --compare d20d23f28f297b4ff3308e6bb60e7effc05e2a58 \
  --compare-tree "$CANDIDATE"
```

The first command should return 0. The second returns 1 for a difference,
0 for identical inventories and 2 on invalid input. It compares module
tree IDs even when the module's `index.ts` is unchanged. Both responses
must carry the requested revision in `sha`, an explicit `truncated: false`
and unique paths with nonzero object IDs. Duplicate JSON fields and
responses over 16 MiB are rejected. The revision check catches accidentally
swapped captures. It cannot establish the authenticity of a supplied file.

### Checking the reviewed baseline

Both `--compare` and `scripts/drift.py` verify the reviewed inventory
before inspecting a candidate tree or printing a delta. The recorded
SHA-256 covers every recursive path and its Git object ID, including
non-module files and shared logic outside the four enumerated roots.
Reordering the GitHub response has no effect. A missing path, an added
path or an unexpected object ID makes the baseline invalid even if all
module names still match. Two captures claiming the reviewed revision
must have identical path maps. The candidate comparison still reports
module roots and selected root-level reference inputs. The scheduled
summary also counts TypeScript paths. The reference inputs cover Node
version files, npm configuration, the package manifest, pnpm workspace
and lock, patches and TypeScript configuration. Even an isolated change
to one of these inputs produces exit code 1 in comparison mode.

The fingerprint hashes the ASCII bytes of
`json.dumps(sorted(paths.items()), ensure_ascii=True, separators=(",", ":"))`,
where `paths` maps exact path strings to object IDs. The encoded value
has no trailing newline. It excludes response ordering, transport metadata
and individual file modes. It detects drift against a trusted copy of the
report. It does not verify a Git object graph, authenticate the candidate
or approve changes to the pin. Review the source and revision independently
before regenerating the baseline with `--write`.

## Observed comparison

The [comparison](https://github.com/renovatebot/renovate/compare/f9ee0f07010bbb1d12c10a3119d24c4d916ff114...d20d23f28f297b4ff3308e6bb60e7effc05e2a58)
covered 4,865 reviewed paths and 4,869 candidate paths. Both recursive
responses were complete. The commit-addressed endpoints returned the
requested commit SHA in the top-level `sha`. Separate requests using the
underlying [reviewed root tree](https://api.github.com/repos/renovatebot/renovate/git/trees/cfe68a24cda5f5ef0d3503d06a457fb59153b607?recursive=1)
and [candidate root tree](https://api.github.com/repos/renovatebot/renovate/git/trees/39e73872fd65ccfaea7c29b92d13fbff18304acd?recursive=1)
returned the respective tree IDs and identical entry arrays. Use the
commit-addressed responses for this check. The reviewed tree reproduced
the checked-in inventory. All ten changed module and shared roots were modifications.
Three additional reference inputs changed, `package.json`, `pnpm-lock.yaml`
and `pnpm-workspace.yaml`. Review the frozen installation separately from
the source modules. These counts describe changed Git objects only.

| Family | Changed roots |
| --- | --- |
| Manager | `nuget` |
| Datasource | `helm`, `python-version`, `terraform-provider` |
| Platform | `bitbucket`, `bitbucket-server`, `gerrit`, `gitlab` |
| Shared | `lib/config`, `lib/modules` |

No versioning root changed. Under `lib/`, two test-named TypeScript files
were added and two modified. Among the remaining TypeScript files two
were added and ten modified. No TypeScript paths were removed.

Exact identifiers matched 117 of 124 upstream managers and all 86
datasources. The four changed manager and datasource identifiers all
had a fixture entry. Fixture membership cannot establish equivalent
behavior. Review the affected adapters, test shared configuration changes
and rerun the [reference comparisons](oracle.md) before advancing the pin.
This observation did not update the pin or authorize a migration.

## Public policy migration checks

The [best-practices comparison](../scripts/best_practices_oracle.py)
reads the digest-bound [public corpus](../fixtures/public-corpus.json)
at the [recorded revisions](../fixtures/public-refs.json).
It compares every active field in Renovo's normalized JSON with the
upstream JSON5 reader's unexpanded object. Arrays retain their order and
booleans remain distinct from integers. Neither policy needs a key rename.
A repeated migration must return identical bytes. The same upstream
inspection, release-age, grouping, npm check and range expectations apply
before and after normalization.

| Snapshot | Root keys | Unsupported root keys | Unsupported rule keys | Unresolved presets |
| --- | ---: | ---: | ---: | ---: |
| [pi-speed-mode](https://github.com/mkusaka/pi-speed-mode/blob/c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879/renovate.json5) | 7 | 2 | 8 | 1 |
| [eslint-plugin-with-tsc-error](https://github.com/mkusaka/eslint-plugin-with-tsc-error/blob/8b38fd0dee9bfccf23cf63b02d4911f1bf218955/renovate.json5) | 8 | 5 | 0 | 1 |

The native dry run preserved these counts on both inputs. Normalization
drops JSON5 comments. In particular the commented automerge option in the
ESLint configuration stayed inactive. The planner rejected both complete
policies in both representations. The npm and release-age migration flags
failed individually and together without returning partial configuration.
In disposable Git repositories, both `migrate-check` and `migrate-branch`
held the original and normalized policies, leaving references and checkout
files intact. None of these checks authorizes replacing a repository file
with normalized output.

A separate synthetic control rewrites the Pi snapshot to use legacy
`packages`, `regexManagers`, `fileMatch`, `stabilityDays` and the old
`regex` selector. It preserves the manager expressions and rule order.
The native migration restored the exact canonical bytes of the current
policy, including the seven-day rule overrides. These legacy spellings
are test inputs and were absent from the observed repository.

## Shared execution defaults and repository overrides

The only changed TypeScript file under `lib/config` in the observed
comparison was [the options table at the pin](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/config/options/index.ts).
The [candidate options table](https://github.com/renovatebot/renovate/blob/d20d23f28f297b4ff3308e6bb60e7effc05e2a58/lib/config/options/index.ts)
changed the default `dockerSidecarImage` tag from `14.24.3` to `14.27.0`.
Both revisions mark the option as global only. The comparison also
checks the type, default and global scope of `binarySource`,
`allowedCommands`, `allowedEnv` and `exposeAllEnv`. A future change to
these fields requires explicit review before accepting a new baseline.

The [public policy oracle](../scripts/best_practices_oracle.py) reads the
pinned option definitions through Renovate's `getOptions()`. Its native
control isolates the Pi custom manager and workflow so that unrelated
unsupported keys cannot cause an apparent rejection. A synthetic npm
annotation and one matching rule produce exactly one proposed update
from `1.2.3` to `1.2.4`. Each of the two sidecar image values and four
other global overrides is then tried separately at the repository root
and in that rule. All twelve variants must fail with the configuration
error and no plan. These overrides were added for the test. They do
not appear in the captured policy. Neither image is pulled or executed.

The native control passed all thirteen cases against the digest-checked
Pi files using option values read from the reviewed source. Substituting
the candidate defaults triggered the expected comparison failure.
Reproduce the full reference check in the offline public replay with the
reviewed Renovate checkout, staged corpus and native binary.

```sh
python3 -B scripts/best_practices_oracle.py "$REFERENCE" --public "$CORPUS" --binary "$BINARY"
```

## Follow-up upstream inventory

A later read-only comparison validated the
[reviewed tree](https://api.github.com/repos/renovatebot/renovate/git/trees/f9ee0f07010bbb1d12c10a3119d24c4d916ff114?recursive=1)
and compared it with the
[candidate tree](https://api.github.com/repos/renovatebot/renovate/git/trees/7415feefa29e4967ae73567ed702203db69d6aaf?recursive=1).
These are the exact inputs to the
[GitHub comparison](https://github.com/renovatebot/renovate/compare/f9ee0f07010bbb1d12c10a3119d24c4d916ff114...7415feefa29e4967ae73567ed702203db69d6aaf).

| Family | Added | Removed | Modified | Changed roots |
| --- | ---: | ---: | ---: | --- |
| Manager | 0 | 0 | 1 | `nuget` |
| Datasource | 0 | 0 | 3 | `helm`, `python-version`, `terraform-provider` |
| Versioning | 0 | 0 | 0 | — |
| Platform | 0 | 0 | 4 | `bitbucket`, `bitbucket-server`, `gerrit`, `gitlab` |
| Shared library | 0 | 0 | 2 | `config`, `modules` |

Within `lib`, two TypeScript test paths and two other TypeScript paths were
added. Two test paths and ten other TypeScript paths were modified. No
TypeScript paths were removed. The changed reference inputs were
`package.json`, `pnpm-lock.yaml` and `pnpm-workspace.yaml`. The provider
inventory check passed. All changed manager and datasource roots have
matrix identities.

The candidate's NuGet extractor and artifact updater now share a resolver
for custom `NuGetLockFilePath` values. Its tests place a lock in a
repository-level directory using the defining props directory and the
project name. They cover discovery of the existing lock and collection of
its changed bytes after restore. Renovo's existing central-lock fixture
covers this input at its publication boundary. It expects a hold with or
without the generated lock. The independent fixed-source comparison now
covers 15 declarations, nine groups, 15 edits and 12 project lock mappings.
The reviewed candidate finder observed 12 project paths, nine discovered locks
and six differences in discovery versus the original pin, including default
siblings and nearer empty props. Native replay covered 12 snapshots and five
checks in each Git object format; the general central-lock hold remains.
See [the bounded comparison](providers.md#nuget-lock-ownership) and the separate
[explicit leaf verification](nuget.md).
[Candidate lock resolver](https://github.com/renovatebot/renovate/blob/7415feefa29e4967ae73567ed702203db69d6aaf/lib/modules/manager/nuget/lock-file.ts)
· [Renovo lock controls](../tests/nuget_locks.rs)

The changed datasource calls classify cache entries. Helm marks the
canonical HTTPS stable repository index as public after URL resolution.
The Python version lookup and two Terraform provider helper lookups mark
their cache entries public. The offline registry fixtures check supplied
release data. A follow-up cache test should use synthetic public and
private repository URLs, test classification and namespace isolation,
and keep registry requests disabled. Review the frozen reference inputs
before running a candidate oracle. This observation leaves the reviewed
pin in place.
[Helm classifier](https://github.com/renovatebot/renovate/blob/7415feefa29e4967ae73567ed702203db69d6aaf/lib/modules/datasource/helm/url.ts)
· [Python version datasource](https://github.com/renovatebot/renovate/blob/7415feefa29e4967ae73567ed702203db69d6aaf/lib/modules/datasource/python-version/index.ts)
· [Terraform provider datasource](https://github.com/renovatebot/renovate/blob/7415feefa29e4967ae73567ed702203db69d6aaf/lib/modules/datasource/terraform-provider/index.ts)

### Cache classification probe at both reviewed revisions

The [cache-scope oracle](../scripts/cache_scope_oracle.py) compares the fixed
reference and the already reviewed candidate:

~~~sh
python3 -B scripts/cache_scope_oracle.py "$REFERENCE" "$REVIEWED_CANDIDATE"
~~~

Both roots must contain separately verified archives and trusted locked
production dependencies. The script checks their archived runtime sources
before invoking a bounded Node process. All fetch callbacks return unique
synthetic values, network entry points are refused, and the upstream file-cache
writes are confined to an ephemeral directory. No registry request or
credential is supplied.

The two-revision local comparison on 2026-12-31 passed twelve Helm cases.
The pinned default repeats the cached result for all twelve; the later
classifier still admits three canonical HTTPS-equivalent forms, but skips
cache admission for nine other forms (including arbitrary origins, S3,
noncanonical paths, query and user-info). It explicitly sets public cache
policy for Python version and the two fixed public Terraform metadata helpers;
the generic Terraform registry and provider-supplied hash URL calls retain
their existing policy. Six repeated callback controls and six namespace/
private-cache controls passed: different namespaces remain distinct, and a
private callback cannot read or replace the public entry with identical key
while private caching is disabled.

This observes reference behavior only. Renovo mounts no shared host package
cache in the offline worker, and no new cache permissions or connected
registry operation follow from the upstream policy change. A future private
cache must bind its entries and lifetime to the independently approved
repository, job identity/authority and registry scope; generic private
registry results are not made shareable by a provider's public name. Verify [SEC-10](security.md#security-boundaries-and-evidence) against actual
worker state and revocation: if a shared private cache is absent, verify that
absence at runtime, otherwise verify its isolation.

The independent NuGet comparison now covers twelve synthetic project paths
against the proposed revision, with nine discovered locks and six discovery
changes relative to the fixed pin. The fixed XML probe checked 15
declarations; native replay covers twelve snapshots and both local Git object
formats. See the [NuGet boundary evidence](providers.md#nuget-lock-ownership).
Central lock regeneration and upstream pin promotion remain separate gates.

## Route changed roots to existing conformance evidence

`python3 -B scripts/conformance_routes.py --compare COMMIT_SHA` validates
the same pinned recursive inventory, reads but does not execute the candidate
source, and emits a deterministic JSON plan. Pass `--tree REVIEWED_JSON
--compare-tree CANDIDATE_JSON` to repeat the decision offline. It reports
reviewed module identities, added-but-untrusted counts by kind, genuinely
shared module changes, reference input changes and a fixed route-to-evidence
map. It distinguishes a changed ancestor tree from a shared source file.
A new module identifier never becomes a command or a published path; review
it independently.

The routing table selects the existing manifest, registry, planner, SCM
and lifecycle evidence and narrow tests for the changed NuGet, cache and
explicit versioning paths. It requires the complete reference replay after
any module, shared or reference-input change and calls out unsupported
comparators for review. A route is the **minimum** affected gate, not a
proof that all affected behavior has a test. Candidate-specific probes are
bound to the revision they review; they must not silently run code at a new
upstream SHA. The scheduled drift summary also reports the route IDs and
local evidence paths while omitting new untrusted names.

The actual pinned-to-reviewed `7415feefa29e4967ae73567ed702203db69d6aaf`
tree comparison produced eight changed reviewed modules (one manager,
three datasources, four platforms), no added unreviewed modules, one
genuinely shared `lib/config` root and three reference dependency inputs.
The `lib/modules` root was a changed ancestor of reviewed module trees,
not an extra unclassified shared leaf. Twelve local conformance routes
were selected, including the two NuGet review boundaries, cache scope,
SCM lifecycle and a complete reference replay. Four synthetic route tests
and seven drift tests passed. This was read-only planning of what to
recheck at that candidate revision, not an update to the fixed pin.

## Reproducible inventory refresh and exact local revert gate (AC-12)

The actual public GitHub recursive tree endpoints were reread for the reviewed
commit `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and reviewed-but-not-accepted
candidate `7415feefa29e4967ae73567ed702203db69d6aaf`. Both returned their
requested full commit IDs, explicit `truncated:false`, and 4,865 / 4,869
entries. Each fixture preserves every path and object ID as returned, with
revision and truncation metadata; transport URLs and modes unused by the
existing fingerprint are deliberately omitted, not invented. The compressed
projections are fixed regression inputs, not an authenticated Git object graph.

| Fixture | Raw SHA-256 | Raw bytes | gzip SHA-256 |
| --- | --- | ---: | --- |
| pinned | `2f3f3172de47b0581c15ae46f5e79d31af14dbcf81fb01cae5991cb733f90ab5` | 507547 | `6eb5325785cef7fb3ad549cbd69653d4dca4e44c0b063ee25a0d45dd8581f7f1` |
| candidate | `1581fc3c96501d54d135e24d7d4061afb41b2f985481c0bc1f250dd223c01053` | 507945 | `e25894a9d6772884259c67a2cdb29446c91ee0c603b5e8752fd19686ba8fa8d8` |

`python3 -B scripts/upstream_refresh_replay.py` verifies raw bounded lengths,
hashes, full inventory and deterministic exact route output. Actual baseline
check and same-revision comparison returned 0; candidate comparison returned
1 with the ten known module/shared roots and three reference inputs.
Affected routes are exactly the twelve documented gates, with eight reviewed
module identities and no new unreviewed IDs; `lib/config` is the one shared
root. A separate corrupted-projection control rejects before inventory use.
The checked-in actual route JSON SHA-256 is
`a5e86ac20cfd3302f81ab5ee7f21c7efb0fd46e0e5dd1cf38950e55d4e7476ab`.

The replay also creates a disposable local Git repository containing **only**
the generator and original report. It verifies the pinned baseline, changes
the copied exact pin to the already reviewed candidate, regenerates and checks
the candidate report, checks that exactly the two expected files changed,
commits, and normal `git revert --no-edit` restores the exact original tree,
bytes and empty status. There are no remotes, hooks or source execution. This
is an actual update/revert rehearsal of inventory maintenance, not approval to
advance the real pin or evidence of candidate runtime compatibility.

For a real proposed update, independently validate the commit/tree and archive,
run the affected routes and full pinned-to-candidate reference replay before
changing the reviewed pin, inspect the dependency/toolchain and generated
inventories, record exact outcomes and review the normal FF. If a gate fails,
leave the existing pin in place. If an already accepted pin must be backed out,
revert the exact reviewed update commit (do not force-rewrite main), regenerate
and recheck the previous fixed report and provider capability/contract/migration
replay. Restore the corresponding fixed reference archive/dependency receipt;
artifact publication or external human authorization remains separate. No real
pin was advanced by this gate.

Actual local results: both fixed data replay tests passed; the optimized
integrated source `0db511b94dfb25358bcdb0ee65ab2c68f0b4397b1ca0ad89491e6864721e6a26`
(binary SHA-256 `c5628edbf92aa0283f203334a21a131f5ecf59f5b2db03ceb7dd511cd4c10c39`)
then reran actual pinned source/public native migration over 43 snapshots/63
files, both original policies correctly remained semantically unchanged and
held for unsupported executable scope. The original policy source comparison
reconfirmed 793 and 796 resolved rules, all explicit controls, and the
independent release-age/migration replay passed 69 decisions with zero
unexpected differences (four documented skips, two explicit optional-policy
differences). The source pin remains unchanged. This is AC-12's local engineering
evidence; its final integrated main workflow gate is still separate.
