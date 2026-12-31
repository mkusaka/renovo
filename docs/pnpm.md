# Native pnpm direct-leaf transactions

`verify-pnpm` reconstructs a root `package.json` and `pnpm-lock.yaml` from
reviewed bytes in memory. `branch-pnpm` applies the same checks and creates a
local Git branch. Neither command runs pnpm, evaluates repository code,
contacts a registry, accepts a worker patch or takes credentials.

For read-only planning, `matchCurrentAge` can use the installed version of
a stable caret or tilde range from its own importer in a verified pnpm v9
workspace lock. The planner checks the importer roster, manifest specifiers
and reachable registry records before looking up each installed release in
the supplied timestamp catalog. A `workspace:*`, `workspace:^` or
`workspace:~` row may coexist with those ranges when its canonical `link:`
path resolves to a uniquely named package in the same workspace. That row
supplies no registry release age.
Direct catalog references, direct registry aliases, other link forms and
conflicting or incomplete inputs cause this age check to fail. Planned
groups still carry the `shared_resolution_disabled` hold.

## Trusted input

A supervisor must authenticate the update plan, release evidence, revision
and origin of the original files before invoking either command. Use one
private JSON input containing exactly these fields.

| Field | Meaning |
| --- | --- |
| `revision` | Full lowercase Git commit ID matching the command line |
| `group` | Reviewed Renovo group with npm manager and datasource, current and target pins and root manifest path |
| `files` | Map containing only the original `package.json` and `pnpm-lock.yaml` text |
| `trusted` | One `manager: "npm"` receipt per update with `file`, `package`, `version`, `resolved` and `integrity` |
| `archives` | One object per update with `package` and `tgz_base64` containing the compressed package bytes |

```sh
renovo verify-pnpm weekly "$base" < transaction.json
renovo branch-pnpm weekly "$base" < transaction.json
```

Verification returns a JSON map of both replacement files and does not
inspect Git. Keep this output private when the source files are private.
Branch creation requires the repository root and checks the immutable
tree for workspace declarations, conflicting lockfiles, local npm settings,
pnpm hooks and case aliases. It checks the original blobs against the same
revision. It returns a publication record without updating the working tree
or pushing a ref. Keep the JSON input outside the repository.

## Admitted grammar

- One root importer, lockfileVersion `'9.0'`, LF endings, default
  `autoInstallPeers: true`, `excludeLinksFromLockfile: false` and optionally
  `dedupePeers: true`. The entire original lock must reproduce byte for byte.
- Up to 256 distinct direct leaves. Use lowercase plain keys starting with
  a letter or scoped names in single quotes, such as `'@scope/leaf'` and
  `'@scope/leaf@1.2.3'`. The trusted URL must bind the full package scope
  and use only the leaf name in the tarball filename.
  Use exact stable three-part pins in `dependencies`, `devDependencies` or
  `optionalDependencies` and one SHA-512 resolution per leaf. Each package
  must appear in exactly one section. Required and development leaves have
  empty snapshots. Optional leaves must have just the `optional: true`
  snapshot field and an exact resolved version. A skipped optional
  package with no resolution cannot authorize a change.
  Root `peerDependencies` may repeat a production or development
  dependency with the literal wildcard `*` or a full stable caret or tilde
  range such as `^1.0.0`. Up to 32 ordered, disjoint caret or tilde ranges
  may be joined with ` || `. Both original and proposed pins must satisfy
  the unchanged range, possibly through different alternatives. These
  peers reuse an existing importer row. A `peerDependenciesMeta` record
  may contain exactly one Boolean `optional` flag for a declared peer.
  It describes consumers and does not change a direct installation's
  role. Empty dependency maps have no importer rows. Unbound peers,
  optional-only bindings and other peer constraints are held.
  No ranges on direct pins, aliases, scripts, workspace links, transitive
  edges, patches or extra YAML fields. Noncanonical ordering or formatting fails.
- The manifest may also have string `name`, `version`, `license` and
  `description`, boolean `private` and an exact `pnpm@X.Y.Z` package manager
  version from majors 9 through 11. A Corepack suffix of `+sha512.`
  followed by exactly 128 lowercase hexadecimal digits may be preserved.
  This is a syntax check only. No tool is installed or updated and the
  digest is not authenticated. A separate tool importer still requires
  an exact unhashed pin. Input limits are 16 MiB per transaction,
  256 KiB per manifest, 1 MiB per lock and 8 MiB per compressed archive.
  Manifest and lock limits apply before and after reconstruction.
- The supervisor must independently attest that the new release is a
  script-free leaf. The verifier checks a canonical npm registry tarball
  URL and hashes the supplied compressed bytes against that receipt. It
  never unpacks tarballs or authenticates the issuer of a supplied digest.
  Only strictly increasing versions with changed integrity qualify.

## Evidence

Run `cargo test --locked --test pnpm` for synthetic exact-byte comparisons,
invalid scope and graph cases, Git preconditions and idempotent replay.

The initial frozen offline trial with an empty store failed because pnpm
needed cached release metadata for its supply-chain checks. To reproduce
the full comparison with the CI-pinned pnpm 11.29.1 and Node 24, run

```sh
python3 -B scripts/pnpm_oracle.py --binary target/release/renovo
```

The script creates synthetic tarballs containing only package.json and
serves them from a temporary loopback registry. pnpm generates both reference
locks while populating a private cache. The registry stops before verification.
The canonical registry URL in the simulated release receipt is used only
for local string validation. The script requires exact byte equality with
pnpm's independently generated update of an unscoped dependency and a
scoped development dependency in one group. A third leaf stays unchanged.
The script checks all direct versions using
`pnpm list --lockfile-only`, then performs two `--frozen-lockfile --offline`
installs in fresh directories. It verifies the installed manifests and
unchanged lock bytes. Scripts and pnpm hooks are disabled throughout.
The replay also resolves two fresh controls with an optional production
leaf in place of the required one. An offline lockfile-only trial on
pnpm 11.25.0 omitted an optional package despite a warm store. Both
controls now resolve against the disposable registry before it shuts
down. A fresh frozen offline install must contain the updated optional
package, updated scoped development leaf and unchanged third package.
No external registry or package code is needed. This exercises the pinned
tool and synthetic leaves only. It does not certify arbitrary package graphs.

After shutdown, the same replay generates two more v9 locks using
`--offline --lockfile-only --ignore-scripts --ignore-pnpmfile`. Each
workspace has a CLI linked to a local library. One workspace has a root
package and the other has only a root marker. An unused catalog entry
provides a proposed update without asking pnpm for an external package.
For each workspace the planner checks the generated inventory and four
in-memory variants with a missing, replaced, duplicate or incorrect root
importer. All ten checks require the shared-resolution hold. The eight
mutations also require `unverified_pnpm_importers`. The generated files
must remain unchanged. These checks establish [ownership diagnostics](workspaces.md#pnpm-shared-importer-inventory)
only and do not authorize shared transactions.

### Pinned local comparison

An isolated pnpm 11.29.1 probe under Node 24.24.0 used the npm registry
tarball after verifying its SHA-512 integrity and SHA-1 checksum. The
launcher ran from a temporary directory without a global installation.
The debug CLI with SHA-256
`0e957907e907ca38874ce4c278bada3673b32674d5929f4bb9bcf264ff35252c`
passed the full replay. Both grouped updates, both byte comparisons,
two lockfile lists, two frozen offline installs, eight membership cases
and ten importer inventory cases matched.

A separate offline probe read the unmodified workspace markers and locks
of the [three pinned public snapshots](workspaces.md#pnpm-shared-importer-inventory).
It copied only the name, version and dependency sections of each public
manifest. Scripts and package manager selection were excluded. A synthetic
child package tested the root-only selection. Recursive listing selected
only the root in each case. Lockfile-only listing matched the project
importer's direct names and base versions for all six declarations in
yaml-dts-gen, four in json-dts-gen and eight in ts-no-unused. The last
eight also matched when reading only the final project document.
The probe retained the original lock bytes and performed no public
project installation. This comparison does not validate transitive edges.

### Development pin graph checks

The development pin preview, candidate checks and local review path
bind each project's literal snapshot dependencies and optional dependencies
to the destination package and exact snapshot, including scoped aliases
and nested peer versions. The final project document is checked separately
from an optional package manager document. The tool document uses its
own walk from the declared pnpm version, including platform packages.
Tool metadata need not include archive integrity. A record in one document
cannot supply a missing identity in the other. Each project snapshot
needs a package with a SHA-512 integrity field. The reader rejects duplicate declarations,
unsupported resolutions and dangling edges before returning any pins.
An iterative walk starts at the importer and follows edges and named peer
contexts. It indexes borrowed record bodies, visits each snapshot once and
rejects disconnected cycles and surplus package records. Up to 65,536
snapshots and 65,536 edge and peer-list entries are accepted.
Names in `transitivePeerDependencies` describe peer metadata and do not
require installed records.

Like the leaf transaction, the pin path accepts and preserves a single
`dedupePeers: true` between the auto-install and exclude-links settings.
Root optional dependency ranges are checked against the exact importer
and left unchanged when pinning development dependencies. Dependency
sections must have disjoint names. The walk follows required paths first,
then optional paths, then remaining peer contexts. A snapshot reached
solely through optional dependency paths must carry `optional: true`.
A required path takes precedence. A peer suffix alone does not establish
the installation role. For example, the mixed public lock lists yaml
as an optional package despite its presence in several required packages'
peer suffixes. The role check does not classify peer-only nodes.

These checks establish internal references in the supplied graph.
They cannot establish that a registry declared every edge or that the
tarballs match the lock. The public pin comparison includes stale and
duplicate ordinary and alias destinations, a disconnected self-cycle and
peer identity controls.

### Root peer freshness

For exact leaf transactions, six fresh pnpm 11.25.0 installations with
synthetic metadata compared two releases, each with no peer, a production
wildcard peer or a scoped development wildcard peer. The locks matched
byte for byte within each release. The pinned replay checks both wildcard
peers together using the original and proposed locks under frozen offline
conditions and compares both resulting files with the reviewed request.
Separate controls check a compatible caret range and hold ranges that
exclude either the old version or its proposed replacement.

The pinned replay uses the same warm metadata and a stopped loopback
registry to compare six root-peer declarations. Each case exercises
`--offline --frozen-lockfile --lockfile-only` with scripts and pnpm hooks
disabled. A peer with `*`, `catalog:` or `workspace:*` repeats the name
of a development dependency in three cases. The preview must restore
the original exact lock and edit just the development range. The other
three cases use an absent name and must produce
`ERR_PNPM_OUTDATED_LOCKFILE` in pnpm and a complete hold in Renovo.
A cache miss is inconclusive and fails the comparison. No case may
create a node_modules directory or alter either input.

Listing a lock alone cannot establish that it is fresh. For example, a
synthetic unmatched peer in the yaml-dts-gen projection left the six
listed direct versions unchanged. An offline frozen comparison of that
public input lacked cached metadata, so only the warmed synthetic test
is used to classify the peer mismatch.

The debug CLI with SHA-256
`00dc5db9ab0b6e58d97e5a7c5970eca38c6e51f09f289600c0869782a2c05885`
passed the complete pnpm 11.29.1 replay on Node 24.24.0. One initial
importer-generation subprocess exceeded 45 seconds. Running the importer
and peer checks separately with a longer local deadline succeeded. A
full retry with the original 45-second subprocess deadline then passed
all six peer cases, ten importer cases, eight membership comparisons and
the two-leaf update with both frozen installs and byte checks. The same
binary rejected an unmatched optional wildcard peer in both a selected
preview and a supplied candidate. The matching one-pin control passed.

## Explicit shared-lock proposal

`verify-pnpm-workspace GROUP BASE_SHA` is an opt-in, in-memory operation
for a closed, reviewed workspace. Its stdin envelope is identical to
`verify-pnpm`. The supervisor supplies the original files, exact plan,
revision, receipts and compressed archives. It authenticates the complete
snapshot at the approved revision and checks that there are no unreviewed
package-manager settings or competing inputs outside the snapshot. The
command does not read a repository or establish provenance.

The shared and standalone pnpm commands accept one JSON object of at
most 16 MiB. Every group, update, dependency, receipt and archive must be
an object with named fields. The decoder rejects positional arrays,
unknown fields and duplicate decoded paths. It bounds the inventory at
67 entries, allowing the full 64-member roster plus the root, lock and
marker. Each list of updates, receipts or archives is capped at 256.

In this mode `files` must contain the root `pnpm-lock.yaml`,
`pnpm-workspace.yaml` and every member manifest. Include the root
`package.json` exactly when the project has one. A virtual workspace
has neither that file nor a dot importer. Supplying just one of those
inputs rejects the proposal.
The reviewed marker is the complete membership list. Use a `packages:`
line followed by one literal directory per line. Indent every dash by
two spaces or put every dash in the first column. A single-line list
such as `packages: [apps/api, 'apps/web']` uses a comma and one space
between items and may include a trailing comma. The same restricted
path works unquoted, single-quoted or double-quoted. Escapes, comments
and surrounding whitespace are rejected. A block list looks like this.

```yaml
packages:
  - apps/api
  - 'apps/web'
```

- Supply 1–64 distinct relative directories of up to 499 bytes. Components
  start with a lowercase letter and use lowercase letters, digits, dots,
  underscores and hyphens. Package manager filenames, node_modules,
  trailing dots, YAML keywords, wildcard selectors and settings are held.
- The root package, when present, and members must have unique package names, stable versions
  and `private: true`. Only the root may declare a package manager.
  Member packages cannot double as external dependencies. Each direct
  section may retain `workspace:*`, `workspace:^` or `workspace:~` for a
  different package in the roster, including the root when present.
  Exact, caret and tilde workspace references with a complete stable
  version are also accepted when the target satisfies the constraint.
  The declared name must resolve to the canonical relative `link:` value
  computed from both importer directories. Self references, alternate
  spellings of a path and missing targets are rejected.
  The link cannot back a peer or receive an external update. Other
  links, catalogs, scripts, peer suffixes and transitive edges are held.
  A peer must be backed by a required direct pin in the same importer.
  The unchanged constraint must cover its original and proposed versions.
  A dependency in another member cannot supply the binding.
  Each importer retains its declaration section. A shared snapshot
  for one exact external package and version must contain
  `optional: true` exactly when all users of that record use
  `optionalDependencies`. Any production or development user requires an
  empty snapshot. This applies to updated and unchanged leaves alike.
- Each workspace has at most 256 direct declarations. The manifests
  together and the lock each have a 1 MiB limit, individual manifests
  have a 256 KiB limit and the marker has a 64 KiB limit.
- The original v9 lock must reproduce exactly, including empty importer
  maps and unchanged packages. A package may have distinct exact
  versions in different importers. All users of the same original
  package/version record must move together; users of other versions
  keep their installed record. Supply one independent receipt per file
  and package, plus one compressed archive per unique updated package.
  The receipts for a package must agree on the new version and digest.
  When that target is already installed, its existing digest must match
  the receipt. Snapshot optionalness is then recomputed from the retained
  and updated users of each exact version.

pnpm sorts importer declarations by package name, but sorts packages
and snapshots by the complete record key. In the pinned pnpm 11.29.1
probe, `demo` preceded `demo-a` in the importer, while `demo-a@1.0.0`
preceded `demo@1.0.0` in both record maps. The same distinction applied
to scoped names. Both leaf commands bind original integrity fields and
emit records in that order. Shared records compare the complete
name and version, including the separator. This preserves the integrity
of an untouched version when another record moves. A separate 11-importer
offline fixture confirmed directory ordering across hyphens, dots,
nested paths, digits and underscores.

The command returns just the edited manifests and a single reconstructed
lock. Any discrepancy rejects the entire proposal. No worker candidate,
registry access, install, branch or shared writable directory is involved.
The planner's shared-resolution hold and the ordinary single-importer
commands remain unchanged.

The offline test in `scripts/pnpm_oracle.py` generates independent base
and reference workspaces from the warm synthetic store. The planner
must retain three jobs, including two members that consume the same leaf
in different dependency sections. A second run replaces the development
use of that leaf with an optional use and checks that its production
consumer still requires the shared snapshot and retains its wildcard peer.
It also retains versioned links from the API and web member to the root
and from the root to idle.
A third run omits the root manifest, moves its dependency to a fourth
member and preserves three links to the idle member. Production,
development and optional entries exercise different workspace shorthands.
Each run checks the four external declarations, the three manifest
paths checked by the planner, the lock owner and the per-directory jobs.
The runs use indented, inline and unindented lists respectively.
Two archives cover three receipts in each run.
The test compares all replacement bytes and requires a fresh frozen
lockfile-only check with scripts and hooks disabled. It also verifies
that a partial update of a shared exact version, a replay against the
updated base, positional archives and an unknown dependency field are rejected.
Two additional workspaces exercise a package with different installed
versions: updating only one to a new version, and merging into a target
already used by another importer. The comparison uses separate generated
base and reference workspaces, requires exactly one manifest plus the
shared lock to change, checks empty replan under the scoped rule and
requires another frozen lockfile-only check.

### Reviewed local shared pnpm branch

`branch-pnpm-workspace GROUP BASE_SHA` consumes the same strictly
decoded envelope as `verify-pnpm-workspace`. It first independently
reconstructs the complete proposal, then requires a trusted Git checkout
at the approved full commit ID. Every supplied original blob, including
unchanged member manifests and the marker, must equal its committed base
bytes. No work-tree file or caller-supplied candidate is used in the
transaction.

This initial publication path requires a closed ASCII regular-file Git
tree. Competing or omitted package manifests, lockfiles, workspace
markers, package-manager configuration, tracked node_modules, symlinks,
submodules and aliases of reviewed directories are held. A repository
with another independent JavaScript project must be reviewed separately.
The ordinary single-importer and automatic plan restrictions stay in
place.

The verified change creates or reuses a content-addressed local branch
using a private Git index and compare-and-swap against the same base.
The original checkout, real index and HEAD do not move. A repeat with the
same verified tree returns the existing commit. **Remote staging remains
held** for this shared pnpm layout; the local branch is neither a push
nor authority to create a pull request.

At code revision `e9fdcdf`, targeted official stable Rust 1.101.0
Nextest passed 32/32 cases without skips, and focused Clippy passed.
The four new integration tests cover SHA-1 and SHA-256 root and virtual
workspace branches, exact prospective tree and unchanged real index,
HEAD and dirty files, idempotent replay, stale or mismatched unchanged
inputs, competing tracked settings, alias paths and a symbolic link.
Attempting the ordinary remote staging check for each shared branch
remained held. This is local synthetic Git evidence, not remote approval.
The actual pnpm 11.29.1 divergent-workspace replay then reused both
independently generated lock pairs in disposable SHA-1 and SHA-256 Git
repositories. Both local branches matched every prospective file byte,
returned the same commit on replay, kept the checkout and HEAD unchanged,
and retained the ordinary staging hold. The reference driver now runs
these checks as part of the same opt-in pnpm comparison.

### Explicit reviewed local shared-workspace inspection/recovery

`stage-check-pnpm-workspace GROUP BASE_SHA TREE COMMIT` accepts the
same complete strict shared-workspace receipt as
`verify-pnpm-workspace` and `branch-pnpm-workspace`. A distinct sealed
whole-workspace authority binds every unchanged member manifest,
literal marker, exact original root lock and complete selected
cohort/archive receipts again through the original verifier and the
same closed committed layout. Neither a generic verified patch nor
a single importer receipt substitutes for this mode.

The live direct content-addressed candidate must have no recovery ref;
its tree and sole parent must equal the supplied tree and base. The
complete raw diff may contain **only** the selected changed manifests
and root `pnpm-lock.yaml`, with one to 65 manifests and unchanged
regular-file modes. All expected changed paths must be distinct and
each candidate blob must equal the independently reconstructed output;
unchanged original manifests and marker cannot change. HEAD and ref
identity are rechecked after reading. A successful read-only response
includes the exact modified-file count, `reviewed_only: true` and
`remote_stage: false`. It is not a lease or a remote approval.

`restore-pnpm-workspace GROUP BASE_SHA TREE COMMIT` reruns the same
complete sealed workspace verification and immutable roster checks.
It requires the exact withdrawn direct recovery ref, absent live
candidate, exact sole parent/tree, full changed-path set and content.
The existing local atomic ref transaction verifies HEAD, creates
the same live ref and deletes that exact recovery ref. A live branch
cannot be restored again. Ordinary candidate retries cannot restore a
withdrawn branch. Generic stage and generic restore remain held,
including after explicit typed recovery; no actual remote staging, pnpm
resolver worker, registry lookup, or external publication is authorized.

The prior exact native revision `3f290cb9` (immutable debug SHA-256
`e1900ef4a1c74af7a0d43e1b3a69aea6db665542bf2b9b52b76862859ddbb7a3`)
was independently observed in two disposable literal/virtual SHA-1 and
SHA-256 repositories: both exact shared local branches had two
modified files and all other originally reviewed blobs unchanged;
both generic stages held, both withdrawals succeeded, both generic
restore calls held (`unsupported project layout`), and subsequent
withdrawn stage held. There was no external request. This is the
previous behavior, not typed stage/recovery evidence.

Opt-in comparison of the new typed lifecycle:
```sh
python3 -B scripts/pnpm_oracle.py --binary target/release/renovo \
  --pnpm /trusted/pnpm --workspace-review
```

The fixed pnpm 11.29.1 synthetic fixture also constructs three shared
literal, mixed and virtual cases with four changed files (three
manifests and the root lock), and two divergent-version cases with
two changed files. Each newly observed exact local candidate's live,
withdrawn and restored identities are checked, unchanged original
files retained, generic stage/restore remain held, and an independent
offline frozen lockfile-only run consumes the actual committed candidate
blobs in a new directory. The existing local loopback metadata and
inert fixture archives are used; no actual external registry or user
project is touched by this comparison. Native regressions additionally
check partial/extra/incorrect/mode-changed candidate trees, wrong
sole parent, symbolic refs, distinct independently valid but wrong
original marker, malformed or incomplete cohort receipts, changed
HEAD and an omitted committed workspace control. Their separately
verified native and actual fixed pnpm evidence follows.

#### Verified typed shared-workspace local inspection/recovery

At exact combined source
`647a53b04425b9d92cf332520ddb21e884583b73a13175f0949942778a358711`
(immutable debug executable SHA-256
`cba931705d3f34fd302c9ccdb9b5da85a852eb4bf811133e2c7f98fff7382701`),
official Rust 1.101.0 private package-clean Nextest passed 142/142
focused tests across fifteen binaries (552 skipped/filtered); focused
all-feature Clippy with warnings denied, formatting and diff checks
passed. The newly selected native tests verified all four literal/
virtual SHA-1/SHA-256 typed local lifecycles, a complete three-file
multi-importer candidate and rejection of partial/extraneous or
incorrect candidate trees and omitted original control inputs.
Python 3.12/3.13 static fixture suites each passed 22/22.

Actual fixed pnpm 11.29.1 with Node 24.22.3 and
`pnpm_oracle.py --workspace-review` retained the independently
generated direct two-pair exact/frozen locks, eight membership,
ten importer and six peer cases, five range controls, optional
snapshot and development pin checks. All three shared, mixed and
virtual four-file local candidates and both divergent two-file
local candidates matched the complete SDK-derived prospective
file maps and preserved their unchanged original members/marker.
Five live typed observations succeeded, five withdrawn typed
observations held, five exact original receipt-bound local
restorations succeeded, five restored typed observations and five
same-commit retries passed. Generic stage and generic restore held
for all five candidates, generic stage after recovery held for all
five, and the five newly added committed candidate offline
frozen lockfile-only checks independently passed. The branch
verification used only inert fixture packages on a disposable
loopback metadata server and warmed offline store, with scripts
and pnpmfile disabled. No actual external registry, user project,
remote ref or production publication was used.

### Distinct installed version evidence

At code revision `66e1105`, official stable Rust 1.101.0 and mold
passed all 28 focused Nextest cases, with no skips, and focused Clippy.
The pnpm 11.29.1 replay passed the existing direct, optional, mixed
and virtual workspace controls plus two distinct-version cases. In one,
only the API importer advances and a different installed web version
retains its original package record. In the other, API merges into the
web importer's existing target record after matching its integrity.
Both byte comparisons, scoped replans and offline frozen lockfile-only
checks passed. The web manifest remained unchanged in both cases.
The prior baseline at `57176f60` explicitly rejected these two valid
proposals. The complete-owner check for an exact original record and
the ordinary planner's shared-resolution hold remain in place.

### Isolated replay evidence

Five checks passed in a small Ohm Rust harness linked with mold. The
harness used the actual strict JSON reader, archive verification, approval
binding, workspace roster, graph and lock renderer. It checked exact
replacement lock bytes, stale inputs, invalid evidence, directory and
member limits, and all three literal quoting styles. The compiler's
reported peak RSS was 204,680 KiB. This is a build measurement for the
harness only. Its manifest edit was a fixed fixture substitution. The
complete CLI still needs to replay the planner and provider edits and
compare them with pnpm's independent frozen installation.

An expanded six-test run also passed the exact 512-byte member path,
256 KiB manifest and 1 MiB combined manifest boundaries. Each limit
was tested independently with a one-byte overflow.

A second Ohm harness substituted the earlier Renovo CLI's `plan`, `patch`
and development-pin preview commands for the isolated fixture edit. The
new receipt and lock code then passed `scripts/pnpm_oracle.py` against
pnpm 11.29.1. The loopback registry served five synthetic archives for
`renovo-fixture-a`, `renovo-fixture-a-extra` and `@renovo-fixture/dev`.
Two direct lock lists, two byte comparisons and two offline frozen
installs passed, along with eight membership, ten importer and six peer
checks. The separate four-importer proposal changed three manifests
and one lock using two archives. Its fresh offline frozen lockfile-only
check passed and both stale and partial proposals were held. The
split run exercised actual provider edits but did not test a single
current binary, branch creation or publication.

### Optional and peer transaction replay

The focused Ohm and mold run used pnpm 11.29.1 and Node 24.24.0.
Two concurrent package manager processes were killed during initial
trials. A serial replay on two CPUs with a 192 MiB Node old-space limit
passed with the original per-command deadlines. The heap limit is not a
measurement of total memory.

- Both direct package listings and frozen offline installations matched.
  The development pin preview agreed with the six frozen peer checks.
  Two more frozen checks covered simultaneous scoped development and
  production peers. Five range controls covered retained and held pins.
- A fresh optional installation contained all three expected releases.
  The development edit kept the optional production range unchanged.
- Each four-importer workspace produced three edited manifests and one
  lock using two archives. Both the production/development pair and the
  production/optional pair matched the independently generated references.
  Fresh frozen checks passed. Each workspace held all four invalid requests.

The harness used the strict transaction decoder, archive checks, npm
declaration locator, graph projection and lock reconstruction. It supplied
the three workspace updates directly and substituted command dispatch,
literal roster handling and the final manifest span replacement.
It did not test the planner, workspace discovery or Git publication.
An earlier 11.25.0 run did not reproduce the required error classification
for an unbound peer. Only the pinned version passed these controls.

A separate pnpm 11.29.1 matrix used 20 fresh installations with a
disposable registry. Each of two releases had a baseline manifest, two
peer metadata variants, a variant with an empty optional section and
three single-section manifests with and without the other empty maps.
Both values of the Boolean peer flag matched the corresponding direct
installation. Every empty map variant retained its baseline lock bytes.
No workspace peer declarations were admitted by this comparison.

A focused pnpm 11.29.1 replay also exercised the mixed-role workspace
with a backed peer and the four-member virtual workspace with a sibling
link. Each proposal matched three changed manifests and the reference
lock, passed frozen offline validation and rejected four invalid inputs.
This isolated harness supplied updates directly and substituted the
edit dispatcher. The full oracle also requires the planner output.

An independent pnpm 11.29.1 offline check used six workspace members.
Each of three consumers referenced three siblings using the wildcard,
caret and tilde shorthands. All nine combinations of dependency section
and shorthand retained the original specifier and produced a relative
link without a package snapshot. A second check used eight projects to
cover links to and from the root, an ancestor and a member in a separate
subtree. Frozen validation preserved every byte in both cases.

A six-member variant with version `1.2.3` retained `workspace:1.2.3`,
`workspace:^1.0.0` and `workspace:~1.2.0` in all three dependency
sections and passed frozen validation. Fresh lockfile-only runs also
linked that package for `1.2.2`, `^2.0.0` and `~1.1.0`. The verifier
holds those three cases because the local version fails the declared
constraint. Lockfile equality alone cannot establish that match.

### Maximum reviewed importer scale

`scripts/pnpm_record_scale.py` builds a deterministic synthetic workspace
of 64 importers and 256 dependency declarations at the reviewed owner
and update limits. Every scenario must return the exact independently
constructed manifests and lock; the script also requires identical raw
output hashes across all successful samples. The same-version case changes
256 declarations in 64 manifests and one lock. The distinct-version case
advances 128 declarations in 32 manifests and one lock, retaining all
32 unrelated owners and their original package records. The old binary's
distinct-version rejection must be the expected bounded hold; its rejection
time is not compared with successful proposal generation.

```sh
python3 -B scripts/pnpm_record_scale.py --binary /trusted/candidate/renovo \
  --baseline /trusted/baseline/renovo --runs 7
```

A local Linux x86_64 (6.18.64, nine available CPUs) comparison on
2026-12-31 used official Rust 1.101.0 release binaries from `57176f60`
(baseline SHA-256 `3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`)
and `b5a8606` (candidate
`ea0fd17cb5b71465dfcf6720718034375909803e9d8f7c128293d414f2d4aeca`).
The compiler optimization profile and linker were the same, but only the
candidate was path-remapped. The scheduler ran no other project builds
during this paired interval; an independent reference comparison remained
active. These are local observations, not isolated benchmark or global
speed guarantees. One first sample and seven repeated samples per binary
were collected, interleaving the binaries for the same-version case.

| Scenario / build | First wall (ms) | Median of seven (ms) | Slowest of seven (ms) | Max child RSS (KiB) |
| --- | ---: | ---: | ---: | ---: |
| Same version / baseline | 10.865 | 10.037 | 28.009 | 8,904 |
| Same version / candidate | 18.983 | 9.331 | 56.730 | 9,312 |
| Distinct versions / candidate | 11.560 | 19.146 | 50.523 | 9,232 |

The maximum isolated no-program launch control was 7,296 KiB. The same
version output bytes matched in all 16 samples (SHA-256
`c3c404accae95ae8018f6febc10467d3e60b8fca1ed46c38bfa00bf0631b542f`);
all eight candidate distinct-version samples matched the expected patch
(`b62bc03169d56a839835c5e56dadbfbd8174b16d198ef5ce12fa063b5cef0be6`).
The old binary explicitly held that second input. The candidate median
was modestly lower on the common case, but its first/slowest observations
and peak RSS were higher; this result does not establish a speed or tail
latency improvement. The real pnpm frozen and byte comparisons above
remain separate correctness evidence.
