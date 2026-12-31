# Reviewed abandonment metadata

`renovo inspect-best-practices-abandonment` evaluates only pinned
abandonment metadata for exact reviewed direct root npm declarations.
The request binds a nonzero base SHA, exact raw repository JSON5 and
manifest bytes with lowercase SHA-256 digests, and trusted UTC metadata
observations. It does not perform a release lookup or derive the most
recent release time from a possibly incomplete candidate list.

The output projection uses the four pinned
`abandonments:recommended` rules: one year (365.25 days) for all
ordinary selected npm packages, no threshold for `@types/*`, five
years for `eslint-plugin-no-only-tests` and six years for `lodash`.
The wildcard rule is after root settings in the effective upstream
policy, so a root explicit threshold or null does not override it;
later matching package rules can override or clear the threshold.
Root and rule literals support a bounded single whole-number time unit
or explicit null on this lane. Compound, fractional, invalid and
update-kind-specific abandonment overrides are not guessed at.

The caller provides `schema: 1`, `base`, a `profile` carrying
`base`, `config`, `config_sha256`, `manifest` and
`manifest_sha256`, and `observed: {base, now_ms, declarations}`.
Each declaration contains `dep_type`, `dep_name` (local name or
alias), `package_name` (registry identity), exact `current` string
and its separately observed `most_recent_ms` Unix timestamp in
milliseconds, explicitly null if unavailable.

The status preserves disabled, missing timestamp, not abandoned and
abandoned as separate outcomes. Abandonment requires strictly more
than the configured age. Exactly on the boundary is not abandoned;
a future timestamp is separately flagged, not confused with an old
release. Bounded clock arithmetic uses checked subtraction and cannot
overflow for a future or extreme accepted timestamp. The pure
condition module can be verified independently of source parsing.

The comparison driver uses the pinned real abandonment implementation
with fixed UTC time, both original public JSON5 files and seven
synthetic root/rule/default/alias profiles. It observes absent
timestamps, a future instant, just before/on/after every active
threshold, and explicit disabled policies. The native replay checks
raw and canonical migration against those exact observations. The
result is metadata only: `full_config_supported: false`,
`dashboard_write: false`, `executable: false`. No repository write,
platform dashboard change or update authority is implied.

## Fixed comparison evidence

The combined implementation tree
`7bf4daa525a8bc663031e5d7fda1360f8b6d2a49a737beb3553350d7755109e8`
passed Ohm Nextest (548/548 across the library and five integration-test
targets; 13 environment skips), Clippy (`-D warnings`) and pinned
Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. Both original
public configs and seven synthetic configs yielded 580 metadata
decisions, zero differences and zero dashboard writes. The production
condition SHA-256 is
`e9440dcdacc587242ff8b0c708f276fbb83044c33c8cd5d1c95b82d646257006`.
