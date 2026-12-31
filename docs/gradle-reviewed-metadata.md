# Typed reviewed Gradle wrapper metadata

`renovo inspect-gradle-version-metadata` preserves the deprecation
metadata that cannot be represented by the legacy name-only Gradle
planning list. It is a versioned read-only inspection, **not** an
ordinary plan, artifact download, cache fetch, update grant or choice
of a release. It never falls back from a held typed observation to an
inventory of raw release names.

A schema 1 request binds these values:

- `base`: exact nonzero lowercase SHA-1/SHA-256.
- `manifest`: matching base, `file` exactly
  `gradle/wrapper/gradle-wrapper.properties`, exact `contents` and
  lowercase `sha256`. The existing wrapper extractor must recognize
  exactly one direct supported Gradle distribution and exact current
  canonical three-component version; checksum-bearing and unsupported
  wrappers remain held by extraction.
- `metadata`: matching base, `datasource: "gradle-version"`,
  `package: "gradle"`, exact reviewed endpoint
  `https://services.gradle.org/versions/all`, raw JSON `body` and
  lowercase `sha256`. The native inspector does not contact the endpoint.
- `trusted`: matching base, manifest/metadata SHA-256, trusted Unix
  seconds `observed_at` and `now`, maximum response age
  `max_response_age_seconds`, effective reviewed `ignore_deprecated`,
  `minimum_release_age_seconds`, `minimum_release_age_buffer_seconds`
  and `timestamp_required`. The exact policy values are a trusted
  review input, not untrusted repository-wide configuration resolution.

Repeated decoded JSON keys, conflicting duplicate version/date/flag
records, non-boolean selection flags, malformed buildTime types,
missing bindings, unsupported yanked semantics, a future observation
and overflowing age plus buffer reject the complete request. Matching
duplicate rows are collapsed without altering the first observed
order. The response-size bound is 4 MiB and the wrapper input bound is
1 MiB. Other unrelated feed fields are not executable.

The output preserves each release's channel (snapshot/nightly),
deprecation (broken), exact raw version, timestamp status, normalized
epoch when supported, after-observation anomaly and candidate decision.
The candidate model compares stable canonical three-component numeric
labels only; two-component labels, RCs and other spellings are visibly
unsupported, never coerced into a selectable literal. Current release
presence is determined against exact three-numeric-token Gradle
equivalence, including e.g. `08.5.0` or `8-5-0`. The first matched
non-excluded observation supplies deprecation, as in the pinned
source; multiple equivalent labels prevent a complete review.

With a present non-deprecated current release and ignore_deprecated
true, a broken candidate is excluded. A current deprecated or missing
release, or explicit ignore_deprecated false, leaves source-compatible
broken candidates visible. Missing current metadata is not a
non-deprecated current: it cannot yield a complete review. The
inspector accepts Gradle's fixed feed format
`yyyyMMddHHmmss±HHMM`, with validated Gregorian calendar and a
numeric UTC offset up to ±14:00. It uses the pinned timestamp window:
strictly later than 2000-01-01 and strictly earlier than trusted
now plus one day. Alternative date formats and malformed nonempty dates
are explicitly held rather than guessed at. This is narrower than
Renovate's general asTimestamp parser.

Minimum release age and its buffer are compared independently of the
trusted age of the fetched response. When a minimum age is active the
exact threshold is sufficient; missing timestamp is held if required.
A missing timestamp may otherwise be source-eligible, whereas future
timestamps are deliberately held even with no minimum age. Releases
dated after the purported response observation invalidate a complete
review. A stale response and an older response whose exact body omits
the candidate do not imply that release metadata is current or complete.

`projection_complete` requires fresh trusted response age, one
equivalent current release, and coverage of all relevant rows under
the finite supported profile. An unsupported label, missing required
candidate date, unsupported candidate timestamp or chronology anomaly
makes it false. Individual row statuses still distinguish the
source-compatible candidate decision from overall reviewed eligibility;
`reviewed_eligible` is true only on an eligible row in a complete
projection. `full_config_supported`, `artifact_complete` and
`executable` always remain false. No ordinary planner, metadata
fetch, branch or artifact authority is implied.

The pinned source oracle exercises real Gradle datasource/filter/age
functions with synthetic intercepted HTTP response objects and the
fixed upstream all.json fixture. It covers non-UTC offsets, boundary
99/100/101 seconds, broken current stable/deprecated/missing cases,
multiple equivalent current labels, ignored deprecation, channel
filtering, stale response boundaries, missing/future/unsupported age
and historical noncanonical labels. The comparison is not a claim
about hosted Renovate behavior or an actual Gradle registry cache.

## Fixed verification

The combined implementation tree
`bcf480d4f85d5c42a333e9e7273779456c9c2db14905d89fa5bdacfa246fcc7f`
passed Ohm Nextest 573/573 (16 environment skips) and Clippy
with warnings denied across library, CLI, Gradle channel/typed
projection, extended providers and lookup matrix. The actual
CLI/source comparison at Renovate pin
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114` covered 18 profiles
(17 synthetic and the fixed upstream all.json), 52 per-release
decisions, seven reviewed eligible rows, twelve intentional
incomplete profiles, zero differences, zero writes, and zero
network requests. The Maven/Gradle age gate was also rerun:
30 candidate decisions and 40 decoder comparisons, zero differences.
Both Python oracle regression tests passed. Pure production
condition SHA-256 is
`c95a50bd0a7af624b7a6a6f7519a798950fc87dbddb66a0d1ed5d9dc2fe67a5f`,
calendar SHA-256 is
`453de170036fb76de53e175fa34e0bbad1da8a572e37275d27d97407d4a09017`.
