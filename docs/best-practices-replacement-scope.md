# Original full-profile replacement applicability and candidate conflict

Status: source evidence and native same-basis literal replacement review
(below), no artifact execution. Reference Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
The original public configs, manifests, and lock bodies are hash checked.
The existing fixed exact-public-current metadata fixture is hash checked
(`de1a578ebf268a2d1941b1701dd20c40969b04ae986e0ef56f7edc4c806a0231`);
source metadata is passed through the real npm metadata decoder in memory.
The real full preset resolver, `extractAllPackageFiles`, pre-lookup and
source-url `applyPackageRules`, `lookupUpdates`, `flattenUpdates` and
`branchifyUpgrades` are exercised. The only intercepted datasource lookup
returns a finite synthetic release catalog with fixed timestamps (never
actual future npm availability or actual deprecation/replacement metadata).
No registry/network, source package code, dependency manager, repository or
provider write is performed.

```sh
python3 -B scripts/replacement_scope_oracle.py RENOVATE_ROOT PUBLIC_CORPUS
```

`--sources` selects the fixed current metadata fixture; `--show-rows`
includes the exact source case output. Full raw rule ordering/digests are
the same as the existing composite review. Both 793/796-rule profiles have
171 rules containing replacement effects; all declare datasource selectors,
136 are literal npm rules with exact package names and optional current
version selectors; 35 concern other datasources. No arbitrary source-URL
replacement selector has been silently omitted.

## Exact original current/source evidence

20 exact npm current/source observations are used, not 20 ordinary direct
version updates: ESLint 14 ordinary dependencies/development dependencies,
Pi five development dependencies and one distinct package-manager
`pnpm@12.26.0` declaration. Four wildcard peers and Pi's `node-version`
engine remain outside the exact npm current scope. All 20 actual package
identities and datasource survive both source rule passes. For each actual
observed current/package name, neither pre-lookup nor source-url policy
configures a replacement and no literal npm replacement name matches.
The 20 actual-source finite catalog lookups also emit zero replacement
candidates. Their selected pin/ordinary releases are **synthetic controls**,
not actual available updates. This only establishes absence of the pinned
explicit replacement rules in the exact observed identities; future source
metadata can change, and a datasource itself may return a replacement not
present in these source-field records.

## Candidate collision is not source suppression of ordinary work

Nine synthetic repository-shape cases under the same exact original raw
configs use 15 additional mocked finite lookups. Source `lookupUpdates`
can emit both ordinary (or pin) and replacement proposals for one old
package, and `branchifyUpgrades` assigns them separate branch identities.

* `faker@^5.0.0` yields a nonmajor member of `renovate/all-minor-patch`
  (with another ordinary dependency), separate major, and
  `renovate/faker-replacement` to `@faker-js/faker@^5.5.3`. Pi's dev
  equivalent yields pin in `renovate/pin-dependencies`, major and the
  replacement. An ordinary member or pin and package rename depend on
  the same old declaration; they are not interchangeable artifacts.
* An already present replacement destination, by direct sibling name **or
  by npm alias package identity**, suppresses only the replacement during
  source flattening. The source lookup still emitted it; ordinary group
  members and branches remain. Distinct branch identity does not prove
  independent safe execution.
* Both `apollo-server` and `apollo-server-express` can independently
  propose replacing with `@apollo/server` when neither destination is
  yet a sibling. The two old declarations are ordinary members of the
  same nonmajor group, but the replacement branches are separate.
  Similarly Pi's `@tsconfig/node16` and `@tsconfig/node17` can independently
  propose `@tsconfig/node18`. Subsequent state changes must be re-reviewed;
  these proposals do not prove that both replacements can safely apply.
* `framer-motion` → `motion` has no explicit replacement version and
  preserves the raw manifest caret value; it is nevertheless a rename
  candidate. `typeorm-seeding@^1.6.0` at installed `1.7.0` matches an exact
  selector via the declaration, not the lock's equality. `faker@^4.9.0`
  at installed `4.9.0` proposes replacing with `@faker-js/faker@^4.1.0`:
  a renamed package is not an ordinary monotonically advancing version.

A future same-basis native replacement review should keep the 136 literal
rule projection fixed by the full raw catalog digest and the existing
replacement catalog digest. Direct observed-current identity, source
rule scope, package-manager and peer domains, exact selector vs raw range,
new package identity/manifest value and branch identity are separate.
The existing finite manifest-preview endpoint is a separate artifact
projection; its conservative `ordinary_held` on a replacement is **not** a
claim that Renovate globally suppresses ordinary proposals. A combined
read-only report can surface explicit co-occurrence, existing destination
collision and multiple independent proposals sharing a destination; never
claim a safe multi-branch apply or auto-merge on these source observations.
Do not turn fixture/source metadata absence into verified registry
availability, artifact completion or provider authority.

## Native same-basis literal replacement review

`renovo inspect-best-practices-replacement-stage` takes the same `profile`
raw config, canonical full rules, root manifest, old lock body and
recommended-catalog scope binding as the composite/npm raw-stage inspectors.
Its `observed` contains the same basis, origin and explicit Unix time,
with exact `dep_type`, `dep_name`, `current_version` and source context
for each observed current declaration. It does not accept a target release
or caller-provided replacement rule, nor mark actual repository provenance
or datasource metadata as verified.

For these two exact original config/lock families the existing literal
136-rule catalog is projected from the full raw 171 replacement-rule
inventory, canonical-digest checked and fed into the existing compiled
literal lookup (not a second rule resolver). The full fixed npm identity,
versioning and range-strategy constraints are checked before lookup.
The one `@types/node` versioning exception is separately known and not a
literal replacement name. The actual direct lock graph verifies each
ordinary current; the packageManager declaration is a distinct exact
manifest observation; wildcard peer and engine domains remain outside.
The fixed exact 20 current/source observations have no pinned literal
replacement (the actual registry may later supply replacement metadata
not present in the observed source fields).

When a literal rename matches, the preview uses the existing source-range
projection to keep the declared value distinct from the target version.
A versionless source rename is a proposal, not a target-release assertion.
`source_lookup_proposal` describes the literal helper result, conditioned on
a lookup reaching that source stage; full source lookup reachability,
actual target metadata, ordinary release selection, manifest/lock artifact
and provider execution remain false. Existing declared destination, same
destination from multiple old identities, unsupported value, versionless
proposal, or unreviewed/colliding replacement branch identity stays an
explicit native hold. Source ordinary eligibility is not derived or
suppressed by this view. A narrow standalone default replacement branch
name is exposed only when the full source branch template and candidate
group-name/slug restrictions establish its reviewed absence. This is not
a full group/branch plan.

A declared npm alias is an explicit structural old-graph hold, not proof
of an alias lock or the corresponding current. If any alias exists the
profile/raw digests can still be validated, but no current lock or
replacement candidate is fabricated. The source alias sibling suppression
remains recorded above; the bounded native graph does not implement that
alias's installed-root proof. Existing destination sibling checks in valid
non-alias graphs remain separate from the source literal proposal.

```sh
python3 -B scripts/replacement_stage_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --binary target/debug/renovo
```

After exact build this must compare all 20 current observations, the
supported synthetic literal candidates/branches with synthetic old valid
Yarn/pnpm graphs, existing destination and co-destination holds, the
explicit alias-graph hold, and tampered source/basis/catalog/lock/current
negative controls. The extracted pure `replacement_stage/condition.rs`
source SHA-256 is
`8166289459d9ae1af6f4f51df7715a2cdf1efcca67def3c8e61bf7f4360d743f`.
Standalone concrete tests of the exact source passed before native build;
no new Kani/Verus result is claimed until independently executed.

Final verification of the exact native replacement production candidate:
fresh private Ohm package-only clean/build; Nextest 598 passed, 13 existing
environment skips, and targeted library/bin/tests all-feature Clippy
`-D warnings` passed. Debug executable SHA-256
`7c335b34baf21785df08c8e0d469bc0e5264dcd16ef6d88ae4c31a8ef958ae0a`;
per-package dep-info references this exact source and the new production
replacement stage. On this same binary the exact actual 20 current/source
observations, nine source shapes, ten supported synthetic literal proposal
comparisons, one explicit unsupported alias graph hold and 22 negative
controls passed with zero source-native differences in the supported
scope. The distinct old graph and same-basis/unknown source boundaries
remain preserved. Existing patch/nonmajor/major/combined and raw pin/replace
oracles all passed unchanged, as did original maintenance 22 source
schedule/2 trusted/22 negative controls. No proof, actual target
availability, provider action or manifest artifact completion is claimed
from these checks.
