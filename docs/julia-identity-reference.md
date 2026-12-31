# Fixed Julia identity and release observation scope

Source-only observations at Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`,
Node 24.22.3. `scripts/julia_identity_reference.py` calls the actual Julia
extractor, actual datasource and actual lookup pipeline with only
synthetic TOML and process-local HTTP/datasource responses. No external
registry, Julia runtime, package install, lock generation, or repository
write occurred. The fixture records exact outputs; the source rerun must
compare the complete rows rather than merely count them.

Actual extraction returned seven declarations. `[deps]`, `[weakdeps]`
and `[targets] test` preserve role and `Name=UUID` package identity;
compat-only entries fall back to the plain name. A standard library
(`Dates`) is retained as skipped, as are local-path and URL sources, with
separate skip reasons. `[compat] julia` is not a managed package from
this extractor. The native legacy generic TOML adapter currently does
not preserve these complete identities/roles and must not be described
as equivalent. A Julia runtime release list is not the Julia package
registry.

Actual default `General` resolves through two fixed endpoints,
`https://juliaregistries.github.io/GeneralMetadata.jl/api/Fixture/info.json`
and `versions.json`. The package info UUID must match a qualified
package's UUID case-insensitively; wrong or absent info produces no
result. A name-only lookup may succeed upstream, but cannot prove a
reviewed exact project UUID. `registered` timestamps are retained;
an actual `yanked` string is a deprecated flag, not unconditional
removal. Custom registry cloning is disabled in this local fixed
source scope. Six actual datasource cases preserved route roster,
ordered releases, deprecation, timestamps, repository/subdirectory
and identity failures. Old generic `Versions.toml` or runtime JSON
is not an equivalent response for these default General routes.

Thirteen actual lookup profiles (16 selected updates) distinguish the
selected release, resolved current and resulting manifest requirement:
`auto` resolves to `widen`, and exact `=1.2.3` or `= 1.2.3` retains its
spacing in exact replacements. Bare/caret/tilde requirements may use
the highest satisfying current and emit union constraints (`1.2.3, 2`,
for example), while `bump` and `replace` differ. An empty catalog warns
and has no current, whereas an exact current missing from a nonempty
catalog can still advance. The full outputs remain pinned in the
fixture. A reviewed native finite exact-mode implementation should bind
real project dependency UUID and both independent General responses;
it must not equate a union manifest's floor with the selected release
or silently treat package metadata as runtime versions. No native
change or full Julia compatibility is claimed by this source-only
evidence.

## Verified finite native General review

`inspect-julia-general-metadata` accepts a schema-1 read-only request
with an exact base, one root `Project.toml` or `JuliaProject.toml`, a
bounded supplied file roster and its independently supplied canonical
JSON SHA-256, and one direct `[deps]` UUID plus a literal exact
`[compat]` requirement of `=M.m.p` or `= M.m.p`. Optional `[compat]
julia` is not interpreted as a registered package. Sources, weak/test
extras, unions/ranges, alternate project or manifest files, duplicate
or ambiguous paths, other project graph metadata and noncanonical
release labels are deliberately held. The complete supplied file-set
hash is not an attestation of actual Git tree completeness. There is
no branch or artifact command in this mode.

Both independent `info.json` and `versions.json` observations must
bind that same `Name=UUID`, base, exact default General route,
HTTP 200, observation time and body SHA-256; a separate trusted
ordered observation roster digest pins these fields. UUID comparison
is case-insensitive while the project identity is preserved. The
review exposes observed repository/subdirectory metadata (bounded
HTTPS source and portable relative directory) without granting source
access. It distinguishes a nonempty yanked string from a normal or
empty tag, and applies the actual source's current-dependent
ignoreDeprecated condition. Canonical UTC registration timestamps,
response freshness, required/optional minimum age, zero-age behavior,
clock bounds and the 99/100/101-second threshold are separately
checked. Missing required, stale, future or unsupported observations
hold all reviewed candidate output rather than guessing.

The finite exact default projection keeps the highest eligible
non-major and major target, preserves the package identity and
literal `=` spacing and emits only reviewed manifest preview bytes
and their SHA-256. It does not calculate installed lock current or
Pkg graph, arbitrary version ranges, custom registries, the rest of
the configuration or a publication grant. `projection_complete`
refers only to the explicit finite review; `full_config_supported`,
`artifact_complete` and `executable` remain false.

Separate ordinary manifest protections hold known `Manifest.toml`,
`JuliaManifest.toml` and versioned default names, hidden sibling or
ancestor companion owners and alternate Julia projects. A manifest
which explicitly selects a workspace or custom manifest is outside
the old literal edit/read projection; ordinary Git checks inspect
committed originals and preserve the hold even when caller state
omits the owner. Unrelated sibling locks remain independent. This
is conservative protection, not arbitrary custom-lock discovery or
Julia environment resolution. The legacy generic `julia` runtime and
`julia-general-metadata` TOML inventory adapters remain separately
unclassified compatibility paths and are not the source-authenticated
General package review.

Final fresh dedicated official Rust 1.101.0 Nextest 664/664 selected,
16 environment skips; focused all-feature Clippy warnings denied,
immutable debug binary SHA-256
`398e1dcca0403f1e5be301cf721066a65733653913ca5c3f025d694bb5cd0326`.
The actual pinned source/native 15 profiles/34 release rows/11 exact
manifest previews, five intentional incomplete profiles and 24
negative controls all matched. The earlier source-only identity
7/6/13/16 and Hex source/native 28/32/16/20/2 checks remained exact;
all 21 reviewed preview reports remained unchanged. The first
ordinary hidden-layout test had expected the snapshot hold diagnostic
rather than the existing committed-tree layout diagnostic; the
assertion was corrected without relaxing failure, zero-output,
withdrawal or ref-state checks. No Julia runtime execution, external
registry, real project resolver, or remote mutation occurred.
