# Fixed ordinary custom.regex combination source scope

Pinned Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, exact upstream
`lib/modules/manager/custom/regex/index.spec.ts` SHA
`e84dfe3417bba903ba00d477a110f51a7389b4f4057cf8263695c18b1da9a148`,
`__fixtures__/ansible.yml` SHA
`86333cce3383d467dcaac80d73a86fdccd6bb007810f6aaf9304e37a7807e5b4`.
Source `handleCombination` merges pattern matches, retaining the version
pattern's `replaceString`. Later matching values override earlier ones in
upstream. This is broader than the intended narrow ordinary native scope.

Actual source replay `scripts/custom_regex_combination_source_oracle.py`
exit 0 (2.98s): seven cases, six complete ordinary source extraction / fixed
synthetic lookup / literal edit / fresh replan, twelve in-memory lookups,
five changed files and one already-current case, plus one ambiguous source
extraction-only observation. No actual registry/digest lookup, workflow,
package/tool execution, provider/Git/PR operation or authority.

- Exact upstream Ansible fixture direct split fields, reversed source
  pattern order, and a three-present-field registry/repository name
  template: `prom/prometheus` or `docker.io/prom/prometheus`,
  `v2.21.0` to `v2.21.1`. The independent version line is the replacement
  string; unrelated `someother_version` remains exactly unchanged.
- Controlled ordinary npm separate name/datasource/version captures,
  scoped name template with version first, and already-current head.
  `1.2.3` to `1.2.4` exact literal, CRLF/other equal text preserved.
- The pinned ambiguous multiple-match source fixture extracts
  `prom/prometheus` with `0.12.0` (upstream last-wins). Only extraction is
  observed for that row; no lookup/edit/fresh stage is performed. Native
  must hold this shape, not silently choose a last-wins declaration.

`fixtures/custom-regex-combination.reference.json` SHA-256
`3663f9bf740893259fbd1a7c2ea2c4f824d15fd24f34bb7c12ab8800a8751811`.
All expectations are independent source output and fixed input byte data.
The native implementation admits the narrow split declaration only: 2–8
expressions; each contributes exactly one disjoint nonempty match; unique
named groups; a separate expression with a single unambiguous `currentValue`
capture; existing literal/named templates only. No registry override, digest
replacement, or last-wins interpretation. Partial, duplicate, overlapping
or otherwise ambiguous matches hold. Unrelated no-match files remain empty.
The existing native literal edit and whole-file dependency re-extraction
are reused; previous independent/recursive/Docker manager paths unchanged.

## Actual native verification

Verified production `259e3469756be192672efc5dd3e9a186c70454a1cbfb9117bae832844d16c454`.
Official fixed Rust 1.101.0, locked offline dependencies, jobs=1 private target,
no debug info/incremental, mold, standard Cargo test runner.

- `cargo fmt --all -- --check` pass; `cargo test --locked --offline --all-features --test custom_manager --test custom_docker -- --test-threads=4`:
  **19/19** passed (13 custom manager including both new ordinary source and
  ambiguity-scope tests, 6 existing Docker manager; zero failed/ignored/
  filtered). Build 2m45s. Exact source six ordinary extract/selection/literal/
  fresh comparisons and one ambiguous source last-wins row held, ordinary
  missing/duplicate/overlap match boundaries and old manager regressions.
- Strict lib/bin/custom manager/custom Docker Clippy `-D warnings` passed
  1m13s and debug CLI build passed.
- Independent native CLI first comparator attempt held at a mechanical
  `groups[].updates` Python key error. The actual unchanged existing CLI
  wire is `groups[].jobs[].updates`; corrected only flattening the wire,
  with no production/source fixture/expected results/test changes. The
  exact same binary/comparison re-run passed: seven cases, six full
  ordinary extract/plan/patch/fresh, five exact edited texts and one
  already-current; one explicit ambiguity extraction hold; external
  operations 0. Both initial and corrected logs retained.
- Durable new archive `c-evidence/custom-regex-combination-259e3469/renovo.gz`,
  gzip SHA-256
  `46f66e45bab2d685bdc628979923c26cd310e0d87cec9f735f6a32f030efec49`,
  original and restored binary SHA-256
  `fea7e5e85bd27ae11c11dc36b2b34f24919506e36e63165fa1ceada90fc417fc`,
  14,967,661 bytes, bytewise cmp passed. Ordinary/Clippy/debug/independent/
  hash logs retained alongside. Private compiler target cleaned 671.1 MiB.

No claim is made for general upstream last-wins or multi-literal combination,
custom datasource overrides, dynamic templates, digest edits, real registry
metadata, full artifact/worker behavior or live operations.
