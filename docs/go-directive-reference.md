# Go module language directive and toolchain source boundary

Pinned Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. The synthetic
source probe executes the actual Go manager extraction, Go directive
versioning, source lookup and in-memory updateDependency code, while
intercepting the GolangVersionDatasource HTTP/cache methods with inert
process-local results. No real registry, Go compiler, module resolution,
solver, file mutation or publication occurs.

## Exact source facts

The datasource default route is
`https://raw.githubusercontent.com/golang/website/HEAD/internal/history/release.go`;
cache key is the registry URL, and its source URL is golang/go. Its actual
line-oriented parser recognizes ordered Version/Date blocks and skips
Future:true rows. Nine release rows with exact UTC dates are observed
from eleven synthetic records (two future excluded), one inert HTTP call.
This is not a verified real website release history.

The fixed 20 manifest profiles exercise 23 actual extracted dependency
rows, 20 source lookup calls, 16 source update proposals/preview strings,
two extraction-level invalid-version skips and 16 versioning controls.
Two explicit scope boundaries are particularly important:

* A `go` language directive and a `toolchain goX.Y.Z` suggestion have
  the same datasource `golang-version` and depName/packageName `go`,
  but different depTypes, versionings, and extracted constraints. The
  first yields `%goMod <=major.minor.x` with semver-coerced, the second
  exact golang constraint. An existing source floor is not proof of
  installed runtime. A toolchain of `default` is not extracted; a partial
  `go1.21` toolchain is extracted with invalid-version. The source also
  ignores an inline-commented floor/toolchain from its exact directive
  regex. A duplicate floor produces two source rows and the first floor's
  constraint rather than detecting a valid single owner.
* Go directive range matching wraps the numeric two/three-component literal
  with npm caret semantics; auto becomes replace. In bump mode, partial
  floor picks the minimum satisfying release except exact presence and sole
  matching precedence; replace selects the maximum satisfying release.
  Exact `1.21.9` absent in the catalog can resolve to `1.22.2` without a
  candidate, while missing `1.99` returns invalid-value. Source bump to
  selected 1.19.5 writes 1.19; bump to selected >=1.20.0 retains the exact
  three-component target. Replace within the same compatible Go 1 range
  retains the literal value and emits no update. The source predicate
  `isValid('01.20')` is true but `isLessThanRange` throws TypeError;
  valid numeric syntax must not imply complete comparator behavior.
* Synthetic hypothetical major 2 source proposals are not safe Go
  manifest mutations: the actual generic gomod major-update path produces
  `go/v2 2.0.0` for both bump and replace. These two exact source outputs
  are intentionally captured; they do not authorize a native preview or
  promote a valid major directive. The actual source normalizes CRLF to
  LF when changing one directive; a safe native exact-span reviewer should
  deliberately preserve non-target bytes and document this byte-level
  difference.
* Source independently edits the old floor to 1.22.2 with an unchanged
  toolchain 1.21.2 and edits the toolchain to 1.22.2 with unchanged floor.
  Joint runtime consistency, Go module support, actual toolchain download,
  go.sum, go.work, build/test/solver and SCM operation are separate gates.
  Native's existing automatic toolchain literal path deliberately keeps Go
  language floors unchanged; source proof must not silently relax that
  boundary or conflate it with a direct module Go checksum receipt.

```sh
python3 -B scripts/go_directive_source_oracle.py RENOVATE_ROOT
```

## Proposed independent read-only slice

A canonical caller-attested official release.go body parser should reject
unknown/ambiguous/duplicated/incomplete row boundaries rather than execute
Go code, pin exact route, raw bytes, clock and policy, and derive release
dates before age checks. Exact closed go.mod owner/roster, one floor,
optional separately checked stable Go 1 toolchain, no competing go.work
or hidden owner, explicit source current resolution and source selected
release versus manifest literal remain distinct. An in-memory source
candidate with higher floor than the separate toolchain must be held or
shown as an explicitly unverified joint constraint; major2 malformed
source preview always holds, unknown version/range/metadata hold.
No generic runtime or write authorization is added. The future native
review is source-only design here, not implemented or accepted by this
record.

Actual fixed source rerun on pinned Node 24.22.3: all 20 profiles, 23
extracted rows/20 lookups, nine dated rows/16 source updates and 16
versioning controls matched independent expected source results and the
exact frozen source JSON. Two offline Python mutation/fixture tests also
passed. The initially exposed leading-zero comparator exception is now
recorded explicitly as TypeError per operation; the complete source
probe is rerun rather than treating the failed run as a pass.

The separate native draft `inspect-go-module-directive` is unbuilt and
unverified: exact one-root closed Go 1 floor with optional compatible
literal toolchain, strict finite canonical release-history block
metadata, distinct source current/minimum/maximum and literal preview.
Known unsafe source major rewrite and floor raised beyond separate
toolchain produce explicit holds, not executable output; non-target
CRLF bytes are intentionally preserved. Freshness and age conditions,
exact hashes and hidden/duplicate authorities hold; existing ordinary
automatic Go floor/lock protections are unchanged. The production draft,
CLI regression tests and fixed source/native comparator must pass
independent official native/lint/actual checks before any integration.

## Native gate completed (2026-12-31 18:56 UTC)

The exact draft source is independently verified, superseding the preceding
unbuilt status for this bounded read-only slice. Source revision
`39f44048f930430c87e0f5fac6b6dd07c6e2e1613102b4111eccf19a17d3162c`;
review module SHA-256
`534e99e3d0c4ad7776e3eb324ecc10e9d9ed48f605c848559f5455829271c3a6`.
Fresh private target, official Rust1.101.0 locked/offline Nextest,
selected library and 10 named integration binaries: **640/640 passed,
13 documented skips** (19.142s tests, 1m47s compilation). Selected
all-feature Clippy library/bins/integration targets with `-D warnings`
passed (1m10s), rustfmt and diff check passed. New actual dependency-info
lists the exact review module. Immutable CLI SHA-256
`914f26e4b56e285a5cd8dd6ac30da1c2a9908fce3445deb494042793a1fe39e4`.

Actual fixed pinned source/native comparison, with the same independent
20-profile/16-source-update freeze: **14 admitted native profiles, 11
proposals, 8 exact in-memory previews, six structure/ownership holds,
two malformed hypothetical major-rewrite holds, one separate toolchain
constraint hold, one exact CRLF-span contrast, 27 negative controls and
four age/response/owner controls**, all required comparisons exit0.
The selected source release, source language constraint, proposed literal,
and separate runtime/toolchain constraint are not conflated. Known
source mismatch in unsafe major rewrite and non-target newline
normalization are deliberate conservative boundaries rather than general
parity. No registry fetch, live Go runtime, artifact resolution, actual
write or publication has been performed.
