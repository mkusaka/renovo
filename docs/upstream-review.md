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
without the generated lock. The next comparison should preserve that hold
and separately record upstream's selected path, the default sibling case,
and the result when a nearer props file has no lock setting.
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
