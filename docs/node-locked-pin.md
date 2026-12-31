# Reviewed Node locked-pin candidate projection

`versioning: "node-locked-pin"` is a **local read-only staged
extension**, not complete implementation of the pinned upstream
`node` versioning module or the original best-practices configuration.
It is available only through `plan` or `plan-renovate-defaults`,
with an exact local package rule pairing the versioning mode and
`rangeStrategy: "pin"`:

```json
{
  "packageRules": [{
    "matchManagers": ["npm"],
    "matchDatasources": ["npm"],
    "matchPackageNames": ["@types/node"],
    "matchDepTypes": ["devDependencies"],
    "versioning": "node-locked-pin",
    "rangeStrategy": "pin"
  }]
}
```

The caller must supply the actual original manifest and its verified
direct npm range lock graph, and a trusted time context. Only an
unaliased caret/tilde range with a canonical stable floor and a
verified direct dev lock version is accepted. No missing lock,
registry-list fallback, manifest lower bound, competing lock or
unrelated path can establish installed current version. Root/manager
strategy defaults, inherited or broad Node rules, ordinary patch,
plan-evidence, branch and artifact paths reject this extension. A
noncanonical or unmodeled version catalog and unsupported restrictions
are held rather than approximated.

The planner uses the actual verified installed lock as a *virtual
exact current pin*. Its ordinary candidate/group selection then uses
the shared pinned UTC LTS data. A stable candidate requires a stable
SemVer and a known major whose LTS start is strictly before the trusted
instant. A present, stable current release admits only stable
candidates when ignoring unstable releases. A non-LTS/prerelease or
missing current release allows unstable candidates in the same major;
an unstable different major is still excluded. Explicit ignoreUnstable
false removes that stability filter. The normal candidate age and
grouping gates remain active. The read-only group retains the original
manifest declaration identity and proposes the exact candidate
selected in the *virtual-pinned* state, never a guessed registry tag.

This differs deliberately from executing upstream's original
range-to-pin workflow. Its lookup first derives a pin update and then
uses replace for ordinary updates, rather than pinning every selected
update in the original range. The sole satisfying released version
can even take precedence over the locked current in its raw
pre-pin resolution. For example, the real Pi policy selects
`node` and `pin`, the manifest declares `^26.6.11` and the
actual lock is 26.6.12. The upstream raw-range getNewValue control at
target 26.6.13 returns `^26.6.12`, not an exact target. The staged
review never claims that the raw original range upgrade or standalone
pin operation has already happened. It isolates the verified lock pin
as an explicit reviewed basis, then compares the subsequent
source filter, bucket and generateUpdate functions on the virtual
exact current. The original raw combined pin/replace, lock only
updates, group/branch naming, PR presentation, lifecycle and artifact
workflows retain their separate completeness gates.

The fixed comparison uses the exact pinned public Pi manifest and
lock bytes plus pinned upstream Node schedule and policy extraction.
It compares source candidate filtering, age-eligible bucket selection
and exact subsequent update values to the actual native read-only CLI,
using a fixed explicit per-kind group control. All target catalogs and
target timestamps are synthetic, not registry availability observations.
The native clock is whole epoch seconds; UTC LTS boundaries are
checked on both sides and exactly at the second. The actual source
raw group intent remains observed separately. Missing source
metadata/full original policy and actual lock/artifact publication are
not completed by this narrow staged projection.

## Verified evidence

2026-12-31 UTC, Ohm 1.100.0-18 (`--locked --all-features`):
570/570 targeted nextest incl. library, Node, original type/age,
best-practices and migration suites, 13 pre-existing environment skips;
Clippy (`--lib --bin renovo` and those five integration targets,
`-D warnings`) passed. Pinned upstream `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
actual Pi lock/profile vs fresh native CLI staged projection: 32/32,
zero group-plan differences, two raw pre-pin current mismatches retained.
Separate existing Actions LTS projection: 56 cases, 13 LTS starts.
Shared production calendar source SHA-256:
`ae4e918f288f3d8178d57f12a80720a83bd0da40c120612ded543611f04c620d`.
No artifact writes, live registry or SCM operation was attempted.
