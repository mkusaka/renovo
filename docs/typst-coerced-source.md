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

## Independent native review and actual comparison

The separate `inspect-typst-coerced` draft checks a closed single
literal preview import, finite supplied index identity, ordered canonical
positive-major numeric release rank and explicit stability (source
coercion, selected raw label and literal remain distinct). Unknown
noncanonical requested rows, same numeric rank duplicates, inconsistent
repository, unsupported file scope and unknown authority are rejected.
Only identifiable unrelated malformed rows are counted separately; they
never establish requested package absence. Canonical exact/partial/current
prefix conventions, source selected literal and read-only exact byte
preview, source milliseconds and independent freshness/age remain
separate. No runtime, artifact or publication authority.

Exact independent source `4d25dd7e589bc590970ddc56c35664a033fd22c0f6b3c8e7622b48f9562d880a` passed official Rust 1.101.0 locked/offline Nextest **623/623 with 13 explicit skips**, fmt and Clippy `-D warnings` (library, binary and five selected integration suites). The immutable 70,862,432-byte debug binary SHA-256 is `2d22c822b88ccb5e48695569814cf246e614b1c1a077624131a1c053dd6b4327`; production module SHA-256 `7733af14d92a55ff9c1d73542fea6ab7db922a3b5f52addea48c2d684e676137`. Exact pinned Node reference comparison then passed 24 source profiles/24 proposals, 10 admitted native profiles/12 exact proposals, 14 explicit scope holds, 26 negative controls and three freshness/age controls. Source comparison is deliberately narrowed, not general semver coercion parity.

```sh
python3 -B scripts/typst_coerced_native_oracle.py RENOVATE_ROOT --binary RENOVO
```

The initial isolated Python `-I` invocation could not import the checked-in comparator; normal repository `-B` invocation passed without source or test changes.
