# Node release index for ordinary nvm and nodenv pins

## Planned source comparison

The normal label-only snapshot cannot tell whether a numeric Node
release was part of an LTS train. Existing [original Pi evidence](original-node-index.md)
exercises a particular complete tree, not the ordinary standalone
`.nvmrc` or `.node-version` update cycle.

The [source driver](../scripts/node_literal_index_source.py) uses the
same pinned Renovate revision and Node binary as that evidence. It checks
the exact upstream extraction specifications and distribution index, and
reconstructs the existing finite catalogs from their source witnesses.
There is no live registry, installation or project execution.

Both managers are exercised against each profile:

| Profile | Starting literal | Supplied distribution index |
| --- | --- | --- |
| Stable current | 14.15.0 | Original upstream six rows |
| Non-LTS current without a date | 16.0.0 | Original six |
| Allow unstable; single latest bucket | 14.15.0 | Original six |
| Leading v, including NVM comments | v24.19.0 | Six plus seven archived Node 24 releases |
| Latest release marked non-LTS | 24.19.0 | Same, one synthetic flag change |
| Three-day age plus 30-minute buffer | 24.19.0 | Same, one synthetic day change |

The first three profiles use unmodified upstream index bytes, not a
claim that six entries are a complete history. The other profiles are
synthetic combinations of that sample and archived release data.
The NVM comment form follows the extractor spec with the supplied
starting release substituted. NVM strips comments; nodenv only trims.

Only transport and datasource caching are replaced in the pinned Node
worker. It must run the actual schema parser, release projection, manager
and versioning policy, candidate lookup and literal worker, then complete a
fresh lookup against the same source. Each file edit is checked against the
bytes written by the worker inside its own disposable directory. The
record retains ready and pending decisions separately.

This is distinct from npm's staged `node-locked-pin`, a verified
one-file Pi lifecycle, any solver, or approval to send or publish a change.

## Original worker results

Captured with driver commit
`c95a85459424598abe09c916fb7203bb111ae07d5d5f50989483c0e273613112`,
Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and Node 24.22.3
from 2027-01-01T02:09:09Z through 02:09:20Z. The pinned source's
`lib/data/node-js-schedule.json` was independently matched to the same
file in its archive before the run. The [actual observations](../fixtures/node-literal-index.reference.json)
have SHA-256 `b3613531acbd93f8f8b0fdc774b84879be9310fdb6c00153f1668f0e2b9fd376`.

Each of the two managers made the same choices, across 24 fresh in-memory
index reads. The catalog clock was 2027-01-01T00:00:00Z.

| Starting point and control | Edited pin | Fresh lookup |
| --- | --- | --- |
| 14.15.0, upstream six rows | 14.17.6 | No updates |
| 16.0.0, non-LTS current | 16.9.0 | No updates |
| 14.15.0, unstable permitted, no major split | 16.9.0 | No updates |
| v24.19.0, archived train | 24.22.3 | No updates |
| 24.19.0, latest marked non-LTS | 24.22.2 | No updates |
| 24.19.0, latest pushed to Dec 30 | 24.22.2 | 24.22.3 pending, none ready |

An LTS schedule for the major alone was not enough. A stable 14.15.0
excluded both non-LTS 16.x rows; a current release in the same unstable
16.x line could advance. The original worker normalized away the leading
`v` in both files and retained all three NVM comments. In the two recency
scenarios the source carried `v24.22.3` in the initial pending versions
and produced only that pending record when looking up the edited file.

```sh
echo "50fe35a4df02398f741fdffbc666aceca323fcdb7f46d05af93145bf610d0049  $REFERENCE/lib/data/node-js-schedule.json" | sha256sum --check -
python3 -B scripts/node_literal_index_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/node-literal-index.reference.json
```

## Ordinary offline input

Use this snapshot with `renovo plan`, then the **same input** with
`renovo patch GROUP`. This example is a smaller illustrative subset,
not an assertion about the current distribution registry.

```json
{
  "files": {".nvmrc": "# local runtime\nv14.15.0 # pinned\n"},
  "config": "{}",
  "releases": {},
  "time": {"now": 1798761600},
  "node_index": {
    "registry_url": "https://nodejs.org/dist",
    "observed_at": 1798761590,
    "body": "[{\"version\":\"v16.9.0\",\"date\":\"2021-09-07\",\"lts\":false},{\"version\":\"v14.17.6\",\"date\":\"2021-08-30\",\"lts\":\"Fermium\"},{\"version\":\"v14.15.0\",\"date\":\"2020-10-27\",\"lts\":\"Fermium\"}]"
  }
}
```

`node_index` is one supplied JSON response **string**, not a URL to
request. Its shape follows the original Pi distribution observation.
Each recognized `.node-version` or `.nvmrc` must have a single exact
numeric triple, optionally with a leading v. Only NVM accepts comments.
An unsupported sibling such as an asdf Node consumer, a second input for
`node-version:node`, an unobserved current release or a conflicting file
is not a partial success. Unrelated ordinary label inputs and
[GitHub release pages](github-release-literals.md) can coexist.

The index must contain unique v-prefixed numeric triples, within the
512 KiB and 4,096-row limits. Optional UTC dates are not invented when
absent. An LTS name marks a positive source flag; `false` is non-LTS.
Manager/rule stability, the fixed clock, the pinned Node schedule and
release metadata are used together. A configured age uses the 30-minute
default buffer unless overridden. No resolver, public transport, branch
or publication permission is added. Ranges, codenames, general aliases,
live completeness and npm engine updates are not covered here.

With this input only, the plan and patch agree on removing a prior v.
The ordinary reconstruction must first produce the exact original text
with only the numeric version updated. Only then is the observed prefix
removed. Existing label snapshots and generic provider edits retain their
previous behavior.

The [ordinary integration tests](../tests/node_literal_index.rs) exercise
the same effective rows in compact form. The [standalone comparator](../scripts/node_literal_index_native.py)
uses the exact original index inputs, including extra fields unrelated
to the projection. It compares **every** previous-format group across
both binaries, including any remaining updates after each individual edit.

```sh
python3 -B scripts/node_literal_index_native.py \
  --reference-root "$REFERENCE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS_RENOVO"
```

## Independent native comparison

The [recorded CLI runs](ordinary-reference-evidence/independent-6274beeb-node-literal-index.json)
(SHA-256 `b392611fae8d53de760c6e589ff93ba31dffcc401ad5a3fda3e80da6b7b7c969`)
ran from 02:45:56Z to 02:45:58Z on 2027-01-01. All 12 supplied-index
cases matched the source's ready decision and edited bytes, with no
remaining ready group after a fresh lookup (36 commands). Both source
age controls retained a pending update; the ordinary planner does not
report that pending UI. The separate example above took three commands:
the updated file was exactly `# local runtime\n14.17.6 # pinned\n` and
the new plan had no groups.

The previous label format was compared separately in the same 12 cases.
Each executable received 12 plans and a patch plus replan for **each**
of 14 groups. All 40 pairs of stdout bytes matched (80 commands).
These cases make the distinction observable for both managers:

| Input | Supplied distribution index | Previous labels, unchanged |
| --- | --- | --- |
| Stable 14.15.0 | 14.17.6 | 14.17.6 and 16.9.0; 16.9.0 still ready after the first edit |
| v24.19.0 | 24.22.3 | v24.22.3 |
| Latest marked non-LTS | 24.22.2 | 24.22.3 |

* Candidate `6274beeb972dd21b002b489dd932f5cf941bbb97036a1b3c30366ec151c6fba0`,
  source tree `ef556fb127f88eaff86d8062405c0d2b89ed1c819702341e9a586865a9c0b7b1`,
  debug CLI `191dc0477c2753baa0e9846cf2e4bf5ff464a83ff9a9684532933568f3178031`.
* Previous release CLI `dc30bfd1b5c2dc1e96198f977047029c6b375be2c9918599b25fda609c4b34ad`
  from `fd17c4c542a60f982be29df4679dc6d8abb378920377529824c8ea23ce4f52be`.
  Its `src`, `Cargo.toml` and `Cargo.lock` were identical to the candidate's
  immediate parent `6bc2c78e`. These are output comparisons, not timings
  or complete release equivalence.

The gate ran from 02:43:40Z to 02:47:29Z with Rust 1.101.0 stable,
mold 3.1.0, two jobs, debug symbols and incremental compilation disabled.
Formatting and strict Clippy passed; Nextest 0.9.155 passed 22/22 tests
across five binaries, none skipped. The six new cases also checked a
42-row index across the Node 26 LTS boundary, a half-hour age boundary,
a combined update with separate manager policies, exact CRLF and UTF-8
preservation, the generic unchanged prefix behavior, and explicit
holds on unsupported declarations.

```sh
cargo fmt --all -- --check
cargo nextest run --locked --offline --all-features \
  --test node_literal_index --test github_release_literals \
  --test node_lts_plan --test provider_matrix --test planner_manager_age \
  --no-fail-fast --test-threads 4
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

This does not establish live index freshness, support for pending UI,
a Node installation, a branch lifecycle or a permission to publish.
