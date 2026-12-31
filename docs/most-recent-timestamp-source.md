# Source release metadata timestamp derivation before abandonment

This is independent source-only evidence, not registry completeness,
not actual package abandonment observation, and not a native result.
Pinned revision: `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

The source `lookup/timestamps.ts::calculateMostRecentTimestamp` receives
raw release rows **before** `applyDatasourceFilters`, de-duplication or
candidate selection. It determines the highest version using the
versioning API, then derives `mostRecentTimestamp` only when the first
highest release is not deprecated, has a source-valid timestamp, and no
raw row has a strictly later source-valid timestamp. A lower version's
more recent publication defeats derivation. Invalid version labels can
still contribute to the raw timestamp comparison. Equal highest versions
preserve first occurrence; a later equal label with a newer timestamp
prevents deriving from the first. Do not sort/deduplicate input labels
or filter candidates before applying this stage.

`asTimestamp` normalizes source timestamps only if strictly after
2000-01-01 UTC and strictly before trusted now+24 hours. The exact
boundary values are invalid. An invalid lower timestamp does not block
a valid highest release. A highest prerelease, or the highest Node
major before its LTS start, is still the highest version for this raw
metadata computation: this is not the ordinary candidate stability filter.

When derivation cannot be made, the source keeps an independently
provided `mostRecentTimestamp` (including a provided time outside the raw
release timestamp acceptance window); successful derivation overwrites the
provided value. Source `calculateAbandonment` subsequently uses that
result and strict `mostRecentTimestamp + threshold < now`. Equal at the
threshold is not abandoned. No timestamp means no abandonment judgment,
not a negative result.

`most_recent_timestamp_oracle.py` used actual pinned source functions
with fixed UTC synthetic rows and process-local in-memory stats. On
2026-12-31 UTC: 23/23 source controls pass, 15 derived/provided results,
8 absent timestamps, 7 true abandonment results, 8 false. It checks
highest/deprecated/missing, invalid version/timestamp, duplicate ordering,
provided fallback and overwrite, raw timestamp strict boundaries, future
provided metadata, exact abandonment threshold ±1ms, prerelease and
not-yet-LTS Node highest. No network, real registry, provider or write.

A later native composition should independently bind raw metadata response
scope, digest and observed timestamp to the same exact `ReviewBasis` and
dependency identity. Keep ordered raw release metadata (including invalid
labels and explicit deprecation), provided-most-recent value, timestamp
validity/derivation reasons, and final abandonment decision separate from
the finite source candidate list. Do not infer full registry state from
synthetic/finite candidate observations or silently convert missing metadata
into a non-abandoned judgment. Existing provided-metadata abandonment
inspection remains a separate proven gate; no artifact/SCM action is
justified by this derivation.
