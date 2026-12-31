# Reviewed Maven coordinate metadata

The actual pinned Maven datasource first obtains the release roster from
`maven-metadata.xml` and then postprocesses the **individual** release POM.
The POM HTTP `Last-Modified` can provide the release timestamp; aggregate
metadata `lastUpdated` is not that release's age. The source rejects a
release on POM 404 but can retain it on 403. The new
`inspect-maven-coordinate-metadata` command is a separate, no-network,
read-only review of this evidence for a single canonical Maven Central
coordinate declared in a root `pom.xml`. Ordinary registry inventory and
ordinary planner semantics are unchanged. Gradle's dedicated reviewed
version feed remains its separate contract.

Supply one exact base, the original manifest bytes and SHA, exact default
Maven Central successful (200) metadata URL/body/SHA for the same coordinate, and each POM
in metadata order with its exact version endpoint, status (200/403/404),
observation UTC seconds, optional raw `Last-Modified`, body and SHA.
The trusted record repeats base and the manifest/metadata digests, plus
SHA-256 of compact UTF-8 JSON for the ordered POM receipt tuples:

    [version, endpoint, status, observed_at, last_modified_or_null, body_sha256]

It also supplies the trusted metadata observation time, current time,
maximum response age, minimum release age, buffer, and timestamp-required
policy. Full duplicate/extra/missing/reordered or mismatched receipts,
coordinate/URL/source/base/digest/identity changes, or unknown wire
fields fail closed. A 200 POM must expose literal matching direct group,
artifact and version fields in its project root. The reviewed numeric
labels have one to three canonical components within the pinned
JavaScript-safe domain; Gradle-plugin coordinates, inherited/nonliteral
POM identity, general ranges/presnapshot labels and alternate registries
are outside the scope. Noncanonical date formats supported by upstream
are visible as held, not guessed. Canonical IMF-fixdate uses the checked
Gregorian conversion already exercised by the Gradle evidence, with
weekday consistency and the exact timestamp time window.

The report preserves source order, equal numeric label spellings and
current-label match count. A 404 is known rejection; a 403 is
unverified, unlike upstream's permissive retained candidate. Old
metadata without a new release does not invent one. All stale
observations, future/after-observation dates and missing required ages
are incomplete/held; no row is positively reviewed when the overall
observation is incomplete. An exact minimum-age boundary is admissible
and the optional/no-age case is distinguished. This is neither a
complete external registry authenticity or Maven dependency/solver
proof nor an execution grant: `full_config_supported`,
`artifact_complete` and `executable` remain false.

The fixed actual source oracle `scripts/maven_review_oracle.py` uses
the real Maven datasource, metadata XML parser, per-POM downloader,
postprocessor, version comparator and age check with a bounded
process-local HTTP stub; no public network call or package/solver
execution is performed. It distinguishes source behavior from the
additional receipt, freshness, identity and completeness boundaries.
The independent native build and replay results are recorded below.

The source-only actual run passed 17 fixed profiles and 35 release rows
on Node 24.22.3 and the exact pinned upstream revision, including observed
404 rejection, source-retained 403, exact 99/100/101 age and stale body
controls. This source result is independently checked against native below.

A fresh official Rust 1.101.0 package rebuild used only the private
A-owned dependency cache after removal of the older Renovo package
outputs. The exact CLI SHA-256 is
`34d42d210c71833d6ed5078016a4ab64c9ba6a5215e5ee6d66580afb3a7d9255`.
All 632 targeted Nextest tests passed, with 16 existing environment
skips; the same targeted all-feature Clippy with `-D warnings` passed.
Actual pinned source 17 profiles/35 rows and native 17 profile
projections, seven positively reviewed release rows and 13 adversarial
receipt/identity/bound controls passed. The existing actual
Maven/Gradle age oracle (30 candidate decisions, 40 decoders) and
reviewed Gradle feed oracle (18 profiles, 52 release decisions,
seven eligible and 12 incomplete) also matched with no external
requests or writes. No real Maven registry response, artifact,
solver, full configuration or publication authority is inferred.
