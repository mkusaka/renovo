# Literal npm replacement manifest preview

`renovo preview-best-practices-replacement-manifest` is a separate
versioned read-only compatibility gate. It accepts the exact
[replacement inspection](replacements.md) request with one reviewed
declaration. The replacement name and version must come from the
digest-checked pinned catalog; the caller cannot inject a destination,
manifest edit or executable update.

For stable ordinary direct npm declarations, the native renderer follows
the pinned replacement utility's simple range semantics. An exact
declaration gets the selected version; bump retains a caret or tilde and
the full target. Auto/update-lockfile preserves a range containing the
target, otherwise uses replace. Replace uses a full caret target or
a tilde target's major/minor and zero patch. Importantly, the pinned
replacement utility's effective dev `pin` path also uses the replacement
range machinery; it does not behave like an ordinary dev pin. A peer
range or unsupported widening is held rather than approximated.

The root literal `replacementApproach` is either default `replace`
or `alias`. The former renames the dependency key and updates its value;
the latter retains the local key and emits the safe npm alias to the
reviewed new registry name. Existing npm alias replacements deliberately
hold: the pinned updater can keep the old package identity under a new
key or construct a nested npm alias. Missing replacement versions also
hold; the preview does not select or assume a release merely because
the upstream utility preserves the old range.

The manifest renderer uses strict decoded before/after JSON and exact
original key/value byte spans. It rejects duplicate or escaped ambiguous
tokens, existing destinations/aliases and repeated old package identities,
and any unimplemented cross-reference structures (such as resolutions,
overrides and dependency metadata). It preserves unrelated bytes,
including formatting, line endings and script text. A key collision
returns a hold, not a partially modified manifest.

A successful preview carries the base, exact original manifest digest,
derived literal destination/version/approach/declaration, candidate
manifest bytes and resulting digest. The contract always declares
`full_config_supported: false`, `artifact_complete: false` and
`executable: false`. It does not change a file, the Git commit/branch
identity, provider update contract, existing group ownership or
approval identity, release grant, package manager or lock graph.

The fixed upstream comparison covers the selected exact replacement
catalog rules in 14 synthetic manifests, including auto/bump/tilde/dev-pin,
ordinary alias approach, exact declared-range selectors, CRLF,
destination collision, missing version, existing aliases, peer
widening and metadata. It compares accepted manifest bytes and
separately retains the intentional holds. The prospective actual
replacement publication path still needs a new-name-aware versioned
update/approval identity, independently scoped destination release
metadata and verified lock/artifact regeneration.

## Fixed comparison evidence

The combined implementation tree
`7bf4daa525a8bc663031e5d7fda1360f8b6d2a49a737beb3553350d7755109e8`
passed Ohm Nextest (548/548 across the library, abandonment, lifecycle,
commit-table, post-update and best-practices targets; 13 environment skips)
and Clippy (`-D warnings` on the same library/CLI/test targets).
Renovate pin `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` yielded 28
exact manifest comparisons covering raw and canonical reports for 14
profiles, zero differences, 14 intentional holds, and zero writes.
