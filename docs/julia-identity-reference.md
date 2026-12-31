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
