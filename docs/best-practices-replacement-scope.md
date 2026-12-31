# Original full-profile replacement applicability and candidate conflict

Status: source-only, no native replacement-stage integration or artifact
execution. Reference Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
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
