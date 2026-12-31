# Actual fixed Hex source requirements

This is the pinned Renovate source-only evidence, not implemented
full Hex versioning. The actual Mix extractor finds tuples in the
`defp deps do ... end` declaration scope; Rebar finds dependencies in
`{deps, [...]}.` or profiles. The fixed upstream's actual extractors,
manager range strategy and lookup pipeline were run with bounded synthetic
Hex release lists and an empty private local directory. Wrong-scope
lookalikes extract no dependencies. Mix's `hex:` and Rebar's `{pkg, ...}`
overrides change the registry package identity while keeping the local
dependency name; ordinary unqualified source review cannot infer them.

Both managers convert a bare canonical exact version's **replacement
manifest** to `== NEW_VERSION`; prefixing the recorded registry label
is a genuine source behavior, not merely numeric ordering. The same
exact constraint already prefixed `== ` also advances to explicit equality.
The Mix manager defaults to `update-lockfile` and Rebar to `replace`,
but this exact unlocked subset produces matching candidates. For simple
`~> M.m` the actual source resolves the highest satisfying current
and emits a two-component new constraint at a new major; the three
component form has a different compatibility boundary. Thus the
catalog-selected current, release target, and manifest text must not
be conflated. This narrower source-only probe preserves both selected
versions and replacement values, and keeps ranges, aliases, complex
manager inputs and locks as a separate potential native mode.

The pinned Mix extractor and artifact worker use a sibling or ancestor
`mix.lock` (including umbrella roots); actual artifact generation
requires Mix and its package-manager state. Rebar also extracts a
sibling/ancestor `rebar.lock`, although the fixed Rebar manager does
not export an artifact worker. A native ordinary manifest-only
publication must not claim the existing lock as updated or trust an
omitted committed lock. No Hex runtime, lock solver, registry, or actual
project execution occurred in this source replay.

## Independently verified finite native scope

The subsequent exact-only Hex planner mode is available explicitly as
`versioning: "hex"` and in the reviewed defaults for actual Mix/Rebar
Hex declarations. It requires the original canonical unqualified
literal block, exact stable three-number current and catalog labels,
and absence of any possible sibling/ancestor lock. The emitted ordinary
manifest edit is the pinned source's exact `== NEW_VERSION`, preserving
the separately reviewed literal registry identity. Generic inventory still
recognizes bounded two/three-component pessimistic requirements, but the
new source-default mode intentionally holds them instead of fabricating
the selected installed current or mapping a range floor to a release.
Complex source forms, alias options, alternate declaration blocks,
profiles and duplicate declarations are outside the reviewed scope.

Ordinary custom write and branch/stage/restore paths also hold the
direct known `mix.lock` and `rebar.lock` basenames (including folded
aliases), along with possible sibling/ancestor ownership discovered
from actual Git tree state. Unrelated sibling/descendant paths remain
independent. No lock regeneration, worker or remote publication
authority is enabled.

The previously synthetic Mix provider-matrix input was not in the
actual source declaration scope; the valid `defp deps do` wrapper
preserves its same dependency/release identity. Preview baseline
change may be made only after comparing the complete old and new
reports and all other fixed preview inputs. The fresh dedicated official target completed the selected regression
suite and focused all-features Clippy successfully. It includes
provider-level operator preservation: a numeric low-level replacement
of an existing `== ` or `~> ` value retains that operator, whereas the
new exact planner deliberately emits the explicit upstream equality.
The pinned actual source 28 profiles/26 declarations/30 candidate
transformations and native 32 comparisons/16 exact manifest edits,
20 intentional range/alias holds and two wrong-scope empty extractions
all passed; the older ecosystem oracle remained 21/42 exact.
The whole old/new provider-matrix JSON input differed only in the
Mix wrapper, and the complete normalized plan compared exactly. Old
and new fixed preview verification both passed 21/21; only that
fixture's input digest changed from `046e794b...` to `16946bef...`,
with identical output digest `98f5cd59...` and the other 20 rows
unchanged. Immutable tested binary SHA-256:
`29b4346bb353fc1d3774dc94f145e3169841ee2743bcae3bf9bc28311d7ece9c`.
These observations prove the stated finite native scope, not general
Hex compatibility or actual lock generation.
