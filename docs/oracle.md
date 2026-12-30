# Offline plan comparison

Run `python3 scripts/compare.py snapshot.json capture.json --binary target/release/renovo`.
The harness executes only the selected Renovo binary with `plan` and supplies the
snapshot on stdin. It needs a separately captured and normalized reference.
Do not generate the reference from Renovo. See the npm grouping capture below for a scoped example.

Capture Renovate at the [inventory revision](upstream.md) with the same files,
resolved configuration, registry responses and time. Store the following JSON fields:

- `schema` is the integer 1. `revision` is the full pinned commit SHA.
- `snapshot_sha256` is the lowercase SHA-256 hex digest of the exact input bytes.
- `groups` is an array of objects with a string `name` and nonempty `updates`.
  Each update has string `next` and object `dep` with string fields `manager`,
  `datasource`, `name`, `current`, and `file`. Preserve version prefixes.
- `warnings` is an array of normalized diagnostic strings. Do not drop warnings.

Comparison ignores order and job partitions but preserves duplicate counts.
A modified group counts as one missing and one unexpected group. The script reports
counts only. It checks provenance labels, not capture authenticity. It does not
compare patches, PR state, or isolation. Exit 0 means a match, 1 means a difference,
and 2 means invalid input or execution failure.

Run `python3 -m unittest discover -s scripts -p 'test_compare.py'` for synthetic
harness tests, which are not evidence of Renovate parity.

## Live SemVer comparison

With Python 3.12+, Node.js 24 and a built Renovo binary, run

```sh
python3 -B scripts/semver_oracle.py --binary target/debug/renovo > capture.json
diff -u fixtures/oracle/semver.json capture.json
```

The first command fetches the pinned Renovate source archive and four npm
tarballs. It verifies the source SHA-256 and revision directory, then checks
each dependency's SHA-512 against Renovate's own lockfile. It extracts only
the needed source files, runs no install scripts, and invokes the unmodified
TypeScript module with Node's permission model and optional RE2 disabled.
Run on an isolated runner without secrets. For offline replay supply
`--archives DIR` with `renovate.tgz` from the pinned codeload URL and
`is-8.1.0.tgz`, `semver-7.8.6.tgz`, `semver-stable-3.0.0.tgz`, and
`semver-6.3.2.tgz` from the npm registry. The same integrity checks apply.

[The recorded run](../fixtures/oracle/semver.json) matched six of six synthetic
cases. The reference calls Renovate's SemVer provider to select the greatest
version satisfying `*`, require a strict increase, and compute the new value.
Renovo plans an exact npm dependency with major/minor separation disabled.
Only the next version (or no update) is compared. This does not exercise
Renovate's npm manager, grouping, config resolution, or complete CLI. The
output is independent of the full-plan capture format above. Exit codes are
0 for agreement, 1 for divergence and 2 for a failed probe.

When advancing the inventory pin, review the source digest, module imports
and locked dependencies before refreshing the capture. Investigate mismatches
before replacing the recorded run.

## npm grouping capture

The [captured reference](../fixtures/oracle/groups.reference.json) matched Renovo with two groups, four updates and no warnings. The [synthetic snapshot](../fixtures/oracle/groups.snapshot.json) exercises ordered package rules, manager and datasource
matching, a negated glob, and a regex exclusion. The reference uses upstream
defaults, config merging, npm extraction, and branch generation. The harness
supplies one minor release per dependency after extraction and disables
semantic commit detection. It bypasses real registry lookups and does not
compare branch names, titles, or PR creation.

For offline comparison after building Renovo, run

```sh
python3 -B scripts/compare.py fixtures/oracle/groups.snapshot.json \
  fixtures/oracle/groups.reference.json --binary target/debug/renovo
```

To refresh the capture, use a disposable runner without credentials, with
Node.js 24.22.3 or later in the 24.x line, pnpm 11.29.1, Python 3.12+,
OpenSSL, curl and GNU tar. The dependency
installation and upstream generator are separate trusted preparation steps.
The following commands assume an empty temporary directory and verify the
pinned archive before extraction. Only the shortcode data file is needed
from the development dependency.

The CI runner installs pnpm before clearing the environment. Keep its
executable on `PATH`, use a fresh `HOME`, and set `CI=true` while replaying.
The production dependency install still needs registry metadata to check
the pinned package-age policies. An offline content store by itself can
fail with `ERR_PNPM_NO_OFFLINE_META`. Keep these checks enabled. If a
network path is unavailable, use an already verified preparation for
the isolated probes or run the retained comparisons without network access.

```sh
work=$(mktemp -d)
(
  set -eu
  cd "$work"
  rev=f9ee0f07010bbb1d12c10a3119d24c4d916ff114
  curl -fsSL "https://codeload.github.com/renovatebot/renovate/tar.gz/$rev" -o renovate.tgz
  echo 'bef5ec52209c2b47529063225aa64fb77cc768d61cc178d301be64a952a3556f  renovate.tgz' | sha256sum -c -
  tar -xzf renovate.tgz --strip-components=1
  pnpm install --prod --no-optional --frozen-lockfile --ignore-scripts
  curl -fsSL https://registry.npmjs.org/emojibase-data/-/emojibase-data-17.0.0.tgz -o emoji.tgz
  test "$(openssl dgst -sha512 -binary emoji.tgz | openssl base64 -A)" = 'Yvgb5AWoHViHV/gq1qr5ZAarcBip+B27/ZLRsUJkbgAEaLlZ/fof9g882LTpmEpyhBNEC0m2SEmItljHsTygjA=='
  mkdir -p node_modules/emojibase-data
  tar -xzf emoji.tgz --strip-components=1 -C node_modules/emojibase-data package/en/shortcodes/github.json
  node tools/generate-imports.mjs
)
python3 -B scripts/groups_oracle.py "$work" > groups.capture.json
python3 -B scripts/compare.py fixtures/oracle/groups.snapshot.json \
  groups.capture.json --binary target/debug/renovo
```

The probe checks the archive hash and compares the extracted TypeScript
implementation files, package manifest, and lockfile with the archive. It
trusts the prepared node_modules and generated files. Run it only against
a freshly prepared source tree. It never invokes Renovo to derive expected
groups. Review the diff before updating the checked-in reference.

### Group name interpolation

The [template fixture](../fixtures/oracle/templates.snapshot.json) applies
`{{manager}} {{updateType}}` and `{{{datasource}}} b packages` through
ordered rules. Its [upstream capture](../fixtures/oracle/templates.reference.json)
matched both group labels, all four updates and the empty warning list. It
uses the same release injection and limitations as the npm grouping fixture.

```sh
python3 -B scripts/compare.py fixtures/oracle/templates.snapshot.json \
  fixtures/oracle/templates.reference.json --binary target/debug/renovo
```

For a fresh capture, use `python3 -B scripts/groups_oracle.py "$work" --templates`
with the same prepared source tree.

## Scheduled reference rehearsal

The reference workflow reruns both npm captures and the SemVer probe with
read-only repository access. It also invokes a single unauthenticated metadata
request against the public npm registry. Normal pull request checks use saved
responses and do not depend on this public service. The workflow prepares the
pinned upstream code in a disposable directory, strips ambient environment
variables for the reference script and checks source integrity before executing
the generator. Changing the upstream pin requires updating the reviewed
digests in both the probe and `scripts/verify_reference.sh`.

### Nested preset resolution

The [preset fixture](../fixtures/oracle/presets.snapshot.json) uses
`group:linters`, `group:jsTest` and `group:oxlintMonorepo` in order.
The [pinned reference](../fixtures/oracle/presets.reference.json) was
generated with Renovate's actual `resolveConfigPresets` before extraction
and branch generation. Only this fixed list is allowed through the live
preset probe. No remote preset source is required. The output contains
three groups, six updates and no warnings. The same synthetic minor release
and comparison limits as the other npm captures apply.

```sh
python3 -B scripts/groups_oracle.py "$work" --presets > presets.capture.json
python3 -B scripts/compare.py fixtures/oracle/presets.snapshot.json \
  presets.capture.json --binary target/debug/renovo
```

The Rust preset tests also compare the stored reference offline.

### Docker tag compatibility

The [Docker capture](../fixtures/oracle/docker.json) contains six sequences
from the pinned upstream Docker provider, including a no-update case.
The probe filters available tags with `isCompatible` and `isGreaterThan`,
orders candidates with `sortVersions` and calls `getNewValue`. Renovo plans a
single synthetic Dockerfile with `versioning` set to `docker` and major/minor
separation disabled. These cases check suffix and component-count compatibility,
numeric ordering and no-op behavior. They do not verify registry access,
digest replacement, image resolution, or arbitrary Docker tag syntax.

```sh
python3 -B scripts/semver_oracle.py --docker --binary target/debug/renovo > docker.capture.json
diff -u fixtures/oracle/docker.json docker.capture.json
```

The command supports the same offline tarball directory as the SemVer probe.
On a match only the reference values are recorded. On a mismatch both sets
of values are emitted and the script exits with status 1.

### Source-based monorepo rules

The [source fixture](../fixtures/oracle/sources.snapshot.json) adds synthetic
source URLs to extracted npm dependencies before calling Renovate's branch
generator. Its [capture](../fixtures/oracle/sources.reference.json) resolves
`group:all`, `group:reactMonorepo` and `group:jestMonorepo`. The React and Jest
aliases produce two groups, while a dependency without a known source and
one from another repository remain in the fallback group. This exercise
compares rule evaluation using supplied metadata and excludes registry
source discovery.

```sh
python3 -B scripts/groups_oracle.py "$work" --sources > sources.capture.json
python3 -B scripts/compare.py fixtures/oracle/sources.snapshot.json \
  sources.capture.json --binary target/debug/renovo
```


### Combined ecosystem presets

The [ecosystem fixture](../fixtures/oracle/ecosystems.snapshot.json)
uses 20 synthetic npm dependencies. A `group:all` fallback is followed by
nine more specific presets. The pinned [reference](../fixtures/oracle/ecosystems.reference.json)
produced ten groups of two. Cases include the Vite+ selector inheriting
two repository presets, a lookalike Apollo organization outside its scope
and absent source metadata. Each dependency has one synthetic minor update.
The probe uses the existing pinned extraction, preset resolution and
branchification path. It does not query live package registries.

```sh
python3 -B scripts/groups_oracle.py "$work" --ecosystems > ecosystems.capture.json
python3 -B scripts/compare.py fixtures/oracle/ecosystems.snapshot.json \
  ecosystems.capture.json --binary target/debug/renovo
```

### Branch identity and explicit slugs

The [identity](../fixtures/oracle/identity.reference.json),
[shared slug](../fixtures/oracle/slug.reference.json) and
[manager slug](../fixtures/oracle/slug-manager.reference.json) captures use
the pinned `generateBranchName` and `getConfig` functions. For each case
the probe supplies 12 synthetic upgrade candidates for one dependency
across npm, a Bun catalog and a Dockerfile. Each manager contributes one
patch, one minor and two major lines. The upstream function receives
normalized candidates directly. This probe does not run upstream
extraction, release selection or PR operations.

The probe partitions by the actual upstream ref. It translates only the
known ref spellings to Renovo display labels. The raw upstream names
remain in the capture under `branch`. Unknown spellings fail the probe.
These functions do not produce a warning list. The comparator expects
no Renovo warnings. The default and shared slug each produce four branches.
The manager-specific template produces twelve. The local publisher never
uses those upstream refs as destinations.

To reproduce with a prepared pinned checkout and a fresh output directory:

```sh
out=$(mktemp -d)
python3 -B scripts/identity_oracle.py "$work" "$out"
for case in identity slug slug-manager; do
  cmp "fixtures/oracle/$case.reference.json" "$out/$case.capture.json"
  python3 -B scripts/compare.py "fixtures/oracle/$case.snapshot.json" \
    "$out/$case.capture.json" --binary target/debug/renovo
done
```

The reference script runs the same checks including exact capture equality.
The offline shadow corpus compares group membership, display labels and
warnings without requiring Node.js or a network connection.

### Exact manifest edits

The [mixed fixture](../fixtures/edits/mixed.snapshot.json) and
[pinned response](../fixtures/edits/mixed.reference.json) exercise four
updates in one group across npm JSON and Cargo TOML. The fixture includes
a scoped dev dependency, a caret, a Cargo equality constraint, an inline
table with features and repeated versions in comments and package metadata.

The probe invokes upstream npm and Cargo extraction. It supplies synthetic
minor candidates with the original constraint prefixes, calls
`branchifyUpgrades`, and records the exact text returned by npm
`updateDependency` and Cargo's generic `doAutoReplace`. The latter writes
and re-extracts the candidate in a disposable synthetic directory. The Node
permission model allows writes only inside that directory. No original source,
Git index, checkout, registry credential or package manager is needed for
the offline comparison.

```sh
python3 -B scripts/edit_oracle.py --binary target/debug/renovo
```

The comparator runs `plan` and `patch edits`. It checks group labels, exact
updates and warnings, then compares every file path and the complete UTF-8
text after decoding the JSON envelope. An extra file, a changed comment or
a missing final newline fails the comparison. This test does not resolve
version ranges, run installation tools or compare lockfiles.

To regenerate with the prepared pinned Renovate checkout:

```sh
python3 -B scripts/edit_oracle.py --capture "$work" > mixed.edits.json
cmp fixtures/edits/mixed.reference.json mixed.edits.json
python3 -B scripts/edit_oracle.py --reference mixed.edits.json --binary target/debug/renovo
```

The reference script repeats these steps. These files live separately from
the plan-only shadow directory because this probe also checks replacement
bytes.

## Cargo requirements and release lines

The [frozen project snapshot](../fixtures/cargo-ranges/self.snapshot.json)
captures the root and fuzz Cargo manifests. The first release per crate is
its locked version from the corresponding snapshot of the project. Extra
releases for `globset`, `libfuzzer-sys`, `regex` and `serde` are synthetic.
The [pinned response](../fixtures/cargo-ranges/self.reference.json)
records 14 direct registry requirements and excludes the local path dependency.
Run the offline comparison using:

```sh
python3 -B scripts/cargo_oracle.py --binary target/debug/renovo
```

It checks extraction, no manifest changes with locked versions alone,
and exact group membership, update text and warnings when synthetic
releases are added. This complements `scripts/self_host.py`, which follows
the current checkout's manifests and lockfiles.

To regenerate from the prepared pinned checkout:

```sh
python3 -B scripts/cargo_oracle.py --capture "$work" > cargo-ranges.capture.json
cmp fixtures/cargo-ranges/self.reference.json cargo-ranges.capture.json
python3 -B scripts/cargo_oracle.py --reference cargo-ranges.capture.json --binary target/debug/renovo
```

The upstream probe uses the Cargo extractor, automatic range strategy,
`groupReleasesIntoBuckets`, `generateUpdate` and `branchifyUpgrades`.
It supplies sorted synthetic releases without contacting a registry.
The provider checks that each locked version satisfies its requirement.
Compatible lockfile maintenance is outside the manifest comparison.
With multiple major lines enabled the resulting branches are:

| Upstream branch | Manifest updates |
| --- | --- |
| `renovate/self` | Two requirements advance from `0.4` to `0.5`. |
| `renovate/major-1-self` | The same two advance to `1.0`. |
| `renovate/major-2-self` | Two advance to `2.0` and two advance from `1` to `2`. |
| `renovate/major-3-self` | Two advance from `1` to `3`. |

The probe retains raw upstream refs alongside the equivalent Renovo labels.
It does not claim to solve transitive dependencies or validate new lockfiles.

The reference replay script regenerates the Cargo capture, checks byte
equality with the retained file and runs the same offline comparison.

## Best-practices observations

`python3 -B scripts/best_practices_fixtures_oracle.py "$work" --binary "$BUILD"`
prepends the trusted preset to 11 checked-in policies and includes four
ordered-rule controls for empty group names, buffers, release-age
precedence and JSONata selectors. The oracle compares the same 20 fixed probes for each input.
It verifies group presence and merge intent separately from inherited
age and buffer values. It cannot approve a branch. The two original
public configurations are covered by the [public replay](public-replay.md).
