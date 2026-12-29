# Public manifest replay

The corpus uses nine public repositories under `mkusaka`. Only content hashes,
relative manifest names and aggregate expectations are tracked. Obtain matching
bytes in a private staging directory with one subdirectory per repository.
Run from the Renovo source root with a trusted build.

```sh
python3 -B scripts/public_corpus.py "$SNAPSHOTS" --binary target/release/renovo
```

Inputs are pinned in [the inventory](../fixtures/public-corpus.json). The script
does not fetch repositories, install packages, invoke their scripts, write
changes or submit PRs. A hash mismatch requires separate review. Do not update
expected counts automatically on drift.

## Two distinct checks

1. Try the original JSON5 configuration when present. Both configured projects
   use `config:best-practices`. Renovo rejects them. They also use unsupported
   options such as automatic merging or post-update operations. A successful
   control run cannot establish compatibility with those policies.
2. Extract native dependencies independently and run an explicit control
   policy using numeric loose versioning for GitHub Actions. Keep current Go
   pseudo-versions as evidence. Supply synthetic patch candidates for complete
   triples and synthetic major changes for short action tags and short Ruby
   pessimistic requirements. Compare the same trusted executable through the
   provider protocol, then request each group patch independently. This proves
   neither availability of those versions nor lockfile resolution.

## Baseline

The initial control found 81 dependencies and generated 74 changed groups
without warnings after adding the seven missing Go pseudo-versions to the
test input and selecting loose action tags. Before the input correction,
incomplete lookups correctly prevented patch generation. All 42 Go module
requirements matched their declarations. The first Ruby reader recognized
only two of 21 declarations. The dependency-free Cargo project is a negative
control. Repeated version identities and unversioned or unsupported
declarations can make extraction counts differ from declaration counts.

| Public project | Initial dependencies | Initial changed groups |
|---|---:|---:|
| eslint-plugin-with-tsc-error | 14 | 14 |
| gtok | 5 | 5 |
| lunox | 2 | 2 |
| mcp-shell-server | 15 | 15 |
| modi | 22 | 18 |
| pi-speed-mode | 6 | 6 |
| remelt | 0 | 0 |
| sentry-ruby-issue-repro | 2 | 2 |
| trending | 15 | 12 |

Review [current expectations](../fixtures/public-corpus.json) separately
from the historical baseline. Identical counts alone cannot detect a change
in membership or replacement bytes.

## First expansion

The same nine snapshots now yield 89 dependencies and 82 changed groups.
The three additional Go updates target explicit toolchain directives and
leave minimum language versions alone. Ruby extraction rose to seven of
21 declarations with short pessimistic requirements. The original policies
remain unsupported.

Run `python3 -B scripts/public_go_sums.py "$SNAPSHOTS"` for separate checksum
row inspection. The snapshots contain 622 rows, with 41 requirements covered
by both package and module rows and one by a module row alone. This does not
authenticate the archives.
