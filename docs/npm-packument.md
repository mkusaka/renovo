# Ordinary npm packument observations

This comparison uses two pinned historical response bodies, not a live
registry or a package installation. A packument is the per-package JSON
with all known releases, dates and tags. Selection is not equivalent to
taking the largest version in a list.

* `q`: 74 archived versions. The `latest` tag is 1.4.1 whereas `future`
  points to 2.0.3; one release is a prerelease.
* `coffeelint`: 72 archived versions, including a deprecation notice for
  1.15.1 and millisecond publication times up to 1.16.0.

The manifest, clock and public HTTP cache-control header are synthetic.
The comparison replaces only the npm HTTP JSON read. It checks the
package URL and invokes the original response schema and datasource,
`extractPackageJson`, `lookupUpdates` and `updateDependency` in memory.
The original module reads the archive-derived object, not a list of
preselected candidates. No workflow, endpoint, installer, solver,
repository code, lock worker or branch operation runs.

Nine ordinary package.json files contain 11 exact pins. The cases cover
below, at and above the latest tag; a clean and an already deprecated
current; two files combining dependencies and devDependencies; and an
age threshold on either side of the fractional-second timestamp.
Each initial and fresh lookup is repeated with a projection retaining
the name, versions, deprecation notices, upload times and tags. The
comparison checks those selection fields and the edits, not equality of
repository, engine or tarball metadata omitted from the projection.

The source fixture must record every HTTP substitute request, the
observed filter options, lookup decisions, each intermediate and final
buffer, and the fresh lookup with no ready update. The group name is a
policy input; no source branch generation or pending-status presentation
is inferred from those lookups.

## Source verification

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed decisions](../fixtures/npm-packument.reference.json)
SHA-256 `3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7`.
Source-only driver commit `39a5853f37fddcea0a50dbcff129e5508ae7f608eafc3330ad64618c07450203`.
Capture 2027-01-01T07:37:38Z to 2027-01-01T07:37:51Z, 44 in-memory requests. Both forms
agreed: 7 files changed with 8 edits in one pass, then 3
pending updates and no ready changes on the fresh scans.

With the observed defaults (`respectLatest`, `ignoreDeprecated`,
`ignoreUnstable`, maximum major increment 500 and a 30 minute age
buffer):

* `q` 1.4.0 moved to 1.4.1; 1.4.1 did not move. Starting at 2.0.0,
  already above the latest tag, selected 2.0.3.
* With a minimum age of 442 days, `coffeelint` 1.14.2 moved to 1.15.0.
  1.15.1 was old enough but deprecated; versions 1.15.2, 1.15.7 and
  1.16.0 were too recent. Without an age minimum, starting from the
  deprecated 1.15.1 moved to 1.16.0. The combined age case changed
  both declarations to `q` 1.4.1 and `coffeelint` 1.15.0. The other
  combined file changed only its devDependency and kept its missing
  final newline.
* At 2017-07-06T00:00:00Z, 1.16.0 was 23,846,617.827 seconds old,
  short of the effective threshold by 173 ms. One second later it was
  eligible. Rounding the publication down would admit it too early.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/npm-packument.reference.json
```

## Ordinary offline plan and patch

Use the optional `npm_packuments` map instead of an `npm:<name>` entry in
the flat `releases` list. For each declaration supply:

* `observed_at` in integer UTC seconds, no later than `time.now`;
* `query` with `packageName` and the full public package URL;
* `body` with the matching name, a stable `dist-tags.latest` and
  `versions` and `time` entries for every version. Each version record
  includes the name, version and any deprecation notice. Dates in this
  lane use ISO UTC with three fractional digits. Full archived bodies
  also work as input; selection ignores unrelated fields.

The command consumes supplied data; it does not contact a registry or
prove that the response is current. To print the ordinary plan input
for the two-pin age case and pipe it to the CLI:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import reference, request
data = reference()
case = next(c for c in data["cases"] if c["label"] == "combined-age")
print(json.dumps(request(data, case, packages=data["packuments"])))
PY
```

Use the same JSON with `patch <group-name>` to get the changed file.
The produced file remains an offline proposal.

Use a single root `package.json` **or** the separate
[Deno imports profile](#exact-npm-imports-in-deno). For npm, supply a nonempty set of distinct
names across `dependencies`, `devDependencies` and
[`optionalDependencies`](#optional-declarations-and-ordinary-package-fields).
Metadata may include a string name, version, description and license,
a boolean private flag, a module type (`module` or `commonjs`) and a
string-valued scripts map. Scripts are never run.
[Scoped package names](#scoped-package-names) are supported.
Use exact stable pins or
[simple unlocked requirements](#unlocked-caret-and-tilde-requirements).
Each declaration, including an unchanged sibling, must resolve to a
release in the supplied body. No other npm manager input, lockfile,
workspace, alias, general range, registry override, peer/engine handling,
package-wide deprecated latest tag, source rule, current-age rule or
per-rule versioning is inferred. The normal public and raw inventory
interfaces retain their original contracts.

The ordinary planner reuses the source release filter for latest,
stability, deprecation and major advance. It inserts no default buffer
into other managers. An explicit npm or root buffer still applies.
Because the scheduler uses whole seconds, taking the ceiling of the
millisecond publication time before comparing whole-second thresholds
preserves the two sides of the observed age boundary.

```sh
python3 -B scripts/npm_packument_native.py \
  --reference-root "$REFERENCE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS_RENOVO"
```

## Native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-95ecc112-npm-packument.json)
SHA-256 `3745e9b6cb7206f78cc3f2380bfcb3dee892452b78f3de8187cfd3fe4f62e531`.

Both complete archives and compact observations matched all nine
manifests. Each form used 27 ordinary commands: nine initial plans,
seven patches, nine fresh plans and one intermediate plan/patch pair.
The two-edit case also matched when starting after the first source
edit. The age threshold did not admit the fractional upload early.
No fresh plan had a ready change; three fresh pending source updates
are recorded without claiming equivalent status presentation.

The label-only inputs included the raw versions, equivalent integer
dates and an explicit 30 minute buffer, but no latest tag or
deprecation flags. Compared with those labels, 5 files had different
version decisions using the supplied metadata. Old and new executables
agreed on the same 26 label-only command pairs and two raw inventory
pairs, including the archived prerelease and deprecated version.

The earlier GitHub release, Node, setup-action and asdf comparisons
matched in 192 pairs. Single and paired PyPI comparisons added 204
matching pairs across both input forms. Including the worked example
(plan, patch, fresh plan), these checks used 905 CLI invocations.
These are functional observations, not performance measurements.

* Candidate `95ecc1124756e9b6e74e334d41dd24f4dbf352c8a8e878ab25dc08dbd9c6cdb4`
  (source tree `56e86c00b76cb857144d4b4fdc8b73a00062bbca7d84855d7d59969cbce882c3`),
  debug CLI SHA-256 `72eea1a0a01aae17f22dc90ad8f7221a7b97e2665f05eb0231f7320a58cc5e19`,
  gzip archive `2e7bc1e8f1c47eea0cc47c037b90f15d3ec3b12c3a94890161e6e0c6ad4df08d`.
* Baseline `7a6367826500c585687a98fe0b8198ca34a7a8e1adfe2b203310a774bbc7bc28`
  (source tree `cc639aaed47c98760eb516a13d445f2d507a3971bdca75f98579af9455dc3c49`),
  optimized CLI SHA-256 `cd79667c3c5514109e17e2cb72da12d314cecfc339e71ebc155ef5b5203faad9`,
  gzip archive `341a4d7c15c0cc439bfd92832087679aaa616b3c0c04424792c0a69e56775478`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T08:21:13Z to 2027-01-01T08:27:22Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 56 tests in ten selected suites (none
skipped), and strict all-target Clippy passed. Two native-only checks
exercise an explicit zero buffer and disabling a single sibling.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Wider owner sets

The optional `--owners` source comparison adds four pinned archive
bodies (`next`, `vue`, `webpack` and `typescript`) to `q` and
`coffeelint`. A synthetic 2018-09-01 UTC clock puts all six historical
catalogues in the past. The five manifests contain 3, 4, 5, 6 and 6
exact declarations in dependencies and devDependencies. They include
non-alphabetical order, one missing final newline, mixed age thresholds,
an above-latest current and already-current siblings.

The same original worker looks up every owner, edits the source buffer
in extraction order and scans the fresh file. Repeating with the
selection fields alone gives 96 in-memory HTTP substitutes in total.
The separate schema-2 fixture retains the actual ordered release rows
and deprecation notices instead of repeating 2,109 versions and dates.
Reconstructing the projection must reproduce the exact selection data
passed to the source. The original two archived observations must also
match the earlier fixture. This comparison does not change that fixture,
invoke a registry, install dependencies, or write a branch.

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed wider decisions](../fixtures/npm-packument-owners.reference.json)
SHA-256 `e3e74c1426cf334f517db807e12244c41cef84093ec5fb9b12444b9c987c6f96`.
Source-only driver commit `a3ec67bbcb5e9e92504ccd3f2a5693529b4341f160f5ae66ed77c38426baebb8`.
An earlier attempt at 56eb56ba stopped in the Python validator:
the per-file owner list shadowed the mode flag. All 44 source
observations from that attempt matched the old fixture, but the
wider probe had not run. The fix only renamed that local list.
Old fixture verified byte for byte, 2027-01-01T08:39:38Z to 2027-01-01T08:39:47Z.
Wider capture 2027-01-01T08:39:47Z to 2027-01-01T08:39:54Z, 96 in-memory requests. Both forms
agreed: 4 files changed with 15 edits in one pass, then 3
pending updates and no ready changes on the fresh scans.

* In the three-owner file, the 864-day age rule held `next` at
  4.2.2. It still allowed `q` 1.4.1 and `coffeelint` 1.15.0.
* The reverse-order four-owner file changed all four declarations
  without adding a trailing newline. The five-owner file advanced
  `q` from 2.0.0 to 2.0.3 above its latest tag, changed `vue` and
  `webpack`, and preserved both unchanged siblings.
* With a 45-day minimum, the six-owner file advanced all six,
  including `typescript` 2.9.1 to 2.9.2, deferring 3.0.1. The other
  six-owner file already used every latest tag and did not change.
  The fresh scans retained the three pending candidates: `next`
  4.2.3, `coffeelint` 1.16.0, and `typescript` 3.0.1.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --owners --verify fixtures/npm-packument-owners.reference.json
```

The planner checks complete ownership instead of imposing a two-pin
limit. The existing 16 MiB snapshot limit and other restrictions above
remain in force. The fixed source comparison reaches six declarations;
it is not performance evidence or a claim for arbitrary project layouts.

```sh
python3 -B scripts/npm_packument_native.py --owners \
  --reference-root "$REFERENCE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS_RENOVO"
```

### Wider native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-057efe7b-npm-owners.json)
SHA-256 `37c72def64621fc495d2a9ee08f744910dffd8782ed8bac3ca395e3dbf182771`.

With complete archives and again with only the selection fields,
the CLI matched all 5 manifests: 24 declarations, 15 edits, and
3 held candidates with no ready work left on a fresh scan. Each
form used 36 commands: five initial plans, four patches, five fresh
plans and 11 intermediate plan/patch pairs. Each partial edit left
precisely the remaining owners and converged to the same final bytes.
The largest initial full-body input used 6,621,117 bytes. These observations
cover version selection and file contents, not pending UI parity.

The old label-only decisions differed from the supplied observations
in 3 of the five manifests. Both executables agreed with each other
on all 15 pairs of label-only commands and six inventory pairs.
The earlier one- and two-owner runs matched in 82 additional pairs:
27 compact, 27 original, 26 label-only and two inventory. The earlier
GitHub release, Node, setup-action, asdf and PyPI comparisons matched
in 396 more pairs. Including the three commands from the earlier
worked example, these checks used 1,073 CLI invocations. They do not measure speed.

* Candidate `057efe7b18ad82b87f76e1eb53fd5fae1b835619d8d812753c4dc06872363214`
  (source tree `63f9c444f0561792d896b2732972405103cef38471183f4e3430f7a4550bb1d0`),
  debug CLI SHA-256 `2f463fcf5b5f8ca2b3cef36496e3b07f13c92bc56cc0c4c985734f9f92a10770`,
  gzip archive `fec34f70513bf4429b6a15f770b1e05549cc87c1ce767bc221535aac4ef8f838`.
* Baseline `a1657f13d0030bc63492f9143e7f8c8a4a639d2c7b663bc0b7c708ca610d9b02`
  (source tree `9c829dc8ca9d3454b5201ea912802182f50fd752fcb4205c6f78192e327013a9`),
  optimized CLI SHA-256 `84762ca786ee4d84316c7d5fbfdba89b2159cfc71b28b203bd620c6769c078b6`,
  gzip archive `1d91b5c3f1a91cbc3a11b6820a6e181d5662d4ff98285240cc8042f27cb97675`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T09:19:15Z to 2027-01-01T09:25:55Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 58 tests in ten selected suites (none
skipped), and strict all-target Clippy passed. A native-only check also
disabled three devDependencies and matched the first three source
edits without altering those disabled declarations.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Scoped package names

The optional `--scoped` comparison adds the historical
`@types/helmet` packument (17 releases, 8 stable, latest 0.0.35).
The manifest and lookup key use the actual package name. The original
npm datasource separately encodes the slash in its observed URL. This
is an offline observation, not a request to that URL or a change to the
public registry transport.

Seven small manifests cover standalone declarations in both sections,
a scoped owner with ordinary siblings, an already-current group and a
fractional-second age boundary. At the synthetic 2017-07-06 UTC clock,
a 90-day minimum distinguishes 0.0.34 and 0.0.35. Another pair advances
the clock by one second at the threshold. Both source input forms
preserve each manifest's exact bytes, including a missing final newline.
The earlier unscoped captures must still match their fixture digests.

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed scoped decisions](../fixtures/npm-packument-scoped.reference.json)
SHA-256 `4f0099c4475d5aa956ecc261d0f39dbe60add21acaa7325e23b823980a18cac3`. Driver `e0da486f89167877b95f29442918cfda159aac57b1581a55bba8fe003a534c4d`.

* Original 44-request comparison: 2027-01-01T09:56:06Z to 2027-01-01T09:56:14Z, byte exact.
* Wider 96-request comparison: 2027-01-01T09:56:14Z to 2027-01-01T09:56:25Z, byte exact.
* Scoped 48-request comparison: 2027-01-01T09:56:26Z to 2027-01-01T09:56:36Z. The complete and
  projected packuments agreed on all 12 declarations. The first pass
  changed 4 files (6 edits); a fresh scan found 3 pending
  updates and no ready changes.

The original request URL ended in `@types%2Fhelmet`. Its query
package name, manifest keys and returned package identity remained
`@types/helmet`. With a 90-day minimum, the mixed three-owner file
moved Helmet's types from 0.0.33 to 0.0.34, q from 1.4.0 to 1.4.1
and coffeelint from 1.15.1 to 1.16.0. In the second mixed file, q
advanced from 2.0.0 to 2.0.3 while the types stayed at 0.0.34. All
three remaining holds concerned 0.0.35. Its release time was
2017-04-27T16:59:06.479Z. At the controlled clock, with a minimum of
5,985,054 seconds and a 30-minute buffer, it fell 479 ms short. The
same declaration advanced one second later.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --scoped --verify fixtures/npm-packument-scoped.reference.json
```

Use the literal scope in `npm_packuments` (for example
`npm:@types/helmet`) and in the package name inside the body and
query. The query URL must match the original request, including the
uppercase `%2F` in place of the slash. A scoped name has one lower-case
scope and one package component; each starts with an ASCII letter or
digit and may also contain dots, underscores and hyphens. The entire
name, including `@` and `/`, is limited to 214 bytes. The unscoped
rules have not changed.

For example, the mixed 90-day case emits one group of three updates:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import reference, request
data = reference(scoped=True)
case = next(c for c in data["cases"] if c["label"] == "scope-age")
print(json.dumps(request(data, case, packages=data["packuments"])))
PY
```

Use the same input with `patch <group-name>` to obtain the updated
manifest. Run both stored and complete archived bodies through the
same CLI with:

```sh
python3 -B scripts/npm_packument_native.py --scoped \
  --reference-root "$REFERENCE" --binary "$RENOVO"
```

### Scoped native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-6a96f32a-npm-scoped.json)
SHA-256 `4d5f132e96f9d58bde24acc9c242f19d1d8f00c6ef8287d8a2df24667da4501a`.

With complete archives and again with only the selection fields,
the CLI matched all 7 manifests: 12 declarations and 6 edits.
The source retained 3 age holds. Neither side proposed another
ready change on a fresh scan. Each form used 22 commands:
seven initial plans, four patches, seven fresh
plans and two intermediate plan/patch pairs. Each partial edit left
precisely the remaining owners and converged to the same final bytes.
The largest initial full-body input used 308,392 bytes. These observations
cover version selection and file contents, not pending UI parity.

The old label-only decisions differed from the supplied observations
in 2 of the seven manifests. In both cases the flat labels picked
`q` 2.0.3. The observed `latest` tag instead capped `q` at 1.4.1:
one declaration advanced to it and one stayed there. Both binaries
agreed on all 19 label-only command pairs and three inventory pairs.
Both previous unscoped observations still matched: 82 pairs across
the narrow manifests and 93 across the wider ones, including old
labels and inventory. The GitHub release, Node, setup-action, asdf
and PyPI controls matched in 396 more pairs, for 593 matching pairs
in total. Including the three commands from the worked
example, these checks used 1,233 CLI invocations. They do not measure speed.

* Candidate `6a96f32a627aa6a03a563012e650648663fdf7192158b4ae9f917ec51469244b`
  (source tree `d37dde0f694179b9b5270bc849e9b60060aaf477bf2153a344acebae03e5939d`),
  debug CLI SHA-256 `f15f9fa5dceac0f832d38acd64827755ada80f44f5cb4f9ab5aa59665c5b885e`,
  gzip archive `a3c189b7eebb690b53ebd73b8f951548cd3c2e9e83336d6eb1f5cadd2cdbedf3`.
* Baseline `eae4d2e68c10d8e55784d986e71e34b041364944adebd47abe318190204b7c36`
  (source tree `44370c668dfc920af36a6b4c08b36cdb003be5fea99b745b3144b32267c887c5`),
  optimized CLI SHA-256 `f9ea13130965a5785260e1c245addaa511973caa47d82a052adf7be89ba085da`,
  gzip archive `2e8d582cd0069c9de6da5edde1e4fb0d681be924a2f6eb6383c94dadb70f0827`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T10:16:59Z to 2027-01-01T10:24:53Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 60 tests in ten selected suites (none
skipped), and strict all-target Clippy passed. A native-only check also
disabled the scoped name with a package rule while leaving q and
coffeelint eligible. The scope remained unchanged in that proposal.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Unlocked caret and tilde requirements

The optional `--ranges` comparison separates the declared requirement
from the release it resolves to. It records the configured and effective
npm strategy, resolved current and its date, selected release and date,
and the actual text written by the source. A requirement's floor need
not be a published version. An unchanged requirement is not proof that
two raw release choices were the same.

The eleven synthetic manifests contain 23 ordinary direct declarations
from the same seven archives, including exact siblings, scoped names,
major-zero releases and a case with no final newline. The synthetic
clock is 2018-09-01T00:00:00Z. Two pairs advance it by one second:
TypeScript has 3.0.1 but no 3.0.0; webpack published 3.8.0 and 3.8.1
on the same day. The comparison checks the full response against its
projected fields and performs a fresh lookup on the edited buffer.
No lockfile, installation or registry access is involved.

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed unlocked requirements](../fixtures/npm-packument-ranges.reference.json)
SHA-256 `185adb7e4b6d194b4b1cbc74d337df921600d87199e6f18e97d279e3f8bd2d8e`. Driver `552e891d227200827f154fd1477a723331cd9e6091883ff35275fdd42ac6a99f`.

* Original 44-request comparison: 2027-01-01T10:58:00Z to 2027-01-01T10:58:07Z, byte exact.
* Wider 96-request comparison: 2027-01-01T10:58:08Z to 2027-01-01T10:58:16Z, byte exact.
* Scoped 48-request comparison: 2027-01-01T10:58:16Z to 2027-01-01T10:58:24Z, byte exact.
* Unlocked 92-request comparison: 2027-01-01T10:58:25Z to 2027-01-01T10:58:37Z. The complete and
  projected packuments agreed on all 23 declarations. The first pass
  changed 7 files (18 edits); a fresh scan found 2 pending
  updates and no ready changes.

The 17 auto declarations resolved to the strategy named
`update-lockfile`, even though no lock was provided. The six explicit
`replace` declarations stayed on replace. No lock-only update was emitted.

* q `^1.4.0` resolved to 1.4.1 without an edit. `~1.2.0` resolved
  to 1.2.1, selected 1.4.1 and became `~1.4.0`. Above latest,
  `^2.0.0` resolved to 2.0.3 without a downgrade.
* With the 30-minute buffer, moving the clock by one second changed
  TypeScript 3.0.1 from pending to ready. The proposed `^3.0.0`
  resolved to 3.0.1 on the fresh pass. No 3.0.0 was published in this
  archive. The two fresh age holds were both for TypeScript 3.0.1.
* In the webpack comparison the earlier pass chose 3.8.0 with 3.8.1
  waiting. One second later it chose 3.8.1. Both wrote `~3.8.0` and
  both fresh scans resolved to 3.8.1. Selection age is not the age
  of an already satisfying observed current.
* For `@types/helmet`, `^0.0.34` advanced to `^0.0.35` while
  `~0.0.34` already included 0.0.35. The six-owner replacement and
  seven-owner age cases each produced six edits, with all siblings
  retained. The range comparison has 11 proper, nonempty edit prefixes.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --ranges --verify fixtures/npm-packument-ranges.reference.json
```

For these unlocked inputs, use the same supplied bodies with an
explicit caret or tilde followed by a full canonical stable triplet.
The ordinary planner first resolves the highest satisfying clean
(non-deprecated) current, falling back to deprecated releases if needed.
A matching clean latest tag caps that choice. It then filters newer
releases using the resolved current, not a made-up publication at the
lower bound. The ordinary age and group policies still select changes.
The output `current` and `next` fields are requirement strings, not
claims that numeric lower bounds are available releases.

This path supports auto and replace, including an omitted strategy.
It does not infer a lock, bump, pin, peer widening, composite range,
`matchCurrentVersion` policy on ranges, or pending-state UI. Age rules
on the candidate are separate from rules on the installed release.

To print the mixed seven-owner plan input and compare both bodies:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import reference, request
data = reference(ranges=True)
case = next(c for c in data["cases"] if c["label"] == "mixed-age")
print(json.dumps(request(data, case, packages=data["packuments"])))
PY

python3 -B scripts/npm_packument_native.py --ranges \
  --reference-root "$REFERENCE" --binary "$RENOVO"
```

### Unlocked range native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-dd84f238-npm-ranges.json)
SHA-256 `2e368d0d6fa76c56d0504c4df616335973a2b0af66310bf622ac2fc9c93d3e4e`.

The ordinary CLI matched the ready decisions, literal requirements and
final file bytes on 11 manifests (23 declarations, 18 edits). For each
of the complete and projected bodies it ran 51 commands: 11 initial
plans, seven patches, 11 fresh plans and 11 intermediate plan/patch
pairs. Each proper edit prefix converged to the same final bytes.
Two source candidates were age-held on a fresh scan. Neither side had
another ready change. The largest initial archive input used
6,640,798 bytes.

The Rust tests also checked the actual lower end of the filtered
release set against the resolved current in both passes (46 checks).
They verified TypeScript 3.0.1 was bound without a fictitious 3.0.0.
For webpack, a separate native `>=3.8.1` constraint isolated the
one-second age boundary that was invisible in the original file diff.
The CLI does not report the winning raw version or pending reason.
This is not a claim of equivalent UI or locked-version behavior.

The supplied observations and flat labels selected different edits in
9 of 11 cases. This compares input semantics, not two binaries.
On identical legacy inputs both binaries agreed on 33 label-only pairs
and seven inventory pairs. The earlier npm profiles contributed 82
narrow, 93 wider and 66 scoped matching pairs. The GitHub release,
Node, setup-action, asdf and PyPI controls matched in 396 more, for
677 matching pairs in total. Including the worked example, these
checks used 1,459 CLI invocations. They do not measure speed.

* Candidate `dd84f238592974fd882005cfe7451db8c4ec54d84b667c36c96335ddb6375294`
  (source tree `6c651f70f6ba456c051dd45c03545cbbd14373b52926d55962126709a766e420`),
  debug CLI SHA-256 `c6955840ff43660872cc36fc49fc9557dfcbc0f0e88e4bb014a71a9493f6c772`,
  gzip archive `324454945e9f995528c4f0ec03ca445b7bbc9a3922c1cb7334eaf32313810cc4`.
* Baseline `16c2f0e32020ebec44da3778bc4387e9e70cf60ec2518c03f36575b1e76fea30`
  (source tree `3e607e9b45729ff0b75ee009f0a9514ad82c5e71a07755ec2276ff143fb8f96b`),
  optimized CLI SHA-256 `3c193c0ae7e66e72133778beb6c21cc224723032aa05d4dffbbab75a491f0568`,
  gzip archive `f14a9d8696a40bfa9ddf5dee429497d4fd88e69363cd6a287de7dcb3158b0433`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T11:19:13Z to 2027-01-01T11:26:29Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 63 tests in ten selected suites (none
skipped), and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Optional declarations and ordinary package fields

The separate `--optional` source comparison exercises optional, direct
and development dependencies in the same unlocked `package.json`.
Each of the eight controlled layouts has a string description, license,
module type and scripts map. Script values are inert strings. The cases
include the same literal version in unrelated fields, a script name
matching a dependency, a Unicode description, reversed physical section
order with tabs and CRLF, and a buffer without a final newline.

Compare the manager's dependency sections, names, versions and dates
before and after applying its ready edits. Check each intermediate
file against independently edited JSON, including field order and
whitespace. Use the three archived catalogs from the scoped capture
rather than a new release sample. The clock pair uses the same
30-minute buffer as the earlier observations.

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed optional declarations](../fixtures/npm-packument-optional.reference.json)
SHA-256 `f8dc40666e0d2d5bfbfa8eac21d1297a813334aacac28efa42c61851cc037813`. Driver `16677cdb9b2f43b5a6fd112ec55d97eca001be286a064cbc53d1fe000e1ef1c4`.

* Original 44-request comparison: 2027-01-01T12:01:27Z to 2027-01-01T12:01:34Z, byte exact.
* Wider 96-request comparison: 2027-01-01T12:01:34Z to 2027-01-01T12:01:44Z, byte exact.
* Scoped 48-request comparison: 2027-01-01T12:01:45Z to 2027-01-01T12:01:54Z, byte exact.
* Unlocked 92-request comparison: 2027-01-01T12:01:54Z to 2027-01-01T12:02:06Z, byte exact.
* Optional 64-request comparison: 2027-01-01T12:02:06Z to 2027-01-01T12:02:12Z. Both bodies agreed
  across ten optional, three direct and three development declarations.
  The first pass changed 7 files (14 edits); a fresh scan found
  2 pending updates and no ready changes.

Of the 14 edits, eight belonged to optional dependencies, three to
direct dependencies and three to development dependencies. There were
seven nonempty proper edit prefixes in the source sequence.

* The manager visited direct, development and optional sections in
  that order even when the document had them in reverse order. The
  intended dependency alone changed. The package version, duplicate
  description, license, type, scripts and layout were preserved.
* Both age holds on a fresh scan were for `@types/helmet` 0.0.35. In
  one file the optional q update still advanced from 2.0.0 to 2.0.3.
  In the paired-clock cases one second changed the scoped update
  from pending to ready.
* In the three-section range case, q `~1.2.0` resolved to 1.2.1 and
  its 1.4.1 update wrote `~1.4.0`. The fresh lookup resolved 1.4.1.
  All 16 declarations used the source's automatic strategy, named
  `update-lockfile` after resolution. There were no lock-only edits.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --optional --verify fixtures/npm-packument-optional.reference.json
```

To inspect the reversed-section case, which puts the optional entry
first in the file, supply the same archived releases to the normal CLI:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import reference, request
data = reference(optional=True)
case = next(c for c in data["cases"] if c["label"] == "optional-reversed")
print(json.dumps(request(data, case, packages=data["packuments"])))
PY

python3 -B scripts/npm_packument_native.py --optional \
  --reference-root "$REFERENCE" --binary "$RENOVO" --legacy-binary "$PREVIOUS"
```

### Optional declaration native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-ce7f761a-npm-optional.json)
SHA-256 `81210f1ed147f5c71c2206e37f5db9709d31b741399673bc3635c0259a0d329a`.

The ordinary CLI reproduced the ready edits and exact final files
on all eight manifests (16 declarations, 14 edits). Each of the
projected and full bodies required 37 commands: eight initial plans,
seven patches, eight fresh plans and seven intermediate plan/patch
pairs. Every partial edit converged to the original final bytes.
The largest initial request with all archived fields used
308,640 bytes.

The reversed-section example changed three dependencies and kept
the package version, script names and values, Unicode description,
tabs and CRLF intact. A native-only package rule disabling optional
dependencies left the other two edits in place. That rule test
is not a separate upstream observation.

The Rust tests compared the resolved lower end of the filtered release
set on both passes (32 checks). Two scoped source updates were still
pending on fresh scans; neither planner proposed a ready change there.
The CLI does not expose pending reasons or selected raw versions.
This covers neither script execution nor lockfile updates.

The supplied observations and flat labels selected different edits in
5 of 8 cases. In the reversed layout, for example, the supplied
latest tag gave q 1.4.1 while a bare list of labels gave 2.0.3.
This compares input semantics, not two binaries.
On identical legacy inputs both binaries agreed on 23 label-only pairs
and three inventory pairs. Previous npm profiles contributed 82 narrow,
93 wider, 66 scoped and 142 unlocked range pairs. The GitHub release,
Node, setup-action, asdf and PyPI controls matched in 396 more, for
805 matching pairs in total. Including the worked example, these
checks used 1,687 CLI invocations. They do not measure speed.

* Candidate `ce7f761a3ad4dfa32bec68f2f2a36126fabb4861d8c2d12c98a399202c1fa34d`
  (source tree `1f52d39bbbabc671ca3ca51e64246cce440569e3f511f5062fb7335dba7cb73f`),
  debug CLI SHA-256 `f2cf7cb0b18522a10c00182ca20677608a84d9be5ecb38ed33d4bf427f3f554a`,
  gzip archive `821a37be9e334e6ab40958814b15e0a35b8ae7f8a370358a4b56b8cbb5519338`.
* Baseline `e89880061a940c039889f937c4c72380e2de97f72720f63843386fb452264fca`
  (source tree `7bc9312b7a0c1a4bf77064d1f7a8b4fd8068d1cf3fdab8cd96cf0cb26f9caf34`),
  optimized CLI SHA-256 `9ee60521ca860a291268a064d8f90089c44b10f10a9c185fa0c78a9aebcb9e07`,
  gzip archive `603aa9db321047d9f78f229442842cc347d79ca85cc8e877d5061dd573571279`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T12:23:30Z to 2027-01-01T12:31:28Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 65 tests in ten selected suites (none
skipped), and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Exact npm imports in Deno

The `--deno` comparison keeps the npm datasource and changes the manager.
Use the same three archived package documents as the scoped npm cases.
The input is a generated `deno.json` with one to three unique imports,
each written as `npm:PACKAGE@VERSION` with a stable exact version. The
local import alias is distinct from the package queried.

Run the pinned Deno extractor on each initial and edited manifest in a
new empty directory shared only within the capture. The worker may
write only that directory's `deno.json`. There is no sibling lockfile,
workspace, external import map, JSR package, task, or Deno installation
step. The npm HTTP responses come from memory. No package is installed.

Compare the source's current version, manager versioning, range strategy,
release dates, pending status and ready values with complete and projected
documents. Independently check the alias, complete import scalar and exact
file after every ready edit. The clock cases differ by one second.

```sh
python3 -B scripts/npm_packument_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --deno --verify fixtures/npm-packument-deno.reference.json
```

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed Deno imports](../fixtures/npm-packument-deno.reference.json)
SHA-256 `ed8026f77d0e37b3084df1eb15c591ef614655125f5b097df95fdcabac9bb5fd`. Driver `5b0f2d6d8ea21157c3d1bcc23676c9071a08424d7aa30c25f4a1db5454ef44f0`.

* Original 44-request comparison: 2027-01-01T13:08:59Z to 2027-01-01T13:09:11Z, byte exact.
* Wider 96-request comparison: 2027-01-01T13:09:11Z to 2027-01-01T13:09:30Z, byte exact.
* Scoped 48-request comparison: 2027-01-01T13:09:30Z to 2027-01-01T13:09:42Z, byte exact.
* Unlocked 92-request comparison: 2027-01-01T13:09:42Z to 2027-01-01T13:09:57Z, byte exact.
* Optional 64-request comparison: 2027-01-01T13:09:57Z to 2027-01-01T13:10:09Z, byte exact.
* Deno 48-request comparison: 2027-01-01T13:10:10Z to 2027-01-01T13:10:21Z. Both body formats
  matched on all eight manifests, with 12 imports across three
  package names. There were 9 edits in 6 files and 3 proper prefixes.
  A fresh scan found 3 pending updates and no ready changes.

* All 12 imports used the Deno manager and Deno versioning with the
  npm datasource. The registry identity was q, not its alias
  `promise`. From 1.4.0 the source chose 1.4.1, but from 2.0.0 it
  chose 2.0.3. The unchanged case kept `lock: false`.
* Five edits affected q, two coffeelint and two @types/helmet.
  The three-import file retained every alias and its missing final
  newline. Scoped requests used `@types%2Fhelmet`; manifests kept the
  literal slash. All 12 strategies resolved from `auto` to
  `update-lockfile`, but no lockfile existed or was updated.
* At 442 days coffeelint advanced from 1.14.2 to 1.15.0, not to the
  deprecated 1.15.1 or age-held 1.16.0. From the deprecated 1.15.1,
  without the age limit, it reached 1.16.0.
* In the 90-day case the scoped update stayed pending while q moved
  to 2.0.3. One second separated the pending and ready outcomes for
  @types/helmet 0.0.35 in the paired clock cases.

For the ordinary offline CLI, use a single root `deno.json` with
`imports` and optionally `"lock": false`. An import such as
`"promise": "npm:q@1.4.0"` uses the `npm:q` observation. The alias
does not replace the registry name. Keep packages distinct and use
canonical stable three-part pins and automatic strategy. Do not mix
a package manifest, lock, separate map, Deno scopes, tasks, JSR
imports or external URLs into this profile.

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import reference, request
data = reference(deno=True)
case = next(c for c in data["cases"] if c["label"] == "deno-three")
print(json.dumps(request(data, case, packages=data["packuments"])))
PY

python3 -B scripts/npm_packument_native.py --deno \
  --reference-root "$REFERENCE" --binary "$RENOVO" --legacy-binary "$PREVIOUS"
```

### Deno native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-c45454a6-npm-deno.json)
SHA-256 `4f287fc974c9da3a3f68c447fe4c77ba60747f98c6ce83d13f021e71f363aeca`.

The ordinary CLI matched the ready selections and final buffers
for all eight manifests (12 imports, nine edits). For each of the
projected and full bodies, 28 commands covered eight initial plans,
six patches, eight fresh plans and three intermediate plan/patch pairs.
Every proper edit prefix reached the original final file. The largest
initial input with all archived fields used 308,308 bytes.

The worked example retained all three aliases, npm prefixes, the scoped
name and the absence of a trailing newline. The Rust tests also checked
the resolved lower end of the filtered release set on both passes
(24 checks). Separate native-only checks exercised a zero age buffer
and a package rule disabling the imports declaration type.

Three source updates were still pending on fresh scans. None of those
requested a ready change in the ordinary CLI. The CLI does not explain
the pending reasons or expose a distinct selected raw version. This
does not cover Deno runtime, artifacts, lockfiles or general versioning.

The two input modes selected different edits in 4 of 8 cases.
For the 442-day case, the bare list selected coffeelint 1.15.1 and q
2.0.3; the source metadata selected 1.15.0 and 1.4.1 instead.
That compares input semantics, not binaries. On identical old inputs
both binaries agreed on 23 label-only pairs and three inventory pairs.
The previous npm profiles added 82 narrow, 93 wider, 66 scoped, 142
unlocked range and 100 optional pairs. GitHub releases, Node, setup
actions, asdf and PyPI accounted for 396 more, for a total of
905 matching pairs. Including the worked example, these checks used
1,869 CLI invocations. They do not measure speed.

* Candidate `c45454a6e544d06e3dea72c79358c8e496bde479e667d3513b6b1f4cbf3179e6`
  (source tree `428f35fa9631a068009d9ec4d3f2b9524191c454c8b4e74af976801f58920c35`),
  debug CLI SHA-256 `d3ec952773413108d8defb97331815df5d662afe995a6371d7afdfff2974f20c`,
  gzip archive `007120938e9aea9e9480a83e8bb513ce1abe6d0047b4ac7fa69464e7f3704ded`.
* Baseline `83a3883091926313238c7b7e8f4baea80c7497f246bd55814a28d14c5e229b98`
  (source tree `d13493714bea1f39a299eb96e43554fee37cac9a5af3e2de96db465136aec161`),
  optimized CLI SHA-256 `d3104270a387f30d68e98ab0f4a31653b6cce072d615c9c0f878bbfcfedec2cc`,
  gzip archive `2e12db93e0ffdd0e11dfc174504059108c212d8965f035bc8579028b34a4327b`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T13:32:40Z to 2027-01-01T13:41:11Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 67 tests in ten selected suites (none
skipped), and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Independent npm manifests

The registry observation for a name can be shared. Its eligibility
cannot simply be shared: a declaration already above the latest tag
and a declaration below it have different starting points. A union
may admit an update on the wrong line. An intersection may drop one.

The `--multi` source comparison uses nine fixed snapshots of two or
three independent files. It checks both placements of q 1.4.0 and
2.0.0, equal pins at different paths, current and disjoint owners,
different starting points for deprecated releases, and a one-second
clock difference for a scoped optional dependency. The 21 files
contain 24 declarations. All `tools/package.json` files omit the
trailing newline. One pair has no root package manifest.

For each file separately the pinned npm extractor receives its actual
relative path. The source probe checks the manager's package name and
version, records the path at lookup, applies each ready literal edit
to that file, and repeats the scan. The snapshots link those rows by
label. No cross-file ownership is inferred from name alone. The paths,
clocks and manifests are controlled; the package metadata comes from
the same three archived responses as the scoped profile.

This is not a workspace discovery, lockfile or branch grouping
comparison. It does not run project scripts or contact a registry.

```sh
python3 scripts/npm_packument_source.py --reference-root "$REFERENCE" --node "$NODE" \
  --multi --verify fixtures/npm-packument-multi.reference.json
```

Reference `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node 24.22.3.
[Observed independent npm files](../fixtures/npm-packument-multi.reference.json)
SHA-256 `089eaaf7586881a3d0757d12f9c30bc05a7efe28aedc79eb6b077ad1218a07cb`. Driver `c2bb25d6bf5488ac18dff492e8ed7b8f3e41c5e3531d5ffa55b14a60e9ec96aa`.

* The previous six captures were byte exact. Their 392 in-memory
  requests ran between 2027-01-01T14:16:30Z and 2027-01-01T14:17:29Z.
* The independent comparisons ran from 2027-01-01T14:17:29Z to 2027-01-01T14:17:38Z.
  Full and projected bodies agreed on all 96 in-memory requests
  covering 24 initial and 24 fresh declarations in both formats.
  There were 18 edits in 16 files, 2 proper
  per-file prefixes and 10 proper prefixes in snapshot order.
  The fresh scans found 3 pending updates and no ready changes.

The same q response produced 1.4.1 for a declaration at 1.4.0 and
2.0.3 for one already at 2.0.0, regardless of which path had the older
declaration. Keeping 1.4.1 in the root did not prevent a 2.0.0 update
in tools. Equal pins in two nested manifests both advanced.

At 442 days, coffeelint 1.14.2 advanced to 1.15.0. The separate
declaration at the deprecated 1.15.1 remained there. Both still had
1.16.0 pending. In the three-file pair, the scoped 0.0.35 release
became eligible one second later without changing either q decision or
the root coffeelint edit. The three current files requested no edit.

This is a comparison of independent source lookups and buffers. A
snapshot's file order is the comparison order, not an assertion about
Renovate's branch sequencing.

The offline plan and patch input still takes one `npm_packuments`
entry per registry name, not per file. Each independent package.json
must have a covered npm declaration. Use exact stable pins in separate
direct, development or optional maps. Repeating a name across files is
supported; repeating it inside one file is not. The unlocked range
profile remains limited to a single root file. Do not mix workspaces,
locks, registry configuration or Deno import maps into this input.

When a name has different pins, the planner retains its latest tag and
deprecation flags alongside a single dated release list. It checks
eligibility against the current version in each file before ranking
the release. This avoids materializing a catalog per declaration and
avoids applying an older line's cap to a newer one.

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from npm_packument_native import independent_request, reference
data = reference(multi=True)
members = [(case, row) for case, row in zip(data["cases"], data["observed"]["rows"])
           if case["snapshot"] == "two-lines"]
print(json.dumps(independent_request(data, members, packages=data["packuments"])))
PY

python3 -B scripts/npm_packument_native.py --multi \
  --reference-root "$REFERENCE" --binary "$RENOVO" --legacy-binary "$PREVIOUS"
```

### Independent npm native verification

[Independent ordinary CLI results](ordinary-reference-evidence/independent-5a476d59-npm-multi.json)
SHA-256 `150b1f663d96c11e3260f8e40d79643c4367b1c1b11234c9c5e41c4cb761fef7`.

For the nine snapshots, the ready version choices and every file
after the patch matched the independent source observations. This
covered 24 declarations in 21 files, with 18 edits in 16 of them.
For each of the projected and full archived response bodies, the
CLI ran 46 commands on joined inputs and 62 on the same files in
isolation. Ten partial snapshot edits and two partial file edits
converged to the same final buffers. The largest initial request
with all archived fields used 308,750 bytes.

The worked example reused one response for q. Its root edit was
1.4.0 to 1.4.1 and its tools edit was 2.0.0 to 2.0.3. Only the
root file ended in a newline, before and after the change. The
subsequent plan needed no more edits. Separate Rust checks covered
a path-specific disabling rule and the current value at each path.

On fresh scans, two coffeelint declarations and one scoped release
were still pending in the source results. They produced no ready
edit. The CLI does not report the pending reasons or a separate raw
selection. This is not coverage of workspace links, lock updates,
live registries, branch creation or general range handling.

The supplied metadata and the label-only input produced different
edits in all nine snapshots. The label-only input moved both q
declarations in the worked example to 2.0.3. It also requested a
root q change in the otherwise current three-file snapshot. That
compares input semantics, not binaries. On identical label-only
inputs both binaries agreed on 27 combined-file pairs and 60
isolated pairs, plus three inventory pairs.
The preceding npm profiles added 82 narrow, 93 wider, 66 scoped,
142 unlocked range, 100 optional and 82 Deno pairs. GitHub releases,
Node, setup actions, asdf and PyPI added 396 more, giving
1,051 matching pairs. Including the worked example, this used
2,321 CLI invocations. They do not measure performance.

* Candidate `5a476d5960ab2933ac17a011563e90f4ed6a390084e6e7033def2c8d85651322`
  (source tree `3790989a1bf9bf7f3f59602bd0e19fc321662176c4e1e8bc08d59687f6f8805f`),
  debug CLI SHA-256 `4b5bfe9c07def00ddb1140b492089fb8b3becc47b343be2fd5f738aa560ed4fe`,
  gzip archive `aee5bf9de736b9fabd4c229b70361d968325509ccb2b22ddca1ee82dcc8bc013`.
* Baseline `bf183acb62faef78806040ca2377577d689db2ec850ae3e40b1efae5552f3439`
  (source tree `db70a835254744cf8b8ac7ace93534e5d88f455c646eac3cc02d689478af4173`),
  optimized CLI SHA-256 `ccbf427e5169e371f2a650223acd2d457cd5361367d2b4cd15836071b0a96eb4`,
  gzip archive `457579de94eeab3edad2c0f34b28a7172cb3d0c98d392cc3279cad99c1e041f2`.
* The candidate was restored byte for byte and rechecked after
  compiler cleanup. The baseline matched its recorded build digest.
  Native gate 2027-01-01T14:41:10Z to 2027-01-01T14:49:36Z.

Stable Rust 1.101.0, mold, one build job, debug symbols and incremental
compilation disabled. Formatting, 69 tests in ten selected suites (none
skipped), and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test npm_packument --test pypi_project --test planner_current_age \
  --test planner_python_types --test planner_manager_age --test provider_matrix \
  --test asdf_mixed_releases --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

## Local npm aliases

An alias such as `"promise": "npm:q@1.4.0"` has two identities. Local
dependency rules refer to `promise`; package rules and the historical
packument lookup refer to `q`. They must stay distinct when editing
the version in the declaration and when replanning the result. An npm
alias is not a Deno import-map alias.

The `--aliases` reference profile uses twelve standalone root manifests
and sixteen declarations. It exercises local and registry scopes, a
plain sibling, three declaration sections, an above-latest current,
an age boundary one second apart, and direct versus crossed selectors.
The source probe records the extracted names and alias flag, the
pre-lookup upper bound, the registry query and all intermediate edits
before the fresh scan. A missing final newline and a repeated package
version must survive the edit. The three unchanged upstream packuments
are checked in full and projected form; clocks and manifests are
controlled inputs.

Only complete stable triples are in this profile. It does not exercise
ambiguous owners, range aliases, workspaces, locks, network access,
public planning, branch publication or package execution.

```sh
python3 -B scripts/npm_packument_source.py --reference-root "$REFERENCE" --node "$NODE" \
  --aliases --verify fixtures/npm-packument-aliases.reference.json
```

The pinned source replay on 2027-01-01 recorded 15 aliases and one direct
declaration in [the alias fixture](../fixtures/npm-packument-aliases.reference.json)
(SHA-256 `b5428e261fcba7ef0b1a5cda6f324e8e63d7e5d98e9b164e0b4d6c1b8960c36e`).
Across the two forms of the same historical pages it made 64 in-memory
lookups. The first scans produced 11 version edits in eight files and
three intermediate buffers. All twelve fresh scans had no ready edit.
Two still reported a pending `@types/helmet` 0.0.35: the mixed manifest
and the instant before the age boundary. The next second allowed the
0.0.34 to 0.0.35 edit.

For `"promise": "npm:q@1.4.0"`, matching either the local name
`promise` or the package name `q` in the corresponding rule applied
`<1.4.1` and left the literal unchanged. Crossing the two names did not
apply the rule: the source emitted `"promise": "npm:q@1.4.1"`.
An above-latest `npm:q@2.0.0` advanced to `npm:q@2.0.3`. The three-owner
case advanced all three sections, including the deprecated current
`npm:coffeelint@1.15.1`. The seven prior source profiles regenerated
byte-for-byte (69 manifests, 88 edits and 488 in-memory lookups).

For `plan` and `patch` with supplied packuments, use the registry name
for the lookup key (`npm:q`, not `npm:promise`). The snapshot must account
for every direct dependency in the root `package.json`. If the file
contains an alias, all pins including ordinary siblings must be exact,
with one local key and one owner per registry package. The planner checks
each literal against the extractor's section and local name before
binding its version to the supplied response. The original local key,
`npm:` prefix and scope stay in the file. This profile does not extend to
independent paths, shorthand aliases, ranges or dependency artifacts.

```sh
python3 -B scripts/npm_packument_native.py --aliases \
  --reference-root "$REFERENCE" --binary "$BINARY"
```

### Observed native results

[Independent CLI record](ordinary-reference-evidence/independent-f8d2f224-npm-alias.json)
SHA-256 `84b6bf259e29feaede203b7e1fa4544c34c2fe41309d87fd65598a96304c8ea8`.

Both complete and projected historical responses produced the same
ready selections, exact file bytes and fresh plans as the source
on all twelve examples. Each form took 38 CLI commands including
the three intermediate file states. The largest input with all
archived fields used 308,479 bytes. A separate Rust check verified
the resolved release for each of 16 declarations before and after
editing. Another held only the scoped optional dependency using
its local name, package name and section together.

The independent three-section replay changed only the three
version tails. For example, `@demo/lint` remained the local key
for `npm:coffeelint@1.16.0` while the project version stayed
`1.4.0`. A subsequent plan selected no update. The two pending
source observations also produced no ready edit. The CLI does not
report the upstream pending reasons.

Supplied metadata and old labels gave different choices in
5 of the twelve manifests. That compares inputs, not binaries.
For `promise`, the historical latest tag held the update at
`npm:q@1.4.1`; the same labels without that tag selected
`npm:q@2.0.3`. With identical label-only inputs both binaries
matched on 33 stdout pairs and three inventory pairs.
Sixteen prior control profiles matched on 1,411 more pairs:
871 for the seven previous npm profiles, 396 for GitHub releases,
Node, setup actions, asdf and PyPI, 93 for Cargo sparse, and 51
for HTML. The 2,974 CLI invocations include a repeated old HTML
inventory and the separate three-section example. This comparison
does not measure speed or cover live registry access.

* Candidate `f8d2f2242c1291dff5bbf77d2b2deb46db13a8df95766d210bb5567ba56c4f9a`,
  source tree `2b6cca6367c51ed1e6d861b889527380d205b34072fbaf1e5bd7c9ef0850a977`,
  debug CLI SHA-256 `d83377717dbee613a27ac78caf7b08c237eca03c94b78adae605c25b7e4248c4`,
  gzip SHA-256 `23634f21747e76945d8aab78e12350b6d3207635e510288dc5c04d28dcd87e8c`.
* Baseline `cffdf5d2292d4f813711958d3fa057a328b021a42292d5cb7a15a5d0835657c7`,
  source tree `c3a2a84a07c9562ac6d6dd99311ea7880e93d977af31538651232eb117385919`,
  release CLI SHA-256 `cc54ffb203904ee551dd648b4da4941c5580a684e5fcddba158bb8fadcb723aa`,
  gzip SHA-256 `257ab3eb801bd4708b0be4d22bc39f47f2dc1ec4ef2b5219f2a6799f0a98fd81`.
* Both archives were restored and compared byte for byte. The
  candidate was rechecked after compiler cleanup. The native gate
  ran from 2027-01-01T18:20:00Z to 2027-01-01T18:29:26Z.

Stable Rust 1.101.0, mold, one build job, no debug symbols or
incremental compilation. Formatting, 104 selected tests in 17 suites
(none skipped) and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features --test npm_alias --test planner_alias_ignore \
  --test html_cdnjs --test registry_matrix --test crate_sparse \
  --test cargo_requirements --test planner_cargo_types \
  --test npm_packument --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
