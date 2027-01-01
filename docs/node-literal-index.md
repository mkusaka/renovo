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

Native comparison is pending.
