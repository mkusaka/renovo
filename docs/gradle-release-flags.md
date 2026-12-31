# Gradle wrapper versions: channel flags and deprecation boundary

The inventory decoder keeps the existing raw names for compatibility.
The name-only planning decoder now interprets the Gradle-version
datasource's optional boolean snapshot and nightly flags before exposing
names: the pinned datasource excludes either channel, even if a
synthetically stable-looking release spelling is provided. A malformed
flag or conflicting duplicate version rejects the whole response rather
than allowing selected rows through. The pinned schema can discard
individual malformed rows; the native planning boundary is deliberately
stricter. Unknown ancillary metadata can remain, but the generic
legacy yanked flag cannot silently change Gradle planner eligibility.

A surviving broken=true release is **not** a yanked release. Renovate's
Gradle datasource retains it with isDeprecated=true. The pinned planner
filters deprecated targets when ignoreDeprecated is true and a present,
non-deprecated current release was found; when the current release is
missing/deprecated, or ignoreDeprecated=false, the candidate may remain.
The legacy native planning projection is only a list of names and lacks
this current-release context. Until the typed reviewed projection is
connected, it returns an explicit hold (no partial result) for an input
containing any non-excluded broken release, rather than silently
discarding the version or selecting it without its metadata. A real
all-versions response containing even a historical broken release may
therefore hold the whole name projection. Raw inventory must not be
substituted for planning.

The fixed comparison uses synthetic intercepted Gradle response objects
and the pinned actual datasource and filterVersions source, with no
registry connection. It independently compares the raw native CLI
inventory, accepted native planning name outputs and intentional
metadata/malformed-input holds. The subsequent typed reviewed projection
must preserve current presence/deprecation policy and per-release age
rather than hiding this name-projection boundary.

## Fixed verification

The combined implementation tree
`bcf480d4f85d5c42a333e9e7273779456c9c2db14905d89fa5bdacfa246fcc7f`
passed Ohm Nextest (573/573 across library, Gradle channel/typed
projection, extended providers and lookup matrix; 16 environment
skips) and Clippy with warnings denied. Against pinned Renovate
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, eleven source scenarios
produced eleven exact native inventory comparisons, two accepted
planning name comparisons, nine deliberate name-projection holds,
zero differences and zero external requests.
