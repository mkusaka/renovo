# Original best-practices profiles: metadata timestamp and abandonment order

Source-only oracle against fixed Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, not an implementation, actual provider check or release-readiness assertion. Run with the fixed public corpus and source observations:

```sh
python3 scripts/original_metadata_stage_oracle.py /path/to/renovate-reference /path/to/public-corpus --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json
```

The source observations file has SHA-256 `de1a578ebf268a2d1941b1701dd20c40969b04ae986e0ef56f7edc4c806a0231`. It supplies exact current-version/source URL metadata for the public ESLint and Pi profile inputs, **not** release history or actual registry abandonment. The oracle replays the fixed npm metadata decoder and source URL addition against those bytes. It extracts the original manifest and lock, validates exact current identity, then resolves the full raw 793-rule ESLint / 796-rule Pi profiles and runs pre-lookup and source-URL rules. There are 14 ESLint dependencies and 6 Pi dependencies including packageManager (three other ESLint and two other Pi extraction categories are reported separately). All 20 known source URLs are preserved; no credentials, package execution, network, artifact generation, PR operation or merge is performed.

We run the actual pre-lookup order `calculateMostRecentTimestamp(versioning, rawResult)` then `calculateAbandonment(result, preConfig)` independently of later datasource candidate filtering and source-URL policy. The raw release rows (12 per exact identity) are controlled synthetic observations, not actual registry histories. Source applies the one-year threshold of **31,557,600,000 ms** to 17 identities; three `@types/*` identities disable this judgment (one is Node versioning, the others npm). In these exact profiles the pre-lookup and post-source threshold/versioning agree; this equality does not license moving the stage for other configurations.

Fixed-time source result: **20 exact current observations, 240 metadata decisions, 160 timestamps present, 51 abandoned, 85 not abandoned, 104 no abandonment judgment**. Verified controls include equality and both sides of the threshold, newest lower/invalid release defeating the highest-version's timestamp, provided fallback old/recent, deprecation, first duplicate ordering, exclusive 2000 and now-plus-one-day bounds, and a raw highest release before ordinary stable-candidate filtering. A missing/invalid/disqualified timestamp is not equivalent to `not abandoned`; a disabled threshold is not equivalent to zero. A candidate may have a different metadata age than raw package abandonment. This oracle deliberately does not infer actual package age from the stored current version/source observation or claim actual full-registry policy coverage.

## Verified native finite raw metadata stage

`renovo inspect-best-practices-metadata-stage` uses the same original
`ReviewBasis`, manifest, exact raw config/ordered rules, old lock graph and
recommended-group input as the other read-only composite stages. It checks
all original root `dependencies`/`devDependencies` and the Pi pnpm
`packageManager` identity against the manifest and old graph. Missing rows,
unobserved source and unsupported stage policy or raw-version ordering are
explicit holds, not an empty complete plan. Peer and engine scope remain
outside the finite current metadata review. Alias/workspace/noncanonical
old graph requests are refused. Each input declaration's raw observation
hash includes the original release-row ordering, current identity, supplied
source state and optional source-level most-recent timestamp. Declaration
order is normalized, release order and duplicate versions never are.

Raw strict npm/Node version ordering is limited to the reviewed ASCII
SemVer label envelope (optional lowercase `v`, ASCII outer whitespace,
canonical core and prerelease, build metadata ignored for ordering, numeric
core no larger than JavaScript's exact integer limit). Invalid labels still
participate in locating the greatest valid raw timestamp. Unreviewed
Unicode or numeric prerelease order beyond JavaScript exact integers holds
rather than fabricating the source ordering. Node's LTS/stable test is not
applied to this raw pre-filter fold. Timestamp values are typed optional UTC
milliseconds, not arbitrary timestamp-string parsing. A timestamp's raw
eligibility is strictly after 2000-01-01 and strictly before observed now
plus one day; a provided fallback is kept even if derived timestamp is
rejected. The first strict highest valid release gets special attention,
while all raw rows, including invalid labels and duplicate versions, can
supply a newer timestamp. A deprecated, missing/invalid timestamp or lower
(or malformed) label with newer timestamp causes the fold to retain the
provided value, if any. This is *package-level raw abandonment*, not the
publication age of a particular ordinary candidate.

Pre-lookup policy is resolved without a source URL; post-source policy is
reported separately from the supplied source observation. The native stage
uses only the pre-lookup threshold and shared, previously checked strict
abandonment arithmetic. The source's pre/post agreement on the twenty
original observations is an observation about these profiles, not permission
to derive timestamps after rule application or candidate filtering.

```sh
python3 -B scripts/original_metadata_stage_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --binary target/debug/renovo
```

The native oracle checks the same 240 original cases plus 34 independently
replayed fixed-source generic/version-order controls (23 prior metadata
boundaries, 11 ASCII npm/Node raw ordering boundaries). It exercises 19
negative, unsupported, duplicate-order and input-identity controls. A finite
review and content fingerprint do not attest actual registry history,
candidate selection, artifacts, dashboard writes or provider authority.
The pure production fold `composite/metadata_stage/condition.rs` SHA-256
`eea72ae84858491bf3f6b8aaae1c4d16a43a354ab5693dcd0c1460825b19cd08`
passed direct standalone concrete testing; separate formal verification
remains pending.

Exact C-only Ohm verification after the isolated owned-key correction:
**601/601** selected Nextest tests passed (+13 environment skips), targeted
all-feature Clippy `-D warnings` passed, and native pinned-source comparison
matched all **240 original decisions + 34 generic/version-order controls +
19 negative/identity controls** with **zero differences**. One earlier
compilation failed on a closure lifetime and an executor interruption
left a partial build; neither is counted as passing. The successful retry
used the same previously-cleaned C-only target and linked a new CLI from
this source path. Full production module SHA-256
`c21ea3bd2692ecc188b2560d47834fdb02bc38e2a6aaeca456b3392d5a62efa1`;
new CLI SHA-256
`f63ff1bcc67b6d28a9b99ef36560995260788be426b6d8bc719930e130deda3a`.
The same exact CLI independently replayed prior fixed ordinary patch, mixed
nonmajor, major/separate buckets, raw pin, maintenance, replacement, and
Pi Action source/native comparisons with zero differences in their prior
scopes. No source release-history provenance, actual provider or artifact
execution was exercised.
