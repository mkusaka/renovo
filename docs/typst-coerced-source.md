# Typst import and coerced SemVer: pinned source boundary

This is an independently verified **source-only** compatibility witness for
Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and Node24.22.3.
The existing fixed archive verification checks the actual imported pinned
TypeScript files. The package index and imports are entirely inert synthetic
data; no registry HTTP transport, Typst package or component runtime executes,
and no files/refs are edited by the comparison.

| Actual pinned source path | SHA-256 |
| --- | --- |
| lib/modules/manager/typst/extract.ts | acc5d2c33b1296992088dfd79bcb5ac61c0f0d4537bbf9e474b4b03354e1ab4e |
| lib/modules/datasource/typst/index.ts | f14d919aa230366bdfa7b8a4df53852a2fd16edf653b5edb1dc5514b841abb05 |
| lib/modules/datasource/typst/schema.ts | 45438545fd7a850fed0861d5de5f4c001d2caae630fa08279d616e240824d743 |
| lib/modules/versioning/semver-coerced/index.ts | f6349bf6396fdcbc602df82d0c870cfba6d5fc0f0e39f374de1822204f942357 |

Actual `TypstDatasource.getReleases` uses its own fixed preview index (no
custom registry support), actual schema projection and cache boundary.
The mock method only accepts the exact pinned public index URL and never
contacts it. The synthetic ordered ten releases, another package and
an invalid row are passed through the actual schema: the invalid row is
dropped, the other identity does not enter the requested result, numeric
millisecond timestamps become exact UTC values, and the last row for
an inconsistent repository changes package sourceUrl. Local namespace
is rejected before the GET; a missing preview package does not return
releases. Strict future native metadata review must reject ambiguous
repository/invalid requested rows rather than silently trusting schema
tolerance or claiming real registry provenance.

Actual fixed fixtures: **24 profiles, 26 extracted rows, 19 lookup
invocations (18 mock source calls), 24 source proposals, 17 version
controls and four independent raw-current/literal controls**.
`fixtures/typst-coerced-source.reference.json` SHA-256
`078ad59260d9c9b420de0eac839dd55729e7567334383daafb08d7daf5769d67`.
All previews are compared to the exact in-memory original non-target
bytes via independently spelled out expected selected version, manifest
literal, update kind and skip.

* Source coercion independently exposes validity, singleton, stability,
  numeric ranking and breaking-change classification. Prefixes, leading
  zeros, suffixes, build metadata and arbitrary embedded numeric strings
  are not equivalent to strict exact SemVer literals. For example source
  may select raw `01.4.0` or `release-1.5.0` and may prefer an equally
  ranked last build label. Reversing equal-rank raw rows changes the
  selected raw tag in the exact finite control. Ignoring unstable
  filters labels according to source's separate stability test, not
  ordinary semver prerelease ordering.
* The source manager emits local/unsupported namespace skips, ignores
  both tested line/block comments, and extracts two same-line imports
  separately. Exact missing current retained, partial major/minor and
  range-like source values have separate resolution; a missing partial
  can retain literal source current and yield no update. `latest` is
  invalid before source lookup.
* Selected raw tag and rewritten literal must remain separate: an exact
  current of `1.2.4` resolved to `v1.2.4` strips the new tag's prefix;
  an exact `1.2.3` not resolved via that prefix keeps a selected
  `v2.0.0`. Actual source can emit such prefixed or coerced literals;
  source behavior alone does not verify that Typst's runtime accepts
  the candidate.

Reproduce using the fixed reference and Node:

```sh
python3 -B scripts/typst_coerced_source_oracle.py RENOVATE_ROOT
```

Future strict native slice can separately bind canonical single root
Typst literal import, closed supplied exact metadata identity and dated
ordered stable candidates, exact source current vs selected release vs
manifest literal and conservative holds for raw coercion/ties, aliases,
ambiguous source and unsupported runtime validation. No live registry,
archive authenticity, Typst execution, generic artifact/write/worker or
publication authority is implied. This source-only result does not yet
classify `semver-coerced` as a verified native comparator.
