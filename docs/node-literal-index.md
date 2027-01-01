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
Runtime results and native comparison are pending.
