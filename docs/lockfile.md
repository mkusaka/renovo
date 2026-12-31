# npm lockfile admission

`lockfile::validate_npm` checks an offline worker's proposed npm lockfile independently from the code that produced it. A trusted caller must first reconstruct the edited manifest from the authorized plan, bind the original files to the current SCM revision and supply authenticated release records for **exactly** the planned upgrades. Never derive trusted package URLs or integrity values from the candidate lockfile.

The accepted subset is npm lockfile v3 with an existing root, exact direct dependencies or development dependencies, and simple leaf upgrades. Each changed package must have an existing version, resolved URL and integrity entry. The approved release must be a strict semver upgrade, with a canonical HTTPS URL and SHA-512 integrity value. The validator rebuilds the expected JSON trees, changing only direct version declarations and the selected leaf nodes' version, resolved and integrity fields. It compares both complete trees. Object ordering and whitespace are immaterial. Duplicate keys, non-integer numbers, additional or missing graph entries, unrelated package updates and other metadata edits fail closed.

Each input is limited to 8 MiB. Workspaces, overrides, direct peer or optional dependencies, range upgrades, packages with dependency edges or lifecycle metadata, and graph reshaping need separate validation. The caller must establish that the new releases are leaves without install scripts. This check compares release metadata only. It does not download or hash tarballs, establish provenance, run a resolver, enforce file modes, or authorize publication. Other lockfile formats remain outside this validator.

## Supervisor JSON entry point

`validate_request` accepts a JSON object with a relative `file` ending in package.json, three UTF-8 strings (`original_manifest`, `original_lock`, `candidate_lock`), and an array called `trusted`. Each approved release has exactly four string fields named `package`, `version`, `resolved` and `integrity`. The input is limited to 32 MiB and 1 to 256 release records. Each approved package must match one extracted dependency. Renovo reconstructs the target through the same manifest editor used to prepare updates. The worker cannot specify an edited manifest. Only the candidate lock should come from the worker. The supervisor supplies every other field and verifies the repository revision separately.

Successful output contains the schema version, a verified flag and the number of approved upgrades. It does not grant authority to write files or create a commit. See [the end-to-end fixture](../tests/npm_lockfile.rs).

## Cargo lockfile admission

`lockfile::cargo::validate_request` accepts the supervisor envelope above with
a relative `Cargo.toml` path and trusted records containing only `package`,
`version` and `checksum` (64 lowercase hexadecimal digits). The same size
limits apply. The supervisor must independently obtain authenticated crates.io
checksums, verify that each new release is a leaf under the selected features,
and bind both input files to the same approved revision. The worker contributes
only `candidate_lock`. See [the grouped fixture](../tests/cargo_lockfile.rs).

The supported project has a single package and a flat graph. Only the
`package` and `dependencies` tables are supported. Every dependency must
use a simple stable version string such as `"1.2.3"` or `"=1.2.3"`. The
original locked version must match its literal numeric portion even when
Cargo's implicit caret semantics would permit a later release. Each lock
entry must be a unique, direct crates.io leaf in a version 4 lockfile.

Renovo reconstructs the manifest from the trusted plan, permits only strict
upgrades, and replaces the corresponding version and checksum string contents
in the original lock. Any other byte change, including reformatting or
dependency reordering, fails validation. Workspaces, aliases, path overrides,
transitive edges and alternate registries require separate support. This
check does not run Cargo, authenticate the registry, inspect crate archives,
or prove that the updated manifest resolves under a particular toolchain.

## Read-only Bundler graph inspection

`verify-bundler-graph` accepts a JSON object with `schema` set to 1,
`manifest` containing Gemfile text and `lock` containing Gemfile.lock text.
It returns schema 1 and only five counts. These cover direct requirements,
unversioned declarations, platform exclusions without a spec, selected
specs and transitive edges (including requirements on Bundler itself).
No gems are installed, no Ruby is evaluated and the result grants no edit
or publication authority.

The reader accepts one RubyGems.org source and a single GEM section
with PLATFORMS, DEPENDENCIES and BUNDLED WITH. A literal Ruby release
and RUBY VERSION must either agree or both be absent. This follows
[Bundler's runtime selection](https://ruby-doc.org/3.4.1/stdlibs/bundler/Bundler/Definition.html#method-i-locked_ruby_version)
and [lock section ordering](https://ruby-doc.org/3.4.1/stdlibs/bundler/Bundler/LockfileGenerator.html#method-i-generate-21).
It checks both direct and transitive constraints against
three-part numeric selections. Up to two bounds may use `=`, `!=`, `>`, `>=`,
`<`, `<=` or `~>` with one to three numeric components. The reader
normalizes a plain numeric Gemfile requirement such as `5.2.6` to `= 5.2.6`
and a compact operator such as `~>1.4` to `~> 1.4`. This follows
[RubyGems requirement parsing](https://docs.ruby-lang.org/en/master/Gem/Requirement.html).
Direct bounds must match the canonical lock text in order, including
the original number of components. All specs must be reachable. This checks
the supplied selections without solving the graph, authenticating archives
or proving the lock lists every edge published by the registry.

The supported layouts include the pinned Rails control's literal groups,
require option, default GitHub shorthand and two explicit platform lists.
A Windows/JRuby-only declaration can lack a spec on the supported native
MRI platforms (`x86_64-linux` or `x86_64-darwin-19` alone). Portable
specs without platform conditions can also use `ruby` and Linux labels
for a single architecture (`x86_64` or `aarch64`), including a generic
Linux label and at most one libc suffix (`-gnu` or `-musl`). Duplicate
labels, mixed architectures, dynamic declarations, Git dependencies
and path sources are held.

For Bundler 2.6 through 4.x, a CHECKSUMS section may list portable
specs. Rows must match every selected gem and version exactly once
in sorted order. Installed gems may have no cached digest. Any supplied
SHA-256 must be 64 lowercase hexadecimal digits. This checks inventory
and syntax only. The write path still requires trusted archive hashes.
The artifact lane checks the offline installed Rake lock against an
inert equivalent Gemfile and rejects a stale pin.

Inputs use LF and
at most 4,096 bytes per line, 1 MiB per manifest, 8 MiB per lock and
16 MiB per JSON envelope. Limits are 4,096 direct declarations, 16,384
specs and 65,536 edges.

Run `scripts/public_ruby_lock.py CORPUS --binary BINARY` to compare the
native counts with the independent Python reader on the hash-pinned
public control. The subsequent manifest-only patch is a separate planning
test. The narrower write policy below remains unchanged.

The provisioned [artifact lane](sandbox.md) also runs
`bundler_graph_matches_offline_rubygems_requirements`. Eleven requirement
spellings and nine selected versions produce 99 native decisions. A fixed
Ruby probe in the offline Bundler image compares every canonical operator,
version and decision with `Gem::Requirement`. Its inputs are synthetic
numeric cases and booleans. It receives no Gemfile, repository or registry
access. The probe reports success or failure only.

## Bundler lockfile admission

`lockfile::bundler::validate_request` uses the same envelope, input limits
and trusted fields as Cargo. Supply a relative `Gemfile` path and the
authenticated SHA-256 of each approved RubyGems archive as 64 lowercase hex
digits in `checksum`. The supervisor must verify release provenance and
leaf status independently of the worker.

This validator reads a restricted Gemfile as text. It accepts a single
`source 'https://rubygems.org'` line followed by exact pins like
`gem 'demo', '1.0.0'`. Double quotes, blank lines and comment lines are
allowed. Version strings must be stable three-part numbers. Ruby evaluation,
gemspecs, alternate sources and dynamic declarations are outside scope.

The original Gemfile.lock must contain a single flat GEM section with sorted
names, the ruby platform, exact direct dependencies, SHA-256 checksums for
every gem, and a BUNDLED WITH trailer in the accepted interval from 2.6.0
through 4.x. The validator requires the canonical LF layout in
[the synthetic fixture](../tests/bundler_lockfile.rs). It reconstructs the
entire expected lock and compares bytes. Only approved version changes in
specs, dependencies and checksums, and their new digests, can differ. The
Bundler version, platform, registry and every unrelated pin must stay intact.
No gem is downloaded, executed or installed by this check.

## Atomic group validation

`lockfile::batch::paths(group)` returns the sorted, deduplicated sibling
locks required for every planned manifest. This API accepts only npm, Cargo
and Bundler. It requires an existing package-lock.json, Cargo.lock or
Gemfile.lock in the manifest's directory. It cannot infer workspace roots.
A group with any unsupported manager or missing lock is rejected in full.

1. Capture all manifests and required locks together from one immutable SCM
   revision. The supervisor authenticates the plan and obtains release
   evidence independently of the job. Keep revision and snapshot paired.
2. Verify the manifest patch using `publish::validate`. Supply the same group
   and snapshot to `lockfile::batch::validate`, followed by the candidate
   lock map, trusted release slice, verified patch and observed revision.
3. Consume the returned `VerifiedLocks` as a unit. Its `manifests()` and
   `files()` borrow exactly the patch and candidate lock map that passed the
   checks. Recheck the base revision at publication time.

A batch release adds `manager` and `file` to each ecosystem's trusted
record. The file identifies the manifest. Use the concrete version without
a range operator, including for Cargo pins like `=1.2.3`. For example,
a synthetic approved Cargo upgrade is represented as follows.

```json
{
  "manager": "cargo",
  "file": "backend/Cargo.toml",
  "package": "example",
  "version": "1.2.3",
  "checksum": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
}
```

The batch checks exact candidate path coverage, reconstructs the planned
manifest bytes against the snapshot and consumes one authorization per
manager, manifest, package and target version. It passes each partition
through the individual validator described above. If any partition fails,
no evidence is returned. The supervisor alone supplies the release records,
snapshot, revision and group. The worker supplies only the candidate lock
bytes for its assigned job. See [the mixed group tests](../tests/lockfile_batch.rs).

## Public release records

The trusted supervisor can run `renovo receipt` once per reviewed update.
Supply only a public package identity. The command discloses the package
and version to the public registry. Never run it on a private dependency.
A minimal input follows.

```json
{"manager":"npm","file":"web/package.json","package":"picocolors","version":"1.1.1"}
```

The command accepts a stable three-part version and a matching manifest
name. It constructs the version endpoint for npm, crates.io or RubyGems
itself. No proxy environment, bearer, URL or redirect is accepted. It
checks the response identity and returns one record for the supervisor's
trusted list. npm requires the canonical HTTPS archive and SHA-512
integrity, excludes declared installation hooks and nonempty dependency
lists. Cargo requires the registry checksum and an explicit non-yanked
version. RubyGems requires a SHA-256 digest, the ruby platform and an
empty runtime dependency list.

The record authenticates the registry's assertion over TLS. It cannot
establish publisher identity, archive contents, Cargo dependency closure,
absence of implicit lifecycle behavior or authorization to make an edit.
The supervisor must check those conditions independently and discard
records on plan or revision changes. The resolver cannot supply records.

## Native npm path

`renovo branch-npm GROUP BASE_SHA` consumes the same snapshot and trusted
records as `branch-locked`. Omit candidates and runtime. The native editor
locates borrowed JSON strings in the committed v3 lock, replaces only the
root declaration, node version, resolved URL and integrity, and preserves
the remaining bytes. Escaped values that cannot be borrowed are rejected.
The normal batch check reconstructs the expected object independently
before the create-only Git transaction. A mixed manager batch is rejected.
No npm process, lifecycle hook, cache, registry or container is used in
this command. Call it only for approved direct leaf records. A receipt
alone cannot establish whether the graph is safe for this optimization.

## Shared npm fixture provenance

The [before](../fixtures/npm-workspace/before) and
[after](../fixtures/npm-workspace/after) snapshots came from npm 11.21.3
with Node.js 24.24.0. A private synthetic root declares two private members,
`web` and `api`. Both pin the same public leaf, `picocolors`. The first run
started without a lock. The second retained that lock and changed both member
declarations from 1.1.0 to 1.1.1. Both runs used a disposable project and
home directory with the following command at the project root.

```sh
npm install --package-lock-only --ignore-scripts --no-audit --no-fund \
  --registry=https://registry.npmjs.org
```

Only the two member manifests and five values in the v3 root lock change.
The two declarations under `packages.web` and `packages.api` advance together.
The shared `node_modules/picocolors` version, integrity and archive URL agree
with the [public release record](../fixtures/npm/release.json). A supervisor
must bind a separate record to each manifest path. The root manifest and
both workspace links stay unchanged. This capture covers a single hoisted
leaf with no transitive dependencies.

## Reviewing a shared npm lock

Use `lockfile::shared::validate` only for a deliberately reviewed workspace.
Independent lock checks continue to reject shared roots. The supervisor
supplies a `Review` with a base revision, a repository-relative root
`package.json` path, the complete set of member manifest paths excluding
the root, and a snapshot containing exactly those manifests and one adjacent
root `package-lock.json`. The candidate map holds only that lock. Snapshot
size is limited to 32 MiB and each parsed JSON document to 8 MiB.

The private root must list 1–128 literal workspace directories in an array
or a `workspaces` object with only a `packages` array. For instance,
`"workspaces": {"packages": ["web", "api"]}` is supported. The original
manifest and both locks must preserve the same shape, paths and order.
Additional workspace options such as `nohoist` remain unsupported.
Directory components start with a lowercase ASCII letter or digit, may
also contain dots, underscores and hyphens, and cannot end in a dot.
Globs, overlapping members, nested workspaces and `node_modules` paths fail
validation. Each manifest requires a unique package name and stable version.
The v3 lock must match all members, their links and their exact direct
dependencies. Registry packages must be hoisted leaves. Scripts, overrides,
peer dependencies, transitive registry dependencies and additional nodes
are rejected.

The private root or a member can list another member under `dependencies`
or `devDependencies` with that member's exact, stable version or a caret
whose full lower bound equals that version. For a member at `0.1.1`,
`^0.1.1` is eligible and `^0.1.0` remains on hold. Each version component must fit
a JavaScript safe integer. The validator checks names, versions and lock
links for every declared member and matches each to its own manifest.
Local edges must remain unchanged. They take no registry receipts and
cannot appear in the update group. Members can share a local dependency
or form acyclic chains across production and development roles. One
128-bit mask per member records local edges. The verifier repeatedly
removes members with no unresolved local dependency. Any remaining
member indicates a cycle, including a self-link. The root can point
to any member. The same edge cannot appear under both roles
or switch roles during a transaction. Dependencies on the root, other ranges,
path specifications and redirects remain unsupported.

An offline npm 11.21.3 replay added `"dependencies": {"api": "0.1.0"}` to
the root in both captured projects. Running `npm install --offline
--package-lock-only --ignore-scripts --no-audit --no-fund` with an empty
cache added the same declaration to the root lock record and preserved
every other parsed value. The archive-backed rehearsal checks this pair
with both independent leaf receipts, then changes the candidate link to
point to `web` and requires rejection. This linked variant uses a
synthetic revision for in-memory verification only. A second offline
replay also added `web` at `0.1.0` to `api`'s production dependencies.
Both npm-generated locks kept their links and changed only the two
declarations relative to the original fixtures. The rehearsal accepts
the unchanged sibling edge and rejects a candidate that advances it.
For this second variant the archive-backed rehearsal also creates
separate disposable SHA-1 and SHA-256 repositories. A missing receipt
for either consumer or a whitespace-only difference between the
submitted member manifest and the base blob must leave all refs intact.
A complete review must produce one commit containing only the two
member edits and one lock edit. The rehearsal checks its parent, every
blob, the unchanged checkout and index, the stage report and retry.
It never pushes the candidate.

Repeating both offline snapshots with either or both local declarations
under `devDependencies` preserved the link records and the production
classification of `picocolors` in all six cases. The archive-backed
rehearsal also publishes the two development links to disposable local
branches and rejects a candidate that moves the sibling declaration
to `dependencies` without changing its version.

Run `python3 -B scripts/npm_workspace_oracle.py --check-links` with a
trusted npm installation. The fixture adds `ui` between `api` and `web`.
The root depends on `api`, `api` declares `ui` for development and `ui`
depends on `web`. Starting with each original two-member lock, npm
11.21.3 generated the expected three-member lock under both default
selection and `--omit=dev` for both the array and the packages object.
A third variant uses an array and three unmodified `^0.1.0` local links.
All twelve runs use empty caches, offline
mode, lockfile-only output and disabled scripts. Each run retains
its captured registry version. An empty cache cannot resolve a new
registry version from the older lock. The archive-backed rehearsal
separately checks the approved registry change while keeping all
intermediate bytes fixed, including the unedited `ui` manifest.

### Public layout checks

The [five npm snapshots](../fixtures/public-npm-graph.json) cover four
repositories including the pre-rename control for currdir-mcp-server.
Their v3 locks contain no `npm:` dependency aliases and no workspace links.
Two holds have a scoped manifest name but an unscoped root in the lock,
both in the top-level name and the empty package record. The stale
currdir-mcp-server and mcp-notify-server locks have 164 and 267 non-root
records respectively. No automatic identity repair is part of an update.

For a separate layout sample, the [npm CLI 11.21.3 lock](https://github.com/npm/cli/blob/ae0528e68635c6bb921f851e9e6700e583f217a6/package-lock.json)
contains 1,168 non-root records and 16 workspace links. Counting only
production and development declarations on the root and member records,
15 root dependencies and 12 member dependencies name linked members.
All 27 use a caret, and 26 lower bounds match the member version exactly.
The remaining edge declares `^9.1.2` for Arborist at `9.9.4`. Arborist
and the mock registry also form a development cycle. That graph, with
its wildcard membership and transitive packages, is still unsupported.

The [setup-node lock](https://github.com/actions/setup-node/blob/8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce/package-lock.json)
has seven `npm:` alias declarations. Three point to packages also installed
under their ordinary names at the root. For example, `string-width-cjs`
resolves to `string-width` 4.2.3 alongside 5.1.2. Treating those paths as
one registry leaf would lose version information. The inspection of
published lock documents grants no approval to modify them.

The [dense graph test](../tests/shared_workspace.rs) covers 128 members,
8,128 distinct links and rejection of a back edge. The adjacency masks
occupy 2,048 bytes at the member limit. One unoptimized, isolated run
of the shared validator with fixed manifest edits took 470 ms on
the accepted dense graph. The entire test process peaked at 10,112 KiB.
These figures include neither package-manager execution nor full CLI
planning and serve only as a local observation.

The validator reconstructs the manifest edits at the reviewed revision.
For each changed leaf, every user including root and development users must
join the same group and supply a separate trusted record. The 1–256 updates
must agree per leaf on a higher stable version, canonical npm registry URL
and SHA-512 integrity. Only those declarations and the three release fields
may change. JSON comparison ignores whitespace and key order, while
duplicate keys fail even if their values agree.

The supervisor remains responsible for the completeness of the snapshot,
including checking for other controlling locks, and for verifying that
approved archives are direct leaves without install hooks. Validation
does not inspect files outside the snapshot, download archives or authorize
publication. Recheck the base revision at publication time.

At branch creation, `branch-workspace` checks every reviewed blob and
streams the base tree, including directory prefixes. It rejects a
tracked root `.npmrc`, competing locks and pnpm workspace markers at
the root or a reviewed member, and alternate spellings of reviewed
manifests or locks. The same check applies at the repository root for
`branch-npm-update`. Other project directories can retain their own
configuration and locks. The inventory limit is 8 MiB and each tracked
path is limited to 4,096 bytes.

Reviewed paths are lowercase ASCII. The check treats backslashes as
separators, trims trailing dots and spaces per component, and applies
Unicode uppercase then lowercase mappings to catch aliases such as
the Kelvin sign in `package-locK.json`. Unrelated non-ASCII names are
permitted. This comparison does not implement platform-specific Unicode
normalization or short filenames. Publication uses Git objects directly
without checking out the proposed tree.

Run `cargo nextest run --test shared_workspace` for positive and negative
checks against the captured workspace, including a nested project root.

## Checking archive bytes before a local branch

For independent npm locks, `renovo branch-npm-verified GROUP BASE_SHA`
uses the same `snapshot` and `trusted` fields as `branch-npm`. It requires
an additional top-level `archives` array. The original `branch-npm`
command retains its receipt-only behavior and rejects an archive array.
Supervisors that require integrity verification must select the verified
command themselves and fail if it fails.

`verify-workspace` and `branch-workspace` require the same archive array
alongside the reviewed workspace transaction. The CLI restricts these
commands to a repository-root workspace with at most 64 members.
The transaction is a JSON object limited to 16 MiB. The decoder checks
the two file maps for duplicate decoded paths before reading a second
value, including equivalent JSON escapes. The input inventory has at
most 66 entries and the candidate map contains only the root lock.
The group, each update, dependency, receipt and archive are objects
with named fields. Unknown fields and positional arrays are rejected.
Each list of updates, receipts or archives has at most 256 entries.
These limits apply before manifest reconstruction or Git access.

- Supply one object with `package` and `tgz_base64` for each unique updated
  package. Use standard padded base64 over the original compressed bytes,
  without spaces or line breaks. No local file paths or credentials are needed.
- Independently obtain a trusted npm release receipt for each updated
  manifest and package. All users of a package must agree on version,
  canonical public registry tarball URL and SHA-512 integrity.
- Allow up to 8 MiB compressed per archive and 12 MiB combined base64,
  subject to the 16 MiB overall CLI request limit. Split larger independent
  groups upstream. Never split consumers of the same shared leaf.

`lockfile::shared::verify_archives` checks the gzip signature and hashes
decoded blocks with SHA-512 using a 3 KiB scratch buffer. The input JSON
and encoded strings still count toward peak memory. Only the reviewed
manifests and lockfiles can enter the branch. A matching digest confirms
byte identity with the supplied receipt. It gives no assurance about the
trustworthiness of the receipt, tar structure, install hooks or package
behavior. The verifier never extracts archives or executes package code.

Run `cargo nextest run --test shared_archives` to exercise malformed
encodings, tampering, receipt agreement, block boundaries and branch creation
in a temporary repository with a synthetic npm tarball.

## Paired Homebrew Formula updates

The opt-in Rust API `lockfile::homebrew::extract(file, source)` returns a
`homebrew` dependency with the `github-releases` datasource, an
`owner/repo` name and an unprefixed stable version. The ordinary provider
and its version-only edit route stay closed.

Use `lockfile::homebrew::edit(source, update, &approval, archive)` in a
trusted supervisor. Supply the exact reviewed Formula path, current URL
and checksum, target URL and independently approved target checksum in
`Approval`. Supply the compressed archive bytes separately. The editor
checks the source against the plan, requires a strictly higher stable
version and the same GitHub repository and URL pattern, and compares
SHA-256 over the original bytes with the approved lowercase hex digest.
It replaces only the URL and checksum spans, preserving line endings.

The two accepted URL patterns for a sample `Formula/widget.rb` are

- `https://github.com/org/widget/archive/refs/tags/v1.2.3.tar.gz`
- `https://github.com/org/widget/releases/download/v1.2.3/widget-1.2.3.tar.gz`

The complete source must fit in 16 KiB. It must contain one matching
Formula class such as `class Widget < Formula`, optional literal description
and matching GitHub homepage, then adjacent double-quoted `url` and `sha256`
lines. A literal license and a single matching `bin.install` method are
optional. Only simple lowercase alphanumeric repository names starting
with a letter are supported. Blocks for bottles, alternate mirrors,
resources, explicit versions, interpolation and additional Ruby statements
are outside the grammar.

The input archive must have a gzip signature and fit in 64 MiB. This
operation neither evaluates Ruby nor fetches, extracts, installs or
publishes a release. The caller must verify the digest's provenance,
archive suitability and base revision separately. The synthetic archive
and rejection cases run with `cargo nextest run --test homebrew_archive`.

### Private supervisor transaction

`renovo verify-homebrew GROUP BASE_SHA` reads one private JSON request from
stdin. It returns a proposal map containing only the Formula path and
reconstructed text. The equivalent Rust API is
`publish::homebrew_proposal(input, name, base)`. No repository access is
needed for this step. Keep the proposal private if its source is private.

`renovo branch-homebrew GROUP BASE_SHA` takes the same input, repeats the
checks and creates one local branch in the trusted Git repository.
`publish::branch_homebrew` delegates to the create-only publisher, which
compares the supplied source with the committed regular blob, checks HEAD
again during the ref transaction and preserves the index and working tree.
Replaying the same request while HEAD remains at the approved base reuses
the existing matching branch. No push, checkout or PR creation occurs.

| JSON field | Trusted supervisor input |
| --- | --- |
| `revision` | Exact nonzero 40- or 64-character lowercase hexadecimal base commit supplied on the command line |
| `group` | Matching group name with exactly one update, using the dependency returned by `homebrew::extract` and bare stable `next` |
| `source` | Complete original Formula text with original line endings |
| `manifest_sha256` | Independently approved lowercase SHA-256 of the original UTF-8 bytes |
| `approval` | Exact `file`, `current_url`, `current_sha256`, `next_url` and `next_sha256` |
| `archive_base64` | Raw gzip archive encoded with standard padded base64 and no whitespace |

The single-archive and four-platform commands require named JSON objects
for the envelope, group, update, dependency and every approval. Positional
records, unknown fields and duplicate decoded keys are refused. Both
commands retain exactly one update and borrow encoded archives from
the input until verification.

Keep the full request within 16 MiB and the decoded archive within 8 MiB.
The envelope is a trusted input. The CLI checks consistency and byte
identity but does not authenticate the submitter. Never delegate the
choice of expected digests or revision to the archive supplier or the
repository. Pass neither credentials nor local archive paths.
The [integration test](../tests/homebrew_archive.rs) builds a complete
synthetic request and exercises stale source and revision rejection.

## Require byte evidence for a mixed group

Use `branch-verified GROUP BASE_SHA` with the `branch-locked` envelope plus
a required `payloads` array. Each element contains the manager, file,
package and version from one trusted receipt and a `data_base64` string
containing the full original package bytes. Use standard padded base64.
The supervisor must independently authorize the receipts and their scope.
Do not give this envelope to a resolver.

The normal branch and candidate checks apply first. Every receipt then
requires its own matching payload, including identical package names under
different files or managers. npm uses SHA-512 SRI over the gzip bytes,
Cargo and Bundler use SHA-256 over the downloaded package. The 16 MiB
message can contain up to 12 MiB of encoded evidence with an 8 MiB decoded
limit per package. Any mismatch holds the whole group. A digest does not
establish contents, safety or origin. The command neither unpacks nor
runs a package. It never falls back to a mode without byte evidence.

Run `cargo nextest run --test verified_group` to exercise the
[mixed transaction](../tests/verified_group.rs) in a disposable Git
repository. All three managers use the package name `demo` and the same
target version. The fixture deliberately orders receipts and payloads
differently. It checks every byte of the six published files, retries the
same transaction and verifies that invalid evidence leaves all ref names
and object IDs unchanged.

A second replay uses both Git SHA-1 and SHA-256 repositories. It checks
one plan with three separate manager jobs and compares the manifest patch
before supplying the independently keyed receipts and artifacts. Omitting
or leaving any one of the three locks stale must prevent the commit.
After `stage-check` confirms all six changes, `withdraw-local` moves the
candidate to the recovery namespace. Repeating the publication cannot
recreate the withdrawn branch. A mismatched tree blocks restoration.
`restore-local` returns the original commit and a retry reuses it. The
operator's staged and unstaged edits survive all transitions.

The npm and Cargo samples are small synthetic compressed archives. The Bundler sample is opaque synthetic data. These
tests exercise digest binding without claiming the packages are installable
or the receipts were retrieved from live registries.

## Four-platform Homebrew formula transactions

`verify-homebrew-platforms GROUP BASE_SHA` accepts a trusted supervisor
transaction on stdin. `branch-homebrew-platforms GROUP BASE_SHA` verifies
the same data and creates an idempotent local branch after confirming the
commit and original bytes. There is no automatic approval, registry lookup,
archive extraction or Ruby execution.

The JSON envelope provides `revision`, a `group` with a matching name and
one update, the complete original `source`, its lowercase `manifest_sha256`,
four `approvals` and four `archive_base64` strings. Each approval binds
`file`, `current_url`, `current_sha256`, `next_url` and `next_sha256`.
Both arrays are ordered by darwin_arm64, darwin_amd64, linux_arm64,
linux_amd64. The controller must obtain digests independently of the
archive supplier and bind them to the reviewed repository and revision.

The four-archive input limit is 44 MiB including Base64. Each compressed
archive is limited to 8 MiB and the formula to 16 KiB. Peak memory also
includes the decoded archive bytes during verification. A mismatch rejects
the entire change. Changing the version and eight URL and checksum fields
together prevents partial platform updates. See the [synthetic
transactions](../tests/homebrew_platforms.rs) for the supported grammar.

## Read-only Yarn Classic graph

`renovo verify-yarn-graph` accepts one JSON object on stdin with `schema`
equal to 1, `manifest` containing the original package.json as a string, and
`lock` containing the original yarn.lock as a string. It returns aggregate
counts. The command does not run Yarn, invoke project scripts, access the
network, edit the lockfile or authorize publication.

The [shared graph reader](../src/lockfile/graph.rs) handles inspection,
policy previews, candidate comparisons and checks against committed files.
It reads one named JSON object from a bounded stream. The 16 MiB limit
includes escaped input and trailing whitespace. Positional arrays, duplicate
decoded fields, unknown fields and extra documents are rejected. Each
manager's limits on the decoded documents still apply.

A local Linux decoder experiment used an isolated Ohm Rust binary linked
with mold. Each process read the same synthetic candidate from stdin with
four 3 MiB unescaped ASCII document fields and an empty policy object
encoded as a string. Peak resident memory (VmHWM) was 25,900 KiB with the
previous whole-input buffer and 16,680 KiB with the incremental reader.
These single runs measure envelope decoding only. Escapes, the largest
individual string, graph processing and concurrent jobs affect actual use.

The [reader](../src/lockfile/yarn.rs) supports one root with disjoint
dependencies and devDependencies. Wildcard peer dependencies must also
appear under devDependencies. The reader accepts only a limited set of
other manifest keys and does not interpret their values. It rejects
workspaces, overrides, optional dependencies, aliases and Berry lockfiles.
Supported selectors are an exact stable three-component version, a caret
or tilde followed by a full stable version, a single major number or `*`.
The lock must follow Classic v1 block order with an optional dependencies
section. Scoped selectors and scoped child names require double quotes.

Validation follows every selector from the root and checks that all
reachable versions satisfy their ranges. Multiple selectors can share a
record. A visited set bounds cycles. Duplicate selectors, duplicate
package/version records, ambiguous edges, absent targets and unused
selectors all fail. The limit is 4,096 roots, 16,384 records, 65,536
selectors and 65,536 dependency edges. The envelope is limited to 16 MiB,
the manifest to 1 MiB and the lock to 8 MiB. See the
[cycle and rejection tests](../tests/yarn_graph.rs).

Each recorded URL must use the exact HTTPS Yarn registry path for its
package and version with a lowercase 40-hex fragment. The integrity field
must decode to 64 bytes for SHA-512 or 20 bytes for legacy SHA-1. The latter
must agree with the URL fragment and is reported separately. This measures
internal consistency only. The graph cannot establish tarball authenticity
or detect omitted edges without independent package metadata.

Run `python3 -B scripts/public_yarn_graph.py SNAPSHOTS --binary target/release/renovo`
with the [pinned public inputs](public-replay.md). The eslint-plugin-with-tsc-error
snapshot yielded 14 direct selectors and three wildcard peers. All 239
selectors and 206 records were reachable across 272 dependency edges. The
lock contained 178 SHA-512 fields and 28 legacy SHA-1 fields.

## Highest existing Yarn Classic version preview

`renovo preview-yarn-dedupe-highest` is a separate, read-only projection
for a single reviewed Classic v1 project. It cannot run a package
manager, resolve a new version, create a branch, or authorize publication.
It requires the same `schema: 1`, `manifest` and `lock` fields as the
general graph inspection plus a complete `trusted` array. There is exactly
one supervisor receipt per original (package, version) record, with
`package`, `version`, `resolved`, `integrity`, the complete
`dependencies` map (empty when absent), `peer_free: true`,
`optional_free: true`, `script_free: true` and the compressed archive's
`tgz_base64`. All receipt metadata must match the reviewed record; the
Rust verifier checks SHA-512 of the archive bytes in bounded blocks.
The URL fragment is a checked locator field, not a second independently
computed archive digest in this mode. A digest identifies the approved
bytes; the supervisor must independently verify the actual package
metadata, registry authority and complete repository inputs. The command
neither unpacks nor executes packages.

This stricter preview accepts at most 256 existing records, 4,096
selectors and 4,096 dependency edges. Its manifest and lock are limited
to 256 KiB and 1 MiB respectively, with a 16 MiB input envelope, 8 MiB
per compressed archive and 12 MiB aggregate encoded archive budget.
It requires canonical LF Classic v1 blocks and the exact generated
header, bounded stable version components, the already supported
literal selectors, a complete acyclic graph, exact Yarn registry
locators and SHA-512 evidence. Root scripts, peer or optional
dependencies, workspaces, overrides, legacy hashes, missing metadata,
unknown selectors and unreviewed authority mixtures are held.

For each selector, the only possible destination is the highest
compatible existing record of the same package. If that candidate
has different dependency edges, the entire projection is held rather
than choosing a lower record or trying to resolve an altered graph.
An exact selector never moves. A record disappears only if all of its
selectors move; each surviving record retains its original literal
body. The complete descriptor graph is checked again, its dependency
edge union must be unchanged, and the original manifest is returned
byte for byte. The output is `schema`, `moved_selectors`,
`removed_records`, `manifest` and `lock`. Applying the same read-only
projection to that result with the exact remaining reviewed records
must produce zero moves.

The pinned Renovate implementation delegates Yarn v1
`yarnDedupeHighest` to an unversioned `npx yarn-deduplicate --strategy
highest` followed by `yarn install`. Neither that CLI nor an exact
version of it is in the fixed reference's dependency inventory.
The original `scripts/yarn_dedupe_oracle.py` consequently uses only the fixed
reference's `@yarnpkg/parsers` 3.1.0 and `semver` 7.8.6 to independently
check five manually specified synthetic projections and two conservative
holds. It independently checks selector targets and original record
bodies, and checks the native preview bytes, repeat projection, graph
inspection and an ordinary empty-availability replan when a binary is
supplied. The inert archives are deterministic. No npm command,
external package, live project or installation is involved.

```sh
python3 -B scripts/yarn_dedupe_oracle.py PREPARED_PINNED_RENOVATE \
  --binary target/release/renovo
```

This establishes only a restricted highest-existing-version proposal.
The separate [fixed standalone yarn-deduplicate 6.0.2 CLI comparison](yarn-deduplicate-tool-reference.md)
now independently observes the same five admitted fixtures with exact
lock bytes, selector semantics and repeat idempotence, and distinguishes
the two wider tool-accepted cases which the native preview deliberately
holds. Upstream still uses an unversioned external command; neither
comparison proves complete yarn-deduplicate or Yarn install behavior,
and this does not enable the policy option in unattended operation.

The third [fixed Yarn Classic frozen comparison and reviewed local boundary](yarn-classic-frozen-reference.md)
independently evaluates cold offline original and deduped synthetic graphs.
A separate sealed local-only command family can consume exact supervisor
review evidence and the committed closed standalone root, with generic
lock-only stage/restore held. The read-only preview, policy planner and
generic paired Yarn paths do not gain publication authority.

### Highest-existing-version verification record

At coexisting native code revision `0dbdee6`, official stable Rust
1.101.0 and mold passed 24/24 focused Yarn Nextest cases, including
existing graph, leaf and development-pin tests, with no skips.
Focused Clippy passed with warnings denied; both Python fixture tests
passed. The pinned reference parser and semver independently agreed
on all five highest-existing-version expected outputs. The new native
CLI matched those five complete outputs byte for byte, repeated all
five with zero moves, and kept five ordinary empty-availability replans
empty. The changed-edge and general-graph cycle cases were both held.
An additional set of controls verifies missing, duplicated, false or
mismatched archive and metadata receipts, different authority and
unsupported root script and peer fields. The fixed debug executable
was SHA-256
`4c66d74b99cd47fd3c53f84dd1d492138938b3d74276e8c2f3d5228e07109849`.
No Yarn or yarn-deduplicate process was run.

## Read-only Bun text lock graph

`renovo verify-bun-graph` accepts the same [schema 1 envelope](../src/lockfile/graph.rs)
as `verify-yarn-graph`. Pass the original package.json and bun.lock texts in
`manifest` and `lock`. It reports counts only. The envelope, manifest and
lock limits are 16, 1 and 8 MiB respectively. The
[reader](../src/lockfile/bun.rs) accepts strict JSON with trailing commas
in the lock. It rejects duplicate keys, comments, binary bun.lockb, multiple
workspaces and unrecognized package metadata.

The supported snapshot has lockfileVersion 2, configVersion 1 and one
root workspace whose name, dependency maps, peer declarations and optional
peer set agree with the manifest. Root peers must be wildcard declarations
also present in development dependencies. Root imports are capped at 4,096.
Each package record must contain its npm identity and stable version, an
empty registry override, a supported metadata object and a SHA-512 field
decoding to exactly 64 bytes.

- The reader checks up to 16,384 records and 65,536 dependency declarations.
  A nested package shadows the outer resolution. Each enclosing scope must
  exist. Peer resolution starts at the parent scope. Missing optional peers
  are counted separately. Every declared optional package must still have a
  record, independent of the current OS and CPU.
- Supported selectors include stable triples, major-only selectors, caret
  and tilde forms, wildcards and a limited set of numeric lower and upper
  bounds and alternatives. The [tests](../tests/bun_graph.rs) cover scoped
  names, cycles, a conflicting nested resolution, missing packages, malformed
  metadata and unsupported syntax.
- This verifies internal consistency. It does not reproduce Bun's installer,
  validate platform eligibility, infer a trusted registry from an empty
  field or authenticate tarballs. The command counts recorded install-script
  flags without reading or executing package code. It grants no edit or
  publication permission.

Stage the two files from each public `mkusaka` revision in
[the Bun inventory](../fixtures/public-bun-graphs.json) under
`SNAPSHOTS/PROJECT/`. Run `python3 -B scripts/public_bun_graph.py SNAPSHOTS --binary target/release/renovo`.
The harness checks both source hashes and every reported count.

| Project | Direct | Reachable records | Nested | Required edges | Optional edges | Peer declarations | Missing optional peers | Install flags |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| gain | 2 | 41 | 0 | 1 | 38 | 4 | 4 | 0 |
| pi-aim | 5 | 142 | 5 | 260 | 19 | 16 | 10 | 1 |
| pi-lazy-agents | 3 | 141 | 7 | 255 | 19 | 14 | 10 | 2 |

Peer counts in this table cover the package records. The two Pi projects
also declare three and one wildcard peers, respectively, in their roots.

## Yarn Classic leaf transactions

`verify-yarn GROUP BASE_SHA` reconstructs the exact replacement package.json
and yarn.lock texts from a supervisor review on stdin. `branch-yarn GROUP BASE_SHA`
also checks the original blobs and root layout at that immutable revision
and creates one local branch. Neither command runs Yarn or installs packages.

The JSON envelope contains `revision`, `group`, `files` and `trusted`. Supply
the complete npm group for the named revision. The only file keys are
`package.json` and `yarn.lock`. Each entry of `trusted` contains a package
name in `package` and two evidence objects in `old` and `new`. Both objects
require `version`, `resolved`, `integrity`, `script_free_leaf: true` and
`tgz_base64`. See the [synthetic archive pairs](../tests/support/yarn_archives.json)
and [transaction tests](../tests/yarn_leaf.rs). Both Yarn and Bun decode
the review directly into typed records. The envelope, group, updates,
dependencies, archive pairs and each side of a pair require named fields.
Positional arrays, unknown fields, duplicate decoded keys and more than
two files or 256 pairs fail before archive verification or branch creation.

The trusted supervisor independently authenticates both releases and
attests that they have no dependency edges or installation scripts. Renovo
checks the Yarn registry locator, compares the complete original record
with the old receipt and streams both gzip payloads through SHA-512. The
40-hex URL fragment comes from the supervisor. Renovo does not calculate
SHA-1, unpack the archives or independently verify their package manifests.
Never accept receipts assembled by the worker.

Only stable exact root pins with a single selector and no incoming or
outgoing edges can advance. Root scripts, peers, workspaces, other manager
modes and CRLF lockfiles are excluded. Both graphs must pass the structural
check above. All unrelated lock bytes are preserved. Branch creation also
rejects competing root lockfiles and manager configuration. The envelope
limit is 16 MiB, including at most 12 MiB of base64 archive text. Each decoded
archive is limited to 8 MiB. The manifest and lock limits are 256 KiB and
1 MiB respectively. A group covers 1–256 unique target packages. The public
Yarn replay above exercises structural verification only.

## Bun text lock leaf transactions

`verify-bun GROUP BASE_SHA` and `branch-bun GROUP BASE_SHA` accept the
[same paired review](#yarn-classic-leaf-transactions) and size limits with
`bun.lock` in place of yarn.lock. Each trusted update must use manager
`bun` and datasource `npm`. An npm manager approval cannot be reused.
Both archives require the canonical npm
public registry URL without a fragment. The supervisor must attest that
each package needs an empty metadata object, including no dependencies,
install scripts, platform restrictions or binaries. The verifier checks
both archive digests. It never unpacks packages or runs Bun.

Only single-root text v2 locks with config version 1 and canonical LF
rows qualify. Exact stable pins may advance together across dependencies
and devDependencies. Renovo compares both the workspace declaration and
the package tuple against the reviewed old version, anonymous default
origin, empty metadata and integrity. It preserves unrelated bytes,
reparses the result, checks the complete expected object and repeats the
graph audit. Any incoming normal, optional or peer edge, nested duplicate
of a target, root scripts or peers, or install script flags blocks the
transaction. The local branch command also checks the base revision,
original blobs and competing root configuration including bunfig.toml and
bun.lockb. See the [synthetic transactions](../tests/bun_leaf.rs).
Public graph checks do not establish release provenance or eligibility.

## Cargo v4 graph and non-leaf review

`verify-cargo-graph` accepts the [read-only envelope](../src/lockfile/cargo/graph/inspection.rs)
with schema 1, manifest and lock texts. It counts root dependencies, target,
optional and development declarations, reachable transitives and edges.
The input is limited to 16 MiB, the manifest to 1 MiB and the lock to
8 MiB. The graph supports 4,096 direct declarations, 16,384 packages and
65,536 edges. A single local package owns the lock. All other entries must
have a stable version, a lowercase SHA-256 field and the canonical crates.io
source. Multiple versions require version-qualified edges. Inspection
accepts a direct crate that also occurs at another transitive version
only if every local edge names the exact declared version. A missing
qualifier or a reference to the other installed version fails. A single
package with a split direct identity remains read-only. A virtual workspace
with this layout requires the complete `workspace_sha256` on every approval.
Only uniquely named direct packages with no incoming registry edges may
change. A selected split package is held because changing it would require
rewriting version-qualified incoming references. A name-only approval
cannot authorize these edits, and the lock editor only changes version
and checksum spans.
Unreachable records, ambiguous edges, self-references and alternate sources
fail. A reference to another locked version of the same crate remains a
distinct edge. The audit checks each array against the remaining edge count
before building adjacency. Approval checks reuse the exact original reference
order without copying the lock's edge array. The writer sorts the verified
literal spans, checks the final size against the 8 MiB lock limit and copies
the unchanged bytes once, even for a batch of different-length versions.

Supported declarations use unique package names and three-component
versions equal to the locked value, optionally prefixed by `=`. Root and
target-specific dependencies, build-dependencies and dev-dependencies may
use inline tables with features, optional and default-features. The two-file reader excludes workspaces, aliases, patches, path dependencies
and multiple declarations of one name. The inspection and transaction APIs also admit
explicit virtual workspace inputs under the conditions below.

`verify-cargo-update GROUP BASE_SHA` takes a trusted supervisor envelope on
stdin. Supply the reviewed `revision`, `group`, `files` containing the
root Cargo.toml and Cargo.lock, any required workspace member manifests,
and one independent `trusted` approval per target. The [tests](../tests/cargo_graph.rs) show the complete request.
Each approval names the package, version, previous checksum, approved new
checksum, ordered resolved_dependencies, yanked flag and crate_base64.
The supervisor must authenticate this information including the exact
resolved edges for all features and targets. Renovo verifies the digest of
the new gzip payload against the approval. It neither unpacks the crate nor
infers its dependency requirements from the archive. The envelope limit
is 16 MiB with up to 256 updates, 12 MiB total base64 data and 8 MiB per
decoded crate. The review accepts at most 66 distinct file keys and
requires named records throughout. The decoder bounds each list of resolved
dependencies and their combined count across approvals to 65,536 edges.
The independent graph audit still checks exact edge identity and order.

Targets must be direct dependencies with no incoming edge from another
registry package. Their outgoing edges must exactly match the approved
list. Only the manifest version literals and matching lock version and
checksum spans can change. The reconstructed graph must pass a second
audit. The verify command produces an in-memory proposal only. The existing
direct-leaf `verify-cargo` contract is unchanged.

Run `python3 -B scripts/cargo_graph_oracle.py SNAPSHOTS --binary target/debug/renovo`
on the [pinned public inputs](public-replay.md). Add `--root PINNED_SOURCE`
to compare manifest bytes with the pinned Renovate updater. The replay
checks remelt and lunox, then proposes two synthetic patch releases on
lunox. The optional and development declarations changed together, all
nine transitive packages and 15 edges were retained and the next plan was
empty. A disposable local Git repository also checks the committed bytes
and a repeat request. The test uses a synthetic snapshot identifier,
checksums and archives. It makes no claim that these versions exist or that Cargo
would resolve these dependencies identically.

## Cargo local branch and virtual workspaces

`branch-cargo-update GROUP BASE_SHA` accepts the same independently
reviewed evidence as `verify-cargo-update`. The root must be a trusted
repository at the reviewed revision. The publisher compares **all** input
blobs at HEAD, including unchanged members. It rejects additional Cargo
manifests, additional Cargo locks and tracked .cargo configuration. The
tree inventory is streamed with limits of 8 MiB for the listing and
4,096 bytes per path. A private Git index creates a single local commit
without modifying HEAD, the checkout or the user's index. A retry returns
the same commit if the branch still matches the approved tree and parent.

### Separate standalone default-caret lock-only review

`verify-cargo-lock-only GROUP BASE_SHA` accepts the precise standalone v4
Cargo pair and returns only the modified `Cargo.lock` bytes. The actual
original `Cargo.toml` remains byte-identical. The selected dependency must
be a stable bare three-component literal (Cargo's default caret range),
the old lock must match that literal, and the strictly greater stable
target must satisfy the current range. Exact `=` pins cannot move. An
original edition-2021 package with exactly name, version, edition and a
normal scalar dependency table is admitted; workspace, source aliases,
target/features, overrides and unsupported package layouts hold. See the
[observed envelope](../tests/support/cargo_lock_only_caret_review.json).
Every selected old and target archive is bound by SHA-256 of supplied
bytes and the existing whole graph and unchanged-edge checks. A virtual
target manifest is solely an intermediate verification projection; its
bytes are never emitted or written. The archive prefix/hash checks do not
certify archive contents, registry authority, runtime invocation, or a
general Cargo solver.

`branch-cargo-lock-only GROUP BASE_SHA`,
`stage-check-cargo-lock-only GROUP BASE TREE COMMIT` and
`restore-cargo-lock-only GROUP BASE TREE COMMIT` take the same sealed
receipt. The complete committed standalone roster must be portable,
regular, bounded, and free of hidden nested Cargo projects, configuration,
toolchain and vendor controls, symlinks, submodules or path aliases.
The only changed tracked path must be `Cargo.lock`; both old manifest and
lock and both resulting blobs are rechecked at local publication and
recovery. Read-only typed stage inspection never authorizes remote
publication. Generic stage/recovery behavior is unchanged by this separate
typed route; broader authority policy is tracked independently.


For a virtual workspace, include Cargo.toml, Cargo.lock and every member's
Cargo.toml in `files`. Supply 1–64 non-overlapping relative member directories.
A literal member or a terminal one-level wildcard such as `apps/*` must
match at least one supplied member. Each member must match exactly once.
Recursive patterns, other glob syntax and nested members are
unsupported. Expansion uses only the submitted paths. Any wildcard requires
the full `workspace_sha256` on every approval, even for plain dependencies.
The local branch command checks each tracked directory under that prefix
against the approved members. It permits ordinary files directly in the
containing directory, and rejects matching symlinks and Git submodules.
An explicit `exclude = ["apps/docs"]` may name 1–64 distinct literal
directories directly under a wildcard parent. Exclusions cannot mask
supplied members. Approval binds the exact exclusion list in the root
manifest. Inspection alone cannot prove a directory exists. At branch
creation every excluded directory must contain tracked regular files,
with no symlinks, submodules, competing Cargo manifests, locks or
`.cargo` configuration. This is intentionally stricter than Cargo, which
also tolerates missing excluded directories and unrelated nested projects.
Untracked checkout files play no role in the reviewed commit.

An optional `default-members` array can select one or more distinct literal
directories from the expanded member list. Every approval must carry the
full `workspace_sha256`. Empty arrays, glob selectors, excluded directories
and path aliases in this array are held even when Cargo accepts them.
Defaults affect which packages a root command selects. Renovo continues
to inspect every member, including dependencies used only by packages
outside the default selection. Neither member ownership nor the set of
files bound to the approval is reduced.

The virtual root contains only
`[workspace]` with resolver 2 or 3, members, non-optional shared dependencies
and optional `[workspace.package]` defaults for version and edition. Every
member needs a unique package name and a stable version. A member may set
its own version or use `version.workspace = true` or
`version = { workspace = true }`. The same inheritance forms are accepted
for editions 2015, 2018, 2021 and 2024. The resolved member version must
match its local lock record. A shared dependency update never rewrites
the workspace package version.

An already selected member can explicitly confirm the virtual root using
`package.workspace`. The value must consist of exactly one `..` per
directory component, separated by single forward slashes. For example,
`apps/b/Cargo.toml` can specify `workspace = "../.."` under `[package]`.
Each approval must bind all workspace inputs. The verifier compares
components without opening any path from the manifest. The declaration
cannot add a member or redirect inheritance to another workspace.
Branch creation still requires a regular tracked member blob, even when
a symlink would have the same blob ID.

A member with no dependencies can participate when its only top-level
table is `[package]`. Every receipt must bind the complete workspace.
The member still requires a matching local lock record with zero outgoing
edges and cannot be the destination of a dependency. Every shared pin
must be consumed by at least one other member, even when the default
selection contains only the package without dependencies.

A virtual workspace can rename a registry dependency once, for example
`local_widget = { package = "widget", version = "1.0.0" }`. Members must
inherit `local_widget`. The lock, update group and authenticated approvals
must use `widget`. Each receipt must carry the full workspace digest even
when the lock bytes are identical to those of an unaliased dependency.
The verifier rejects duplicate registry targets, local names that collide
after replacing hyphens with underscores, aliases that shadow member names
or other declaration keys, and source overrides.

Normal, development and build dependencies use `workspace = true`.
Members may also declare inherited dependencies under up to
128 target tables. The reader accepts `cfg(unix)`, `cfg(windows)`, literal
`cfg(target_os = "linux")` or `cfg(target_arch = "wasm32")` forms and
three- to five-component target names such as `x86_64-unknown-linux-gnu`.
It checks target syntax only and includes edges from every platform
without invoking a compiler. Two plain inherited normal declarations
for the same dependency under `cfg(unix)` and `cfg(windows)` count as two
target declarations and one lock edge. Both must specify only
`workspace = true` and each approval must bind the entire workspace.
Unconditional declarations for the same key may share one edge
across any two or all three roles (normal, development and build).
Each receipt must bind all member manifests. Each declaration must
be plain with one exception. When the key appears only in normal and
development dependencies for that member, the development declaration
may also specify additive `features` under the validation rules below.
The development count includes each development declaration. The audit
rejects other repeated names, mixed conditional and unconditional roles
and any other per-declaration option on a shared edge. It also
rejects local package edges, nested workspaces, unreferenced shared
dependencies and arbitrary cfg expressions. The member limit is 256 KiB
per manifest, with at most 65,536 inherited declarations across the workspace.
One approved root declaration can serve several members. The lock must
represent the exact edge set of every member.

### Inspect a workspace before approving an update

Run `verify-cargo-graph` with an object containing exactly `schema` set to
1 and `files` set to the original virtual workspace file map. The following
example assumes a trusted, clean checkout at the reviewed revision, two
literal members and a trusted `renovo` executable on PATH. Collect all
members declared by the root. Supply only reviewed regular files.

```sh
set -o pipefail
python3 -IB - <<'PYTHON' | renovo verify-cargo-graph
import json
from pathlib import Path

names = ("Cargo.toml", "Cargo.lock", "apps/a/Cargo.toml", "apps/b/Cargo.toml")
try:
    files = {name: Path(name).read_bytes().decode("utf-8") for name in names}
except (OSError, UnicodeError):
    raise SystemExit("Unable to read workspace input") from None
print(json.dumps({"schema": 1, "files": files}))
PYTHON
```

The command returns graph counts, `workspace_sha256` and
`workspace_binding_required` only after the complete supplied graph passes.
It never reads the checkout itself or emits filenames, package versions or
file contents. The digest uses decoded UTF-8 bytes. Equivalent JSON escapes
and key order do not matter. Line endings and trailing newlines do.
The 16 MiB envelope cap includes JSON encoding overhead.

Use a trusted supervisor to compare this digest with the exact snapshot
used for independent resolution. Check the expected edge counts and every
approved package's resolved dependencies. If `workspace_binding_required`
is true, place the matching digest in every `trusted` row, then submit the
same unchanged `files` to `verify-cargo-update`. Never authorize an update
from an untrusted worker's digest alone. Inspection does not check remote
provenance or identify unlisted files outside the submitted map. The
local branch command separately checks the tracked tree at the base.

### Inherited member options

An inherited member dependency may request additive `features` as an
array of 1–128 distinct names, each 1–64 ASCII letters, digits, underscores
or hyphens. Normal dependency sections, including target-specific ones, may
set a Boolean `optional`. An optional dependency still needs a lock edge.
A member can repeat `default-features = false` when the corresponding
workspace declaration explicitly sets the same value. An omitted workspace
setting, an attempt to enable defaults, a non-Boolean value or any member
source or version override is held. This deliberately avoids relying on
edition-specific override semantics.
The graph validator compares exact dependency references for every package
before and after the edit, including disambiguating version strings.

When any member supplies one of these options, every independently approved
release row must contain the same lowercase hex `workspace_sha256`. This
also applies to explicit `optional = false`. Existing approvals without
these member options, explicit owners, package-only members, wildcards,
`default-members`, paired targets, shared dependency roles, workspace
aliases or split direct identities need no new field. If any row supplies the digest,
all rows must match it. Use `lockfile::cargo::graph::workspace_sha256`
on the original `files` map, or compute it as follows.

1. Initialize SHA-256 with the ASCII bytes of `renovo-cargo-workspace-v1`
   followed by a single zero byte.
2. Visit every original path and body, including the shared lock, in
   ascending UTF-8 path byte order.
3. Feed each path then its body, each preceded by its own byte length
   encoded as an unsigned 64-bit big-endian integer. Preserve line endings.

The trusted supervisor must independently verify crate features and
resolved edges across all target and feature combinations before approving
a candidate. The digest prevents replay against another workspace snapshot.
It cannot authenticate a release, establish that a feature exists or resolve
dependencies. A deployment without that evidence must hold the update.

The [inheritance replay](../scripts/cargo_inheritance_oracle.py) uses two
synthetic members and three inherited edges, including shared and added
features and an optional target dependency. It calls
`cargo metadata --offline --no-deps` before and after an update, compares
the root edit to pinned Renovate and checks every byte of the proposed lock.
Both metadata calls must show `alpha` as the only default and retain both
`alpha` and `beta` in the workspace. The shared update includes `tool`,
used only by `beta`.
The [resolution check](../scripts/cargo_resolution_oracle.py) independently
runs `cargo generate-lockfile --offline` for both fixed manifests with a
disposable Cargo home and a synthetic directory source. Both approved
crates depend on the same unchanged `support` crate. The exact contents
of each synthetic archive also populate its vendored source directory.
The check verifies source, version, checksum and edges for all five
packages, then uses `cargo metadata --locked --offline --all-features`
to check the resolved edges, membership and requested crate features.
The proposed lockfile must match Cargo's second output byte for byte.
Neither repository code nor the candidate patch is passed to the resolver.
No project builds take place. Synthetic archive receipts do not prove
registry provenance.

A third offline resolution gives `tool` a distinct registry identity,
using the same local crate bytes for both sources. Cargo must change
only the registry label in the lockfile. Renovo must refuse both graph
inspection and the approved update when the alternate registry appears
in the manifest, the lock or both. Each refusal uses a fresh digest over
the complete changed workspace. Identical checksums and valid approval
bindings do not expand source authority.

Two further offline resolutions keep both `support 1.0.0` and
`support 2.0.0` reachable through `widget` and `tool`, respectively.
The local package `alpha` requires `support 1.0.0` directly as well.
The oracle checks both six-edge graphs, refuses missing and incorrect
local edge versions and requires exact Cargo output for a fully bound
`widget` and `tool` update. It also holds stale bindings, swapped outgoing
versions and an attempted update of `support` itself.

Two resolutions replace the ordinary `widget` declaration in
`beta` with matching Unix and Windows declarations. Cargo metadata must
report both target kinds on one edge. Cargo emits the same lockfile bytes
as for the unconditional declaration. The oracle requires a fresh approval
over the changed member despite the unchanged lockfile.

Two additional resolutions provide a synthetic `widget` crate whose
`default` feature activates `enabled`. The workspace disables defaults
and `alpha` repeats that choice explicitly. Cargo must report disabled
defaults for both members and activate only the requested `shared` and
`fast` features. The verifier compares both complete output files and
rejects three conflicting or incomplete settings after rebinding.

Another pair renames `widget` to `local_widget`. Cargo must retain the
canonical package ID on both renamed member edges. The verifier compares
the exact outputs and holds an approval for the local name, a stale digest
and an incorrectly inherited registry name even with a fresh digest.

An additional pair gives `beta` an explicit `package.workspace`. Invoking
locked metadata from that member must select `beta` while retaining
the same root and both workspace members. Both generated lockfiles must
match their implicit-owner counterparts. The verifier holds stale
approvals and three invalid owner paths with fresh approvals.

One pair removes all dependencies from the default member `alpha`.
`beta` requests both dependencies and the same features. The metadata
declarations, resolved graph and lock must independently show no edges
from `alpha`. The planner must retain both members and both updates.
The verifier rejects a missing member and an extra lock edge even after
rebinding the approvals.

The `beta` member also uses the inherited `widget` across all three
pairs of roles and in all three roles together. Each comparison checks
that Cargo reports exactly the declared kinds on one resolved edge.
The lock bytes are identical to those with only a normal declaration.
The verifier requires a fresh workspace binding despite the identical
lock. Another comparison moves the only request for `fast` from
`alpha` to the development declaration in `beta`. Cargo metadata must
report `fast` on that declaration and the resolved package, while the
normal role and the optional declaration in `alpha` inherit only
`shared`. Duplicate features or an extra conditional declaration are
held even after rebinding. The full replay generates 25 locks.

The twelve successful Cargo comparisons also run through the local
`branch-cargo-update` command in disposable repositories. Each first
tracks a different `beta` manifest outside the default selection.
Publication must fail without changing any refs. After restoring the
approved bytes in a new base commit, the replay checks the candidate's
parent, branch name, complete file inventory and contents, including the
excluded documentation and unchanged members. Retrying must return the
same commit without changing HEAD or the checkout. The paired-target,
renamed and explicit-owner fixtures use SHA-256 repositories, as do
the shared role cases that include development. The others use SHA-1.
These checks use synthetic approvals and no remote.

The [workspace regression cases](../tests/cargo_graph.rs) use synthetic
members and check unchanged input drift, staged and unstaged worktree
drift, hidden locks, foreign manifests, branch retries and stale approvals.
The public lunox comparison exercises a single package. Neither workflow
executes Cargo or resolves a new graph.

## Hashed Python requirements

`inspect-pip-hashes` reads one JSON object with `schema` 1 and `files`
containing one repository-relative requirements*.txt path. It returns
canonical PyPI dependency identities, hash count and the SHA-256 of the
source. Supply both a JSON5 `config` string and a complete `releases`
index keyed by `pypi:NAME` to plan groups. Missing release evidence fails
the request. The source is limited to 1 MiB, the inspection request to
4 MiB and the number of pins to 4,096. The request must be a named
object. The reader decodes incrementally, rejects duplicate decoded
file and release keys, and includes all trailing whitespace in the input
limit. The release index may also contain entries for unrelated projects.
The pin count applies to the requirements file only.

Each normalized lowercase name appears once with a stable three-part
equality pin. Use LF line endings, one space and a continuation backslash
after the pin, then one or two four-space-indented `--hash=sha256:` rows.
Only the first of two hash rows carries another continuation. Blank lines,
ordinary full-line comments and a leading `--require-hashes` are accepted.
Includes, indexes, extras, markers, other version grammar, inline hashes,
duplicate digests and unpinned rows are excluded. Generic pip extraction
and custom edits cannot update the version independently on these files.

`verify-pip-hashes GROUP BASE_SHA` and `branch-pip-hashes GROUP BASE_SHA`
accept the supervisor-owned `request` in the [synthetic fixture](../tests/support/pip_hashes.json).
The supervisor binds the complete input and expected output with
`source_sha256` and `replacement_sha256`, alongside `revision`, `files`,
`group` and a complete `trusted` list. Each approval names a package and
supplies its ordered `old` and `new` arrays of artifact evidence.
Each item includes filename, SHA-256, yanked status and base64 bytes.
The decoder accepts one requirements file and at most two artifact records
per side. It requires named fields throughout and rejects unknown fields,
positional records and duplicate decoded keys before checking any hashes.
Renovo checks the name, version, archive signature bytes and payload digest.
Only a universal py3-none-any wheel and a gzip source distribution are
supported, at most one of each. Old hashes must match the exact input rows.
Dropping, adding or reordering artifact kinds is rejected. Limits are
256 updates, 16 MiB input, 12 MiB encoded archive data in total and 8 MiB
per decoded file. Only the branch command creates a local Git ref.

Generic stage/restore does not authenticate this receipt: changes to
protected hashed requirements now hold without mode-specific
authorization, even if only the original or the new immutable blob
contains hash options. Local withdrawal and the legacy verified local
branch remain available. The
[boundary audit](pip-hashed-local-boundary-audit.md) records the earlier
native success of legacy generic stage and restore and distinguishes
the intentional conservative guard from that prior behavior.
`stage-check-pip-hashes GROUP BASE_SHA TREE COMMIT` rechecks the complete
legacy receipt and exact live single-file candidate as a read-only
observation; `restore-pip-hashes GROUP BASE_SHA TREE COMMIT` rechecks
the same receipt and exact withdrawn candidate before its local atomic
recovery. These commands preserve the existing explicit one-file
contract, not a claim of full project solver closure or authority
to stage a remote. Use the same strict receipt on private stdin.

The supervisor must authenticate release metadata, file completeness and
dependency compatibility. Rust does not unpack or execute archive contents,
contact PyPI, resolve Python environments or infer transitive requirements.
Run `python3 -B scripts/pip_hash_oracle.py --binary target/debug/renovo`
to compare two before and two after declarations and six synthetic payloads.
Pass `--root PINNED_SOURCE` to recapture the pinned Renovate extraction.
Upstream delegates hash regeneration to hashin. This check invokes no
installer and makes no claim about hashin output.

#### Same-identity multi-platform hashed requirements preview

`inspect-pip-hash-set` and `verify-pip-hash-set GROUP BASE_SHA` opt into a
separate **read-only** verification scope, and
`branch-pip-hash-set GROUP BASE_SHA` separately creates only an
[explicit reviewed local candidate](pip-hash-set-local-branch.md) after
closed committed-roster verification. The new local branch does not
grant generic stage, restore, or external publication authority.
`stage-check-pip-hash-set GROUP BASE_SHA TREE COMMIT` and
`restore-pip-hash-set GROUP BASE_SHA TREE COMMIT` separately recheck
that same complete schema-1 receipt, closed actual committed roster
and exact live or withdrawn local candidate. They do not confer legacy
receipt or remote authority. The original `inspect-pip-hashes`, `verify-pip-hashes` and
`branch-pip-hashes` retain the stricter canonical spelling and one/two
artifact family contract described above.

The new inspection admits PEP 503 ASCII display names and collapses runs of
`-`, `_` and `.` for canonical package identity; the original spelling stays
in the source and in `declarations`. Canonical aliases may not coexist.
Ordinary dependency planning uses the canonical identity. Strict stable
three-part `==` versions, one requirements file and exact continuation layout
remain required; inline hashes, extras, markers, includes, PEP 440
postrelease grammar and unpinned rows are not admitted. Each pin may contain
1–32 distinct SHA-256 rows. The whole source is limited to 1 MiB, the review
input to 16 MiB, the aggregate encoded receipt bytes to 12 MiB and each
archive to 8 MiB decoded.

Use `request` in [the synthetic fixture](../tests/support/pip_hash_set.json)
with `schema: 1`. The supervisor approves the exact revision, complete source
and expected result digests, update group, and complete ordered old/new
artifact arrays for each updated canonical package. Each file requires
filename, SHA-256, non-yanked assertion and base64 bytes. Distinct wheel
identities consist of the exact Python/ABI/platform triple (dot-separated
literal tags allowed) without a build suffix, or one canonical `.tar.gz`
source distribution. The old and new ordered identities must be identical;
missing, added, reordered, duplicate or renamed identities are held. Rust
checks canonical filenames, archive headers, approved digests, all prior
hash rows and unique new hashes, but does not unpack package metadata or
authenticate a release server's artifact inventory. The supervisor owns
provenance, completeness and dependency/target-environment compatibility.
Every non-target declaration and hash, original display spelling, comments
and layout remains unchanged; the exact result must match the approved
replacement digest. General platform tag selection, graph resolution,
hashin behavior and external artifact publication remain outside this scope.

Run `python3 -B scripts/pip_hash_set_oracle.py --binary target/debug/renovo`
against the frozen fixture. Add `--root PINNED_SOURCE` to independently
recapture the fixed Renovate extraction (display and canonical names). Add
`--pip-python /trusted/python` for a Python with pip 26.3 to independently
compare offline download hash acceptance and platform selection. This runs
only seven inert metadata-only wheels in disposable local directories with
`--no-index --no-deps --only-binary=:all: --require-hashes`, no installation,
build, Python package import or worker. It does not reproduce the upstream
hashin invocation or prove completeness of a real package's wheel registry. The reference workflow checks this pinned-source comparison as well as the
actual Pip and uv tools bootstrapped by
`bash scripts/python_artifact_reference.sh --binary target/release/renovo`.
The bootstrap verifies exact public wheel sizes and SHA-256 digests for
pip 26.3 and uv 0.13.15 before loading either; only those tools are installed
into a disposable Python 3.12 venv. The artifact comparisons remain offline
and use inert wheel metadata only.

### Gradle catalog verification

`verify-gradle GROUP BASE_SHA` reads a supervisor-approved transaction on stdin
and emits the two proposed files. `branch-gradle GROUP BASE_SHA` rechecks the
same evidence and the committed sources before creating a local branch.
Neither command launches a Gradle wrapper, loads a JAR or contacts Maven.

Use the `request` object from [the synthetic fixture](../tests/support/gradle_verification.json)
as the input shape. Its `revision` and `group.name` must match the arguments.
The `files` map contains exactly `gradle/libs.versions.toml` and
`gradle/verification-metadata.xml`. The supervisor must supply independently
approved SHA-256 maps for both complete inputs and both complete results in
`before` and `after`. Each update requires one `trusted` record keyed by Maven
`group:artifact`, with aligned `old` and `new` arrays of JAR and POM evidence.
Each item contains `filename`, lowercase `sha256` and `data_base64`.
The decoder requires named records, unique decoded keys, at most 128
approvals and at most two artifacts on each side. The verifier
checks file names and bytes against those receipts, the prior XML checksums,
the JAR ZIP header and explicit Maven 4.0.0 POM group, artifact and version.
The supervisor remains responsible for source authenticity, artifact identity
and confirming that dependency resolution needs no other changes.

The catalog must contain unique, extractable libraries. Stable three-part
versions may advance through a direct literal or a version alias with a
single consumer. The metadata must enable metadata verification and disable
signature verification. Each component appears once per group and name,
with one SHA-256 per artifact. Updated components require exactly one JAR
and one POM. Existing origin labels on changed checksums become `Renovo`.
Unrelated components, comments and layout are preserved. Trust overrides,
multiple accepted digests, classifiers on updated components, inherited POM
coordinates and signature policies are unsupported. Never weaken verification
settings to fit this subset. A tracked secondary catalog, secondary verification
file, `*.lockfile` or `versions.lock` blocks the verified local branch. Ordinary
read-only dependency planning remains available. Ordinary direct updates of
these artifact names are held, even through a custom manager. An ordinary
Gradle manifest edit also requires artifact verification if the supplied
files or committed base contains any recognized artifact. Until the Gradle
project/ownership graph is modeled, this is a conservative whole-tree check,
not a claim that unrelated subprojects share a lock.

The explicit reviewed catalog/XML local branch remains available on the
supported layout, with exact input and output receipts as above. Generic
`stage-check` and `restore-local` do not carry these receipts and therefore
refuse artifact changes, including that explicit pair, or manifest-only
changes with a committed Gradle artifact. Local withdrawal remains available.
`stage-check-gradle GROUP BASE_SHA TREE COMMIT` and
`restore-gradle GROUP BASE_SHA TREE COMMIT` separately recheck the
complete exact independent artifact receipt and existing committed
known-owner layout for an [exact local inspection or recovery](gradle-local-review.md).
A generic Git commit alone does not carry that receipt. Neither local
typed command authorizes remote staging or a Gradle solver; that
publication/worker path remains separate.

Regression evidence: the previous native candidate accepted ordinary
`plan` and `patch` for synthetic custom updates of `gradle.lockfile`,
`sub/versions.lock` and `sub/gradle/verification-metadata.xml`; all now hold
while `extract` still succeeds. The root XML's existing paired-evidence
rejection is unchanged. Native CLI tests exercise direct, omitted-snapshot,
local-pair, generic staging/recovery and artifact-free positive boundaries
using disposable SHA-1 and SHA-256 Git objects. These are guard tests, not
Gradle solver or external artifact publication evidence.

Limits are 16 MiB per request, 12 MiB of encoded evidence, 1 MiB per POM
and catalog, 4 MiB for verification XML, 8,192 components, 64 artifacts per
component and 128 updates. This path does not resolve the Gradle graph.
Run `python3 scripts/gradle_oracle.py --binary target/debug/renovo` to compare
catalog extraction and exact edits with the pinned Renovate capture, and
independently inspect eight fixture payloads. Add `--root` with the prepared
pinned checkout to repeat the source comparison. XML changes are tested
against fixture expectations separately from the Renovate catalog comparison.

### npm v3 graph inspection and updates

The opt-in graph commands also handle non-leaf direct packages. Existing
`verify-npm` and `branch-npm` keep their original leaf-only contract.

- `verify-npm-graph` accepts `{"schema":1,"manifest":"…","lock":"…"}`
  with both files as UTF-8 strings. It reports direct dependencies, reachable
  package records and non-root edges. It checks root agreement, canonical
  registry URLs, SHA-512 field shape and satisfaction of every edge in a
  single-root install. Nested package records are read-only. Each dependency
  resolves from its closest installed location, including scoped names. A
  nearer incompatible version shadows a compatible ancestor. Peers must
  resolve beside the requesting package or above. Optional dependencies
  and peers marked optional may be absent. Every present record must be
  reachable. The report counts resolved non-root edges and includes nonzero
  nested, peer, missing optional and install-script counts. It does not fetch
  packages, evaluate operating system filters or authenticate the graph.
- `verify-npm-update GROUP BASE_SHA` accepts the `request` object in the
  [synthetic npm fixture](../tests/support/npm_graph.json). The files are
  exactly `package.json` and `package-lock.json`. Each changed package requires
  supervisor-authenticated `old` and `new` evidence containing the complete
  lock `node`, a true `script_free` assertion and `tgz_base64`. The verifier
  streams both compressed archives against SHA-512. It trusts the supervisor
  to inspect package identity, lifecycle scripts and metadata independently.
  Keep this input outside worker control.
  Both artifact and locked-range reviews require named records, at most
  256 updates and 256 approval pairs, and unique decoded keys throughout.
  This includes nested package metadata and each input/output digest map.
  An absent or null `locked_only` selects the artifact mode.
- `branch-npm-update GROUP BASE_SHA` requires the same evidence, checks the
  committed files and competing root locks and creates a local branch.
  Grouped edits are all-or-nothing. The previous root declaration may differ
  from the locked version. A new stable three-part pin must advance both and
  retain its exact, caret or tilde form. Only direct declarations and each
  selected node's version, resolved URL and integrity can change. The verifier
  checks incoming constraints again after all changes, even on shared nodes.

The artifact replacement subset excludes workspaces, nested installs,
optional-only packages, transitive optional declarations, peer edges,
links, aliases, overrides, install-script flags and unrecognized node fields.
A root optional declaration can stay unchanged as a redundant exact stable
pin on a flat, non-dev package also required through ordinary production
dependencies. The optional edge cannot establish reachability. Both
graphs must have a path from a root production dependency through ordinary
dependencies to the package, even when it also serves development users.
Development-only paths and cycles with no production owner cannot justify
an edit. A dev flag on a production path also blocks this mode. Missing,
ranged and overlapping declarations hold. Optional declarations cannot
be update targets. Archive checks, branch ownership and approval
requirements apply unchanged.

The offline oracle adds an optional exact pin for `middle`, required by
`alpha` and `widget`, and separately for `foundation`, reached through
`middle`. It compares both complete output files and exercises seven
holds, including a missing required intermediary. Separate npm 11.21.3
offline lock-only installs preserved both the input and output files
byte for byte in all four runs. The [branch regression](../tests/npm_graph.rs)
checks a single local commit, unchanged checkout and idempotent retry
for the deeper pin.
Unchanged constraints may also use a wildcard or bare major. Graphs are
limited to 16,384 package records. Transactions accept up to 256 updates,
16 MiB of input and 12 MiB of encoded evidence, with an 8 MiB decoded limit
per archive. No dependency resolution, lifecycle scripts or npm execution
occurs in these commands.

The fixture was captured using npm 11.21.3 with a disposable loopback
registry serving synthetic package metadata. Standard public registry URLs
in those records are placeholders. Do not download them. Both runs used
`npm install --ignore-scripts --no-audit --no-fund --package-lock-only`.
The second run retained the original lock and advanced a caret dependency
and an exact dev dependency, preserving two shared transitive nodes.
Run `python3 scripts/npm_graph_oracle.py --binary target/debug/renovo` to
compare the exact outputs and inspect all four synthetic archives. Add
`--root` with a prepared pinned Renovate checkout to audit its npm 9
fixture separately (one direct declaration, seven records, six edges).
This checks the fixture structure without running Renovate or npm.

The default replay also checks four synthetic peer placements without
Node. The same nested copy remains reachable through a normal dependency
while both required and optional peers are rejected for `PEER LOCAL`.
Removing that copy lets the optional peer resolve at the root. To compare
these outcomes with Arborist 9.9.4, add `--npm-root NPM_ROOT` pointing
to a trusted unpacked npm 11.21.3 distribution containing `package.json`
and `node_modules`. This optional probe uses Node 24 with read permission
for synthetic files and npm's bundled modules. It calls `loadVirtual`
offline with lifecycle scripts disabled and never looks up a global npm.

Nine additional cases cover peers declared by the root project.
Inspection requires identical `peerDependencies` and `peerDependenciesMeta`
in the manifest and lock root. A root peer may share an installed record
with a transitive dependency. Present peers count toward both `direct` and
`peer_edges`. Only missing peers explicitly marked optional count toward
`absent_optional`. Every present version must satisfy its peer range.
Unmatched metadata, required peers without records and overlaps with
ordinary, dev or optional declarations hold. The planner, approved range
floors and artifact replacement modes still exclude root peers.

The five accepted cases cover required and optional shared records, an
independent required peer, an absent optional peer and an optional-only
root without package records. In disposable directories, npm 11.21.3
preserved every parsed lock object for these five inputs with
`install --offline --package-lock-only --ignore-scripts --no-audit --no-fund`.
Arborist reports ordinary and dev edges when those declarations shadow
a root peer. Both cases remain unsupported to avoid ambiguous ownership.

Development pins may preserve disjoint root peers. Every peer declaration,
metadata field and installed package record must stay byte-identical.
Four cases pin only the development range and yield no further changes
on a second preview. npm 11.21.3 preserved all eight parsed lock objects
before and after those pins in the same offline rehearsal. The other five
cases hold, including an optional-only project without a development pin.
The local branch path independently reconstructs both outputs from the
committed inputs, checks convergence under the selected policy and requires
the supervisor's digest over the base, policy and original and proposed bytes.
A [branch regression](../tests/npm_pins.rs) covers a shared peer and a
missing optional peer together, including rejection of stale approvals,
retry and withdrawal.

Some npm v3 locks mark packages shared by the development and optional
dependency trees with `devOptional: true`. When any such marker occurs,
read-only inspection validates the complete marked set. Each marked record
needs a development route and a separate optional route, without a
production-only route. A development dependency that is itself optional
cannot supply both routes. The verifier reuses the existing nearest-package
lookup and tracks three bits per record in a byte vector. Each route visits
a record at most once, including in a cycle. The `dev_optional` count appears
only for validated marked graphs. Graphs without these markers keep the
existing checks. Planning, pin previews and updates exclude marked graphs.

In four synthetic offline npm 11.21.3 solves, root and transitive optional
edges both produced the mixed flag on `middle` and its child `foundation`.
Removing one route produced only the corresponding `dev` or `optional`
flags. The eight-case comparison in `npm_graph_oracle.py` independently
resets and recalculates Arborist's flags from the virtual tree. It covers
these four outcomes, a cycle, a missing child marker, a production shortcut
and a dependency requiring development and optional installation together.

Eight graph cases compare locked versions against the bundled node-semver
7.8.6. Each core number must be at most 9,007,199,254,740,991. The complete
version label can occupy at most 256 ASCII characters, including any
prerelease identifiers. The replay checks both sides of every boundary.

An isolated Ohm Rust executable using the graph envelope, strict parser
and npm verifier matched all four peer and eight version outcomes.
It also reproduced all four pinned public graph results below, including
both stale-name holds. This exercise only called the read-only graph
reader. It did not test planner integration or authorize lock changes.

Read-only graph inspection supports a bounded subset of npm range syntax,
including three-part exact pins, partial numeric versions, caret, tilde,
trailing `.x`, `*`, selected `>=` and upper-bound comparisons and
space-delimited `||` alternatives. Invalid alternatives invalidate the
entire range. Paths stop at 16 installed packages or 2,048 bytes. Install
flags are counted without executing scripts. Root workspaces, overrides,
peer declarations at the root, package links and unsupported
source types remain outside this audit. A successful inspection confers no
authority to mutate an install.

`verify-npm-graph` and npm dev pin checks accept root `optionalDependencies`. At most
16,384 entries must agree exactly between the manifest and lock root.
Every missing optional edge must have a supported name and range. It
increments `absent_optional` instead of `direct`. A root with only missing
optional edges can therefore have zero installed records. A present
dependency must satisfy its range and all required children, even if
the parent itself is optional. An orphaned nested subtree fails.
An installed package shared with a transitive dependency counts as one
record and can satisfy both edges.

The default oracle replays nine optional graphs. With `--npm-root`,
Arborist 9.9.4 checks the edge types, destinations and errors, including
missing children and an optional-only root. Arborist uses precedence
when root sections overlap. Renovo holds both production and development
overlaps. Automatic lock inference still rejects root optional declarations.
The artifact and explicitly approved floor modes only preserve the
redundant exact constraints described above.

Development pins can preserve disjoint optional declarations without
targeting them. Four replay cases pin only the development literal in
each file and converge to zero further edits. The other five hold for
overlap, incompatible version, missing required child or lack of a dev
target. Selected policy evaluation still applies its separate range limits.
A separate npm 11.21.3 check used
`npm install --offline --ignore-scripts --no-audit --no-fund --package-lock-only`
in disposable directories with the four synthetic inputs. All four lock
trees matched. Two noncanonical inputs changed record order under npm.
Starting from npm's own formatting, all four matched byte for byte after
the dev pin. Renovo preserves the supplied formatting in both cases.

For a public historical replay, stage `package.json` and `package-lock.json`
from each `mkusaka/<repository>` commit in the [pinned inventory](../fixtures/public-npm-graph.json)
under `ROOT/<repository>/`. Run
`python3 scripts/public_npm_graph.py ROOT --binary target/debug/renovo`.
This command checks both source hashes before reading each pair and runs only
Renovo. It extracts all 42 direct declarations from four pre-migration
manifests. Using the declared minimum and installed direct version as the catalog,
explicit `auto` produces zero groups and `bump` produces 22. This is a
manifest planning check, separate from lock verification.

| Repository | Direct | Lock records | Nested | Result |
| --- | ---: | ---: | ---: | --- |
| currdir-mcp-server | 6 | 164 | 6 | Held for stale project name |
| linear-mcp | 17 | 452 | 52 | 932 resolved non-root edges |
| mcp-notify-server | 6 | 267 | 43 | Held for stale project name |
| node-fetch-retry-ts | 13 | 591 | 55 | 1,319 resolved non-root edges |

An independent npm 11.21.3 check with
`npm ls --all --package-lock-only --ignore-scripts --offline --json`
reported no graph problems on all four. Renovo additionally requires the
root identity in both lock locations to match the manifest. The historical replay also checks the range-only transaction below for
the two matching projects. No public project files were updated.

Add `--peer-history` to replay the independently pinned
[pre-rename revision](https://github.com/mkusaka/currdir-mcp-server/commit/066369bc9aa4cb1d58021e9278d4e334aef69080).
Stage its manifest under `ROOT/currdir-mcp-server-before-rename/`.
The lock has the same SHA-256 at both revisions. The earlier manifest
matches both lock identities. It yields 164 records, 226 transitive
edges and two peer edges. Four range floors can increase to the
installed versions without changing any package node. The later
manifest remains held. Changing either lock identity independently or
making either peer incompatible, including after marking it optional,
must fail. These six negative cases and the historical range replay
use only in-memory changes. The extra revision does not enter shadow
comparisons or branch tests.

#### Raising a range floor to the existing lock

`verify-npm-update` and `branch-npm-update` accept an explicit
`locked_only` object with `before` and `after` maps of complete file
SHA-256 values, each keyed by `package.json` and `package-lock.json`.
Set `trusted` to an empty array in this mode. The supervisor must provide
the reviewed group, base revision, both trusted source files and both
approved output hashes independently of worker proposals. A request cannot
authenticate its own contents. Keep this interface outside the worker.

Each direct declaration must retain its caret or tilde and raise its
three-part stable minimum to the **already installed** top-level version.
Only that literal in the manifest and the corresponding lock root may
change. Renovo checks every resolved edge again and compares the complete
reconstructed documents. Nested and peer records, archive digests and
locators cannot change. This is why the transaction needs no new release
receipt. The unchanged artifacts remain subject to the supervisor's
existing trust policy. Any change to an installed version requires a
different transaction. The archive-bearing mode still rejects nested
installs. Both modes reject replay against stale source bytes.

An approved floor may preserve an exact root optional constraint on an
independently required production record. The verifier checks both complete
digest maps and recomputes ordinary production paths in both graphs.
Development, optional and peer edges cannot provide this ownership. The
optional literal and every installed record must remain unchanged. This
exception does not apply to automatic lock inference.

The npm graph oracle binds a floor from `^1.0.0` to the installed `1.0.1`
while separately retaining the exact `middle` and `foundation` constraints.
All four pre- and post-edit lock-only installs with npm 11.21.3 preserved
both files byte for byte offline. Six negative cases cover missing,
incorrect, overlapping or ranged optionals. The native branch test also
checks stale replay and an independently rebound but altered output digest.

The two accepted historical graphs provide 7 and 8 independently planned
floor changes. For each project, a separate npm 11.21.3 run in a disposable
directory used the edited manifest and original lock with
`npm install --package-lock-only --offline --ignore-scripts --no-audit --no-fund`.
The pinned inventory records SHA-256 of the edited manifest and resulting
lock. Renovo reproduced both files byte for byte without changing any
of the 1,043 installed records, including 107 nested records. The replay
also requires an empty second plan. This tests existing installed versions,
without demonstrating any newly resolved package or archive approval.

For an optional local Git rehearsal, run
`python3 scripts/public_npm_graph.py ROOT --binary target/debug/renovo --branches`.
Each accepted input pair is committed into two disposable repositories
using SHA-1 and SHA-256 object IDs. The rehearsal replaces the source
revision with the new local base ID and keeps the reviewed content hashes.
It checks stale-output denial, exact committed bytes, idempotent retries,
stage identity, rejection of an incorrect tip, withdrawal to a recovery
ref and restoration to the same commit. The original index, worktree and
HEAD remain unchanged. There are no remotes or pushes. This verifies a
local transaction over the two supplied files. It does not exercise the
complete upstream checkout or any hosted branch protections.

#### Pinned Renovate npm comparison

Run `python3 scripts/public_npm_oracle.py ROOT --root RENOVATE --binary target/debug/renovo`
with the four hash-bound snapshot pairs above and the prepared pinned
Renovate checkout. It verifies the reference source and reads the public
files as data. The probe calls Renovate's npm extractor, package-lock schema,
range and current-version selection, release filtering, update generation
and manifest editor. It compares direct declarations, installed versions,
planned targets and the SHA-256 of the complete manifest after editing.
It does not resolve packages, execute project scripts or compare generated
lockfile bytes. The npm CLI rehearsal above independently checks lock bytes.

The default comparison supplies two observed values, the declared minimum
and the installed version, deduplicated per declaration. These form a
controlled catalog, without asserting registry availability. Neither tool
queries a registry. With `--locked-only`, the catalog contains only the
installed version. This option changes the comparison inputs and is separate
from the transaction's `locked_only` approval field. The command exits 1
on a comparison difference and 2 on an invalid input or probe failure.

The initial replay matched all four manifests byte for byte under both
strategies with the two-value catalog. The installed-only control exposed
a discrepancy. Renovate planned zero `bump` edits while the earlier Renovo
planner proposed 22. Renovate selects the minimum satisfying catalog
release for `bump`. Given `^1.0.0` and only `1.1.0`, that release is the
current version. Adding `1.2.0` makes `^1.2.0` a candidate. Both tools
planned zero `auto` edits on these four snapshots with either catalog.

After the planner correction, all 16 comparisons matched the pinned
Renovate output byte for byte (four snapshots, two strategies and two
catalogs). Both planners produced 22 `bump` edits with the minimum and
installed versions, and zero with only the installed versions. The
correction applies to explicit npm `bump` on stable caret and tilde
declarations when the snapshot includes a sibling `package-lock.json`.
The planner uses a satisfying release from the supplied catalog without
inventing a missing floor release. The comparison checks manifest edits
only. The two stale project identities still block lock transactions.

## Reviewed Terraform mirror provider lock proposal

`renovo verify-terraform-provider-lock GROUP BASE_SHA` is a separate
read-only proposal for one complete reviewed Terraform root. The
ordinary provider-lock guard still holds plans and manifest-only
patches when a sibling or owning ancestor lock exists, and local
branch, staging and restoration retain their independent Git-tree
checks. This explicit mode never contacts a registry, installs or
executes a provider, runs Terraform, writes a repository or authorizes
publication. The separate [explicit reviewed local mirror branch](terraform-mirror-local-branch.md)
requires the same sealed provider receipt and a verified closed committed
single-root layout; generic stage and recovery remain held.

The supervisor must authenticate the exact original revision, the full
root configuration and provider requirements, the provider registry and
the complete intended platform roster. This mode accepts only one
literal `.tf` manifest with a root `terraform` block containing
`required_providers` and optionally one exact stable `required_version`
literal. Each provider has an unambiguous local alias, one public
registry namespace/name (optionally qualified with the exact
`registry.terraform.io/` prefix), and one exact stable version.
The sibling `.terraform.lock.hcl` must describe exactly those providers
with matching version and constraint fields, canonical block order
and only the sorted unique h1 hashes produced by a reviewed filesystem
mirror. Provider constraints, nested modules, arbitrary resource or
provider configuration, OpenTofu-specific forms, legacy or private
registries, signed registry zh entries and additional inputs are held.

The request has `revision`, `group`, `files` (the manifest and
lockfile), `platforms` (a sorted unique explicit roster) and the complete
`trusted` list. There is exactly one receipt for each existing
provider/platform pair and each selected target/provider/platform pair.
Each receipt contains `package`, `version`, `platform`,
`content_hash` (canonical Base64 h1), `zip_sha256`,
`zip_base64`, and `files_base64` (a complete regular top-level
file inventory of the same reviewed ZIP). The native verifier
independently checks the compressed ZIP's SHA-256 and computes h1
using sorted SHA-256 file digests and unprefixed file names in
Go's dirhash Hash1 representation. Each inventory has one supported
provider executable filename bound to that provider, version and
platform; case aliases, traversal, missing binaries and unknown names
are refused. The actual archive is not unpacked or executed. The
supervisor must independently establish that the inventory corresponds
to the reviewed ZIP and authenticate the origin. Neither a SHA-256 nor
an h1 hash establishes authenticity, trust or runtime behavior alone.

All original h1 sets must match the complete original platform receipt
sets. Terraform may collapse identical h1 values across two platforms;
the deduplicated lock rows cannot establish platform coverage by
themselves, so every roster member still needs a receipt. Only approved
increasing stable provider versions can change. The version and
constraint fields and full selected hash set for the updated provider
are replaced together, preserving every unselected provider record and
the original manifest bytes outside approved provider version literals.

The input envelope is limited to 16 MiB, manifest to 256 KiB and lock
to 1 MiB. At most 64 providers, eight explicit platform labels, 256
receipts and 32 inventory files per receipt are accepted. The raw
compressed archive is limited to 8 MiB, each decoded inventory file
to 1 MiB and their combined encoded budget to 12 MiB. This is a small,
complete reviewed mirror transaction, not a general Terraform
dependency solver or registry package verifier.

`scripts/terraform_lock_oracle.py` uses official Terraform 1.17.3
with a CLI configuration permitting only the generated local filesystem
mirror. It invokes only `providers lock -fs-mirror=...` with explicit
platforms, not init, plan, apply or provider execution. Each package
contains only a non-executable inert fixture and license text. Seven
independent locks and repeat locks cover two Linux platforms, a
nested qualified three-platform project including Windows, two
identical platform content hashes, and omission of a requested
platform. The reference's mirror packages are explicitly unauthenticated;
these comparisons establish formatting and hash semantics, not
registry signatures.

```sh
python3 -B scripts/terraform_lock_oracle.py --terraform /trusted/terraform \
  --binary target/release/renovo
```

### Terraform mirror and direct-lock verification record

Official Terraform 1.17.3 Linux x86-64 was checked against its
[official signed SHA256SUMS](https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_SHA256SUMS).
The archive SHA-256 was
`c020da3e2b9e6ab1484119034bfe4233aa2b1669fc10e2455edded020ccd0510`.
The signature matched the official published HashiCorp primary key
`C874011F0AB405110D02105534365D9472D7468F` and signing subkey
`374EC75B485913604A831CC7C820C6D5CD27AB87` in an isolated keyring.
The fixed native code candidate `a87e57d` produced debug executable
SHA-256
`7f0302c62d5ea77181b97dadc06ae79dfeac0eafc7ba4a82dc4b01ce277c4aaf`.

The seven independent reference locks and seven identical repeat
locks passed. Three new native proposals matched the independently
generated complete manifest and lock bytes, including the deduplicated
two-platform h1 case and a nested three-platform two-provider update.
All three were accepted unchanged in a fresh mirror lock command and
repeat, without a provider executable. Three ordinary plans and three
stale explicit requests were held, three replans were empty, and an
independent one-platform lock held against the reviewed two-platform
roster. The two focused mirror native tests and two Python fixture
tests passed.

The same official stable Rust 1.101.0 candidate passed 47 of 47
ordinary focused Terraform/NuGet/Git cases across eight binaries,
including direct custom lock basename, stage and restoration holds.
The only ignored case required a provisioned offline Cargo image and
rootless Podman; it was not counted as passed. Focused library, binary
and integration Clippy with all features and warnings denied passed.
The earlier manifest-only implementation had allowed a synthetic
custom manager to replace the reserved Terraform lock's version text
without provider evidence. The new direct lock guards cover root and
nested case-folded basenames in disposable SHA-1/SHA-256 repositories,
while keeping read-only extraction and local withdrawal available.
No registry, real provider execution or external publication was
tested.

## Go module companion ownership

Ordinary read-only `plan` and `extract` retain Go dependency
observations, including modules with a sibling `go.sum`. A plan is
not a regenerated artifact. Ordinary manifest-only `patch` and local
publication hold dependency changes and unclassified edits to a go.mod
when the supplied snapshot or approved committed tree has a sibling
`go.sum`, or an owning ancestor `go.work`, `go.work.sum` or
`vendor/modules.txt`. Sibling sums in other directories and nested
workspace/vendor markers that do not own the project are independent.
Only the reserved basenames are compared without ASCII case; directory
path segments remain exact. A symlink marker also establishes that a
review is needed, not that the artifact is safely absent.

Ordinary writing paths also hold direct edits to those companion
markers themselves. A submitted snapshot or deleted working-tree
artifact cannot establish that a committed dependency lock is absent.
The local branch validator checks the exact approved Git tree, and
staging and restoring a prior candidate repeat the same guard.
Withdrawal of a stale local candidate remains available.

A literal supported Go toolchain-only version update does not change
a module dependency or its checksum. A staged or local candidate must
prove that every changed byte of a go.mod with a companion belongs
only to that existing numeric toolchain span. Changing the language
floor, dependency version, imports, comments, or any other bytes is
not an independent toolchain update. The ordinary guard is not an
artifact resolver, vendor generator, shared Go workspace update or
authorization to publish an independently supplied sum.

### Go companion verification record

An earlier fixed CLI at `0dbdee6` proposed and returned a manifest-only
Go dependency change even with both original go.sum rows present. The
ordinary planner now remains read-only while the ordinary patch and
committed writing paths require an artifact review. At the combined
Go guard and leaf code candidate, official stable Rust 1.101.0
Nextest passed all 18 focused Go companion, toolchain and sum inspector
tests, with no skips. Both production guard-library scope/span tests
passed. Disposable SHA-1 and SHA-256 repositories verified sibling sum,
ancestor work/vendor marker and symlink holds even after the marker's
working-tree deletion. Neighboring scopes and the independent numeric
toolchain updates passed. The staged public diagnostic remains the
existing redacted approval mismatch. Local withdrawal remained possible
and restoring a stale candidate was held. No external branch or remote
request was made.

## Reviewed direct Go leaf checksum proposal

`renovo verify-go-leaf-sums GROUP BASE_SHA` is an explicit read-only
proposal. It does not run Go tools, read a repository, execute package
code, contact a registry, regenerate vendor files, or authorize a
branch. The supervisor must authenticate the exact original revision
and complete project source/import graph and determine that no workspace,
vendor, alternate modfile, replacement, build-tag or omitted module
scope affects it. Ordinary Go artifact holds remain unchanged.

The request contains `revision`, `group`, `files` (the original
standalone go.mod and its sibling go.sum), and `trusted`. There is
one trusted receipt for every originally declared direct module and
one additional receipt for every selected target release. Each has
`module`, `version`, `zip_sum`, `mod_sum`, `leaf: true` and
`files_base64` mapping each regular module-relative archive filename
to its canonical Base64 content. The supervisor must independently
establish that this complete module inventory and module-file bytes
are the reviewed archive contents, and that all old and new releases
are dependency-free for the complete relevant package import graph.
A valid hash does not establish those import or package-safety claims.

The proposal accepts a canonical single-project go.mod with a literal
Go 1 language floor (three components, minor version at least 21),
one or a sorted block of literal direct stable requirements, and no
indirect, replace, exclude, tool, toolchain or extra directives. Every
reviewed module has canonical bytes for its own module declaration and
Go language floor, no requirement or replacement directives, and a floor
no greater than the project. Every archive inventory must include those
exact go.mod bytes and at least one Go source file. Unknown path forms,
file/ancestor and case-fold collisions, vendor or nested module files,
missing or extra receipts and noncanonical checksum rows are held.

The verifier independently calculates Go `dirhash.Hash1` as SHA-256
over sorted hexadecimal file SHA-256 values, two spaces, the canonical
file names and newlines, followed by canonical h1 Base64 encoding. The
module ZIP checksum uses the full `module@version/path` file names;
the module-file checksum uses just `go.mod`. This verifies a complete
supplied content inventory, not raw ZIP compression or registry identity.
Every original current requirement's two hashes must agree with its
reviewed original receipt. The request is limited to 16 MiB, each module
manifest to 256 KiB, the sum to 1 MiB and the archive inventory to 256
files per receipt, 1 MiB per decoded file, 64 KiB per module go.mod, and
12 MiB aggregate encoded archive bytes. At most 128 root requirements,
128 selected updates, 256 receipts and 4,096 checksum rows are supported.

Only approved increasing stable versions with compatible module paths
may change. Every existing checksum row remains; a new module version's
two exact checksums are added in canonical Go order, or reused if already
present and identical. A different existing target digest, ambiguous
equal-precedence historical versions or an incomplete original graph
rejects the entire proposal. The output is the reconstructed manifest
and sum, with complete resulting coverage, and no new dependencies or
unrelated edits. The checksum history retention matches the pinned
Renovate manager's default Go 1.18+ `go get -t ./...` shape in this
restricted direct-leaf case. It is not a general MVS solver, and the
different `go mod tidy` pruning, multi-module, imports and vendor
operations remain separate held modes.

`scripts/go_leaf_oracle.py` uses Go 1.27.5 from the official verified
Linux x86-64 SDK, with fresh isolated caches, a complete inert
`file://` module proxy, disabled remote lookup/toolchain download and
no package execution. It compares four independent default cases
(including nested, multiple updates, a historical prerelease and a
complete or partial pre-existing target), verifies the SDK's own
module checksums and read-only module listing, and separately measures
tidy's pruning behavior.

```sh
python3 -B scripts/go_leaf_oracle.py --go /trusted/go/bin/go \
  --binary target/release/renovo
```

### Direct Go leaf verification record

The official Go 1.27.5 Linux x86-64 SDK was verified against the
[official Go release metadata](https://go.dev/dl/?mode=json): size
70,771,336 bytes, SHA-256
`174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91`.
An independent local-only proxy replay generated one old reference,
four default history-preserving comparisons and one separate tidy
reference. The tested native debug executable (Go guard and leaf
source, before its help-only addition and equivalent borrowed-digest
Clippy refinement) had SHA-256
`a1ee6b1ab6a93117a21bb8cd883d591a286b6645a72106734f45b4c7b647ac97`.
All four native manifest/sum pairs matched the independently generated
bytes, including the complete and partial pre-existing targets. Four
fresh Go verification repeats passed, four ordinary patches and four
stale explicit requests were held, all four post-proposal replans
were empty and the sum inspector reported complete coverage.
The two focused native leaf tests and two Python fixture tests passed.
Additional nested negative controls reject matching-hash nonleaf or
future-floor metadata, filename/ancestor collisions and disagreeing
old or already recorded target checksums. The final source refinement
passed focused Clippy (library, binary and four Go test targets, all
features, warnings denied). The integrated revision still needs its
ordinary complete test suite. The separate tidy reference pruned the
old version as expected; the native proposal does not enable tidy.

## Go checksum row coverage

`inspect-go-sums` accepts a JSON object with `schema` set to 1 and strings
`manifest` for go.mod and `lock` for go.sum. The schema 1 report counts
`requirements`, `checksum_rows`, `both`, `go_mod_only`, `zip_only` and
`missing`. A valid inspection can exit successfully with partial coverage.
Check `complete` to require both rows for every listed dependency.

Each requirement, including indirect dependencies, is matched by exact
case-sensitive module path and version. Older versions remain in the row
count. Each row must have a unique identity and a canonical h1 encoding of
32 bytes. The parser accepts a module directive, a numeric Go language
version, an optional three-component toolchain and literal require lines
or blocks. It accepts versioned pseudo-versions and `+incompatible`.

The language and toolchain versions must have major 1. For a language
floor of 1.24 or later, standalone and grouped `tool` directives may
name packages supplied by listed requirements. The inspector resolves
each tool against the longest declared module name on slash boundaries
after reading all requirements. Local or unmatched tools, duplicate tool
paths, empty blocks, and any `replace` or `exclude` directive hold the
inspection. It accepts at most 4,096 distinct tool paths of up to 512
bytes and 64 components each.

Run `renovo inspect-go-sums < fixtures/go-tools-sums.json` to inspect
three synthetic tool packages from two required modules. Expect two
requirements with both checksums and four rows. Tools add no independent
rows and never change the module version. This fixture uses placeholder
digests and does not establish that any command exists or can run.

The inspector checks path majors on requirements and historical checksum
rows. Ordinary module paths accept v0 or v1, plus explicitly marked
`+incompatible` releases. A final `/vN` requires a matching major of at
least two. The `gopkg.in` form uses `.vN`, including the legacy v0.0.0
prerelease exception for `.v1`. The planner and manifest editor apply the
same checks to both ends of a Go module update. They still hold migrations
to a new major of two or higher, even for `+incompatible` candidates.
See [Go module path validation](https://github.com/golang/mod/blob/v0.30.0/module/module.go).

Unsupported directives such as replace and exclude, duplicated requirements
and malformed checksums are held. Limits are 16,384 requirements, 65,536
rows, 4,096 bytes per LF-delimited line, 1 MiB for go.mod, 8 MiB for go.sum
and 16 MiB for the JSON envelope.

This report checks row coverage only. It cannot authenticate downloads,
check a checksum database proof, verify import paths in source code or
select the final module graph. It authorizes no writes. Run
`python3 -B scripts/public_go_sums.py CORPUS --binary BINARY` to compare
with the independent reader for three hash-pinned public snapshots.

### Ordinary declaration and solver-artifact boundaries

The generic manifest patch path refuses direct text replacement in
recognized npm/shrinkwrap, pnpm, Yarn, Bun, Cargo, Bundler, Pipfile,
Poetry, uv and Composer lock artifact names, including case variants.
Read-only custom extraction remains available for independent inspection,
but it does not turn a solver artifact into an ordinary editable
manifest. A custom rule cannot update a hash-protected Python
requirements/constraints file while retaining unrelated old hash
material. The explicit verified artifact paths still perform their
own complete input/output and receipt checks; they do not use the
ordinary artifact-edit path. The existing local verified Cargo/npm/Go
graph and provider matrix regressions remain separate from actual
registry or production-write authorization. Arbitrary custom lock
locations, general legacy candidate-stage provenance and unsupported
provider resolution remain separate open cases.

#### Unmodeled Composer, Python and Helm solver companions

Ordinary direct edits of `composer.lock`, `Pipfile.lock`, `poetry.lock`,
`pyproject.lock`, `pdm.lock`, `uv.lock`, `pixi.lock`, `Chart.lock` and
`requirements.lock` are held. Custom extraction can still observe these
files. Case variants and trailing dot/space basename aliases are treated
conservatively. No current explicit artifact verifier authorizes these lock
formats; the generic stage and restore paths reject direct artifact edits too.
Existing explicit verified npm/Cargo/Bundler/Go/Gradle paths retain their
separate receipt contracts. Local withdrawal remains available.

A read-only ordinary manifest plan remains available; it does **not** show
that the edited dependencies are consistent with a lock. Ordinary patch and
branch creation refuse manifest-only writes when the supplied snapshot or
actual committed base contains a related unmodeled artifact:

- `composer.json` and `composer.lock`, `Pipfile` and `Pipfile.lock`, and
  `Chart.yaml`/`Chart.yml` and `Chart.lock` use sibling ownership.
- `pyproject.toml` uses sibling `poetry.lock`, legacy `pyproject.lock`,
  `pdm.lock` and `pixi.lock`. A `pixi.toml` uses sibling `pixi.lock`.
- `uv.lock` also protects descendant `pyproject.toml` files. The pinned uv
  processor searches sibling or parent locks; until workspace membership is
  independently modeled, this conservatively holds possible ownership.
- Legacy `requirements.yaml`/`requirements.yml` with sibling
  `requirements.lock` is held as an intentional artifact-preservation
  boundary. The pinned Helm v2 manager itself has no lock artifact updater,
  so this stricter safety decision is not an equivalence claim.

Unrelated sibling directories and a descendant lock beneath an unrelated
ancestor manifest do not trigger these checks. Git directory ownership uses
exact directory boundaries, not string-prefix collisions, and the committed
base is always checked independently of the caller's snapshot or worktree.
Generic `stage-check` and `restore-local` enforce the same ownership rule;
old stale candidates can be withdrawn without attempting to regenerate them.
These guards do not implement lock solving, chart-archive regeneration,
registry provenance or independently reviewed remote publishing.

An earlier fixed native candidate accepted all six synthetic manifest-only
changes (`composer.json`, uv and Poetry `pyproject.toml`, `Pipfile`,
`Chart.yaml`, legacy `requirements.yaml`) even with corresponding committed
locks; ordinary patch, hidden-snapshot branch, generic stage and restore
all accepted. The regression tests now cover additional PDM/Pixi/legacy
Poetry and ancestor uv locks, direct custom edits, hidden committed markers,
withdrawal and unrelated-directory positive controls.

For a real offline uv boundary comparison, run
`python3 -B scripts/uv_lock_boundary_oracle.py --uv /trusted/uv --python /trusted/python --binary target/debug/renovo`
with uv 0.13.15 and the fixed metadata-only wheel fixture from the preceding
Pip hash-set preview. The script locks a two-record local project, keeps three
wheel records for each version, and checks `uv lock --locked` before and
after a deliberate manifest-only change. That stale lock is rejected without
changing its bytes; a real offline `uv lock` then updates the pinned package
from 1.0.0 to 1.1.0 and repeats byte-identically. Only local `--find-links`
metadata is read, with `--offline --no-index --no-build --no-managed-python`
and automatic Python downloads disabled. No environment/package is installed,
no package source is executed, and this local lock omits wheel hash fields.
The result is therefore not evidence of actual PyPI registry hashes, general
uv solver parity or a branch authority for uv artifacts.

#### Reviewed Cargo and Bundler companion ownership

An ordinary `patch` or `branch` invocation without independent artifact
review must not leave an existing Cargo/Bundler lock stale. Read-only `plan`
remains available for dependency discovery; the internal manifest
reconstructor also remains a pure transformation, so existing
`branch-locked`, `verify-cargo-update`, scoped graph and workspace review
paths can first construct and then authenticate their complete proposals.
The new guard only adds the ordinary CLI authorization check and an
independent immutable-base ownership check.

For `Cargo.toml`, the nearest sibling or ancestor `Cargo.lock` is the
owner, matching the pinned manager's local sibling-or-parent lookup. For a
`Gemfile`, its exact sibling `Gemfile.lock` takes precedence; if missing,
the pinned Bundler manager specifically falls back to root `Gemfile.lock`,
not an arbitrary intermediate ancestor. Unrelated sibling/descendant paths
and directory-prefix collisions are kept separate. Existing
`gems.rb`/`gems.locked` alternative ownership is not claimed by the pinned
Bundler manifest manager; the generic direct lock-name hold remains.
Case or trailing-dot aliases that make an owner ambiguous are held.

Git checks the unchanged committed tree, even when the submitted snapshot
or current working directory omits the owner. A checked local proposal may
include the actual corresponding lock in its change set; adding a different
ancestor lock cannot substitute for the nearest one. The ownership check
uses the existing bounded companion-tree inventory, with no second full
walk. Existing explicit local verified Cargo/Bundler pairs still succeed.
Generic stage and restore now hold manifest-only candidates with a known
owner; a withdrawn candidate can still be recovered without regenerating it.
Presence of a matching modified lock in a Git diff alone does **not**
authenticate release receipts or validate the lock graph. If a separately
reviewed proposal has an unchanged lock absent from the Git diff, generic
staging cannot prove that review and remains held; a future receipt-bound
staging path is a separate requirement.

An earlier fixed native candidate accepted ordinary `patch`, hidden-lock
`branch`, generic `stage-check` and `restore-local` for six synthetic cases
(root/sibling and both nested Cargo ancestor forms, root, nested root-fallback
and nested sibling Bundler). The tests preserve an independent plan, hold
those stale writes, preserve unrelated-directory positives, preserve explicit
checked Cargo/Bundler sibling proposals and reject a substitute non-owner
ancestor lock. Bundler runtime is not present in the verification environment;
its evidence is the pinned source owner rule and existing checked synthetic
lock pair, not a fresh Bundler solver comparison.

Run `python3 -B scripts/cargo_lock_boundary_oracle.py --cargo /trusted/cargo --binary target/debug/renovo`
for the offline Cargo comparison. Official Cargo 1.101.0 uses a disposable
local directory source containing two empty synthetic crate versions and
checksum metadata. `cargo generate-lockfile --offline` and
`cargo metadata --offline --locked` establish the old lock, reject a stale
manifest-only change without mutating the lock, generate the new lock and
repeat the bytes. With the native binary the same actual generated bytes
are provided as the independently reviewed candidate, rather than using a
handwritten lock. No compile/build, package code execution, external
registry, user repository or production publication is involved.

#### Additional Bazel, Conan, Swift and Devbox companion boundaries

The pinned artifact paths also include `MODULE.bazel.lock`, `conan.lock`,
`devbox.lock` and tracked filenames ending in `Package.resolved`. Until
independent artifact verification for these formats is available, ordinary
direct updates of these names are held, including custom-manager updates.
Read-only extraction remains possible. Ordinary manifest plans remain
observable but do not authorize leaving a stale artifact.

- The Bazel module manager uses sibling `MODULE.bazel.lock` for a
  `MODULE.bazel` or `*.MODULE.bazel` package file, and calls
  `bazel mod deps --lockfile_mode=update`. The native literal Bazel manifest
  subset remains smaller than the fixed manager; the alternate filename
  also receives the conservative guard if a custom rule handles it.
- Conan searches the sibling or ancestor `conan.lock` for
  `conanfile.txt` and `conanfile.py` and invokes `conan lock create`.
  The native literal manager covers text currently; a custom file rule
  still cannot leave a possible ancestor lock stale.
- Devbox uses sibling `devbox.lock` for `devbox.json`. The upstream
  operation invokes Nix/Devbox update (with `--no-install` when supported,
  otherwise a version-dependent tool invocation). No such runtime is
  invoked by this guard.
- The fixed Swift artifact updater searches the SCM's entire tracked path
  list for `Package.resolved` suffixes, including Xcode workspace paths,
  matches pins by normalized source URL or registry identity and checks
  the upgraded-from version before editing. For the supported exact
  `Package.swift` manifest basename, any such tracked lock conservatively
  holds an ordinary write until exact pin ownership and digest/revision
  receipts are independently modeled. Unlike the upstream no-digest
  fallback, a future reviewed remote source pin must attest its new
  revision; registry-form pins may legitimately lack one. This whole-tree
  hold is a deliberate safety boundary, not a claim that all Swift pins
  share the edited dependency. `Package.swift.backup` is not a supported
  manifest, and `Package.resolved.bak` is not the lock suffix.

The same committed-tree walk used for other solver companions now enforces
these additional scopes. Snapshot omission and worktree drift cannot hide
an owner; generic stage and restore both hold a stale manifest or direct
artifact change, while withdrawal remains available. Unrelated sibling or
descendant lock directories do not block Bazel/Devbox/Conan updates outside
their owner scopes; a lock from an unrelated manager does not affect an
independent manifest. The marker and supported manifest basenames are
matched case-insensitively with trailing dot/space aliases held for
portability. Actual directory ancestry respects exact path separators.

Differential reconnaissance against the earlier wave-five native binary
found six synthetic Bazel, Conan (sibling and ancestor), Swift (sibling
and separate Xcode workspace pin), and Devbox cases where plan, patch,
hidden-lock branch, generic stage and restore all accepted. Four direct
custom lock-name changes also accepted. New regression cases exercise
these boundaries, the wider fixed Bazel and Conan custom-file paths,
nonrelated directories, and a Swift backup/non-Swift manifest control.
At the coexisting native source `68c2c5bc` the official stable Rust 1.101.0
focused Nextest suite passed 58/58 across eight integration targets (one
pre-existing locked-offline worker case skipped), including the new solver
companion guards and reviewed NuGet recovery. Focused Clippy with warnings
denied, formatting and diff checks passed. The native debug executable
SHA-256 was
`e76b9538eb1678f173e83cae6d7f6a1d857c7686894eea194f95dfa05c231323`.
No Bazel, Conan, Swift or Devbox executable was available on the verification
computer, so this is fixed-source path evidence and synthetic native
write-boundary evidence, not actual solver or worker parity.

Other pinned-manager gates remain distinct. Bazel extraction may derive
registry locations from `.bazelrc` and imports; this lock guard does not
validate registry configuration or authorize the canonical BCR assumption.
Conan's upstream package identity includes the reference version and
user/channel/revision forms (for example `widget/1.2.3@_/_`), whereas the
current native literal subset has a simpler package name. Swift upstream
constraint representation can include the full `from: "1.2.3"` expression
rather than just the native inner value. Exact dependency identity and
pin-kind/version semantics for these paths need explicit comparison; the
known lock ownership hold does not implement them.

#### Bazel registry metadata is distinct from artifact ownership

The pinned Bazel extraction reads the `.bazelrc` sibling of its module
file, recursively follows permitted local `import`/`try-import` entries
(including `%workspace%` expansion), and collects `registry` options
from command entries with no named configuration. This metadata can
invalidate an assumed default BCR registry even if there is no lock file.
The ordinary native write path does not evaluate that registry configuration.
For the exact `MODULE.bazel` and fixed upstream `*.MODULE.bazel` module name
forms it therefore holds an ordinary update whenever the sibling `.bazelrc`
is present, including name aliases. This is intentionally conservative even
for a `.bazelrc` that happens to contain only other options. The ordinary
read-only dependency plan remains observable; a separately scoped canonical
BCR planning mode must check its own registry assumptions before claiming
an exact default registry result.

The committed-base check is part of the same bounded companion-tree scan,
so omitting or deleting the sibling from the supplied snapshot/worktree
cannot authorize a manifest-only branch. Generic stage and restore hold
such stale candidates and withdrawal still works. Unrelated-directory
`.bazelrc` files do not claim the module, and a direct custom edit of
`.bazelrc` itself is a configuration edit, not a direct lock artifact; it
is not prohibited by this metadata guard. Registry choice, imports and
actual Bazel artifact resolution remain independent unmodeled gates.

At native source `2da11b5d`, focused official stable Rust 1.101.0
Nextest passed 36/36 across five integration targets (one pre-existing
locked-offline worker case skipped), including the snapshot, hidden
committed registry metadata, generic stage/restore holds, withdrawal
and unrelated/direct-configuration controls. Focused Clippy with
warnings denied, formatting and diff checks passed. The fixed debug
binary SHA-256 was
`2d872cddd54821e30c6965fe7249f7a1f8b5b8ea9b488b462cb28bc4cdd61c1e`.
This verifies the native fail-closed boundary, not registry lookup or
Bazel execution.

#### Pending JavaScript manifest-only candidates and staging

The ordinary `patch` reconstruction and `branch GROUP BASE` local
manifest-only candidate contract remain available. A candidate changing
a package.json with a known canonical sibling npm, Yarn, pnpm or Bun
lock in its committed base is **pending**, not an artifact-complete
transaction. Generic `stage-check`, `github-stage` and `restore-local`
now require that exact existing sibling lock path be modified in the
candidate. The check reuses the existing bounded immutable owner
inventory, including when the submitted snapshot omits the lock.
A retained unrelated directory lock cannot satisfy this requirement.

No user action is needed to leave an existing local pending candidate
untouched. Withdrawal remains independently available, and the original
recovery ref is retained if ordinary restoration is held. To proceed
with staging, construct a reviewed paired candidate from the same
approved base, or replan if the base moved, using the applicable
verified npm/Yarn/pnpm/Bun or workspace operation. This prevents a
known unchanged stale companion from being treated as complete.
It is **structural changed-path coverage only**, not a proof of semantic
lock consistency or independent archive receipts. Existing generic
paired/mixed/shared npm workspace paths retain their documented scope;
separate lock-only receipt authority and generic legacy provenance
remain open. Artifact-free manifest candidates remain stageable.

The synthetic baseline reference on exact native SHA-256
`0ee421809d17295d7e50872cd7c84e37b3601fc5493034f6c53a36c05bb018b0`
accepted all eight ordinary npm/Yarn/pnpm/Bun complete/hidden-snapshot
pending branches for stage and restore with unchanged old lock bytes.
No real repository or remote publication was used. Reproduce:

```sh
python3 -B scripts/node_pending_companion_oracle.py --binary OLD_BINARY --legacy
python3 -B scripts/node_pending_companion_oracle.py --binary NEW_BINARY
```

The new candidate should preserve local patch/branch and withdrawal,
but hold stage and generic recovery with the explicit diagnostic
`pending JavaScript manifest requires paired lock verification`.

For generic recovery of same-directory JavaScript manifest/lock pairs,
both raw Git modifications must retain their exact regular-file modes
and change the blob identity. Deletion, symlink replacement, and a
mode-only lock change cannot stand in for a regenerated lock.
Withdrawal remains available. Unrelated recovery modes are unchanged.

The same regular-content qualification applies to the existing
shared-root npm workspace waiver: changing child manifests cannot
be justified by deleting, linking or changing only the mode of the
root package-lock.json. Verified shared-workspace modifications retain
their existing successful stage and recovery contract.

Final exact urgent native evidence: official Rust 1.101.0 Nextest
**769/769 pass**, 14 skipped across 13 binaries, targeted Clippy
`-D warnings`, fmt/diff all pass. Immutable executable SHA-256
`3da449530275d70590e54586c268c7320f00410cddd740dbaca2fb11334f8c10`.
The independent standalone driver replayed the same eight actual
synthetic complete/hidden snapshots against this executable:
8/8 pending patches and local branches accepted, stage/restore held,
withdrawal accepted, original lock/HEAD and recovery refs preserved.
Rust integration also covers both Git object formats (16 pending cases),
hidden working-tree lock removal, unrelated/no-owner positives, exact
reviewed npm paired stage/restore, all three non-content-change raw modes
at both same-directory and shared-root scope, and existing mixed
npm/Cargo/Bundler, npm workspace, Yarn/Bun/pnpm/core Git fixtures.
No real repository or actual remote publication was used. Rejected
existing pending artifacts require a reviewed paired regeneration
before publication, not any action merely to retain the local candidate.
#### Explicit reviewed standalone npm lock-only local candidate

The read-only `verify-npm-lock-only GROUP BASE` response remains an
exact replacement map containing only the updated package-lock.json.
Distinct `branch-npm-lock-only GROUP BASE` consumes the very same
reviewed old/new artifact receipts and graph-preserving selected
resolution proposal, then binds both exact committed input blobs and a
closed portable standalone root roster. It creates a content-addressed
private-index local candidate whose **only modified path is the lock**;
the immutable manifest is checked, remains byte-identical and carries
no new policy or package execution authority.

`stage-check-npm-lock-only GROUP BASE TREE COMMIT` performs read-only
inspection of the exact candidate after rerunning the entire review and
closed committed roster; both candidate blobs are read. It reports
`publication_authorized: false`. `restore-npm-lock-only` uses the same
review and exact candidate bytes before compare-and-swap recovery.
Withdrawal remains the existing local operation. No runtime worker,
external source, GitHub approval or production publication is granted.

Generic `stage-check`/`github-stage` and `restore-local` now hold
package-lock-only candidates without a changed same-directory manifest
(or the existing root shared npm workspace transaction with modified
member declarations). This is an intentional conservative difference:
generic Git identities alone cannot reestablish the reviewed resolution
receipt. Use the explicit typed local path above for reviewed lock-only
inspection/recovery. Existing paired and shared workspace paths retain
their original contract; no generic remote authorization is introduced.

The existing fixed actual npm 11.21.3 inert lock-only comparator can
also compare the selected typed local branch and recovery operations
with its actual generated old/new lock bytes:

```sh
python3 -B scripts/npm_lock_only_artifacts.py --npm FIXED_NPM \
  --binary RENOVO --review-binary RENOVO
```

Run this within the isolated private loopback-only reference runtime.
The new typed comparison uses separate disposable SHA-1 and SHA-256 Git
repositories, not the solver's temporary project, and checks the exact
canonicalized reference lock and untouched manifest, stale-receipt
holds, generic stage/recovery denial, withdrawal, exact typed recovery
and idempotent retry. The existing separate frozen synthetic package
installation remains inert, with no scripts, external registry,
repository or publication authority.

The standalone official npm 11.21.3 archive was independently pinned
to SHA-512
`sha512-5Cf+jE+XctbhH/zjOOqXC+ity7eec/Tkk4Ql38tf6w+1htp2wYPHmE4c1R1Es3DY227Ac14+SLrlYJwkBicbTg==`,
SHA-256
`ee5fc68e724c4bdba38db9d96d9c661d4e736e4be7001ae44d2fbbaa52159514`
and 3,023,371 bytes. The safe extractor
`scripts/npm_lock_only_tool_pin.py --archive ARCHIVE --destination NEW_DIR`
admitted exactly 1,944 regular members (12,305,084 expanded bytes),
with exact path uniqueness, no directory aliases, traversal, symlinks
or special modes; file roster SHA-256
`252b665287d53f50882aeec36d05f2a8d4177c4508be09698187d07e0f18b83b`.
No npm install or lifecycle invocation was used to bootstrap the tool.
The independently verified fixed official Node 24.22.3 distribution
then reported Node v24.22.3 and npm 11.21.3 from the extracted CLI.

Final exact native verification (official Rust 1.101.0): targeted
Nextest **759/759 pass**, 14 skipped across 15 binaries; Clippy
`-D warnings`, fmt and diff passed. Native executable SHA-256
`0ca06c5bc31b4bab04b9126713da398929ea267fcae8019eb414598964519474`.
The exact pinned npm11.21.3 tool, official Node24.22.3 and fixed
CPython3.12.16 ran the independent actual comparator from a verified
fresh network/mount/PID namespace with only private loopback routes,
caps dropped, no inherited environment credentials or mounted host
workspace/trust paths, and only read-only trusted tool/source mounts:

```sh
python3 -B scripts/npm_lock_only_private_reference.py \
  --archive FIXED_NPM_TGZ --npm-root CHECKSUMMED_EXTRACTED_NPM \
  --node PINNED_NODE --python PINNED_PYTHON --binary RENOVO
```

Actual private solver update selected two compatible caret/tilde records
and retained one unrelated record; one native lock-only output matched
byte-for-byte after existing synthetic locator normalization, one stale
input held, both advisory replans became unchanged, and one frozen
install validated only inert metadata with scripts disabled. The typed
local comparator independently used that actual derived receipt in
both SHA-1 and SHA-256 disposable Git repositories: exact local
branches 2, unchanged manifest bytes, generic stage/restore holds 4,
wrong receipt holds 6, exact typed withdrawal/recovery/idempotent
retry. No external registry, real repository publication, credentials
or package code execution. This remains bounded independent reviewed
layer coverage, not unrestricted npm graph or remote authority.

#### Actual standalone Cargo default-caret lock-only witness

A bare Cargo three-component version such as `"1.0.0"` denotes
Cargo's default caret range, unlike exact `"=1.0.0"`. The existing
flat/graph direct edit verifier requires the selected old locked
version to equal the declared version and reconstructs a changed
manifest as well as the lock; it is not a lock-only authority.

The independent fixed Cargo 1.101.0 and rustc 1.101.0 tool binaries
(SHA-256
`94932ba64f36893d35c9045b92e0e2412dd99f2d088af9398e5e44bbb347278b`
and `f7e796f38a878f4be6f05a8cea03f77e5eee535c0a0746589d6f93d1a534526b`)
were exercised in new user/network namespaces with only an inactive
loopback and no external route. An independently generated metadata-only
local Cargo directory source first contained only the inert leaf
1.0.0; then the 1.1.0 fixture was added. Official
`cargo update --offline -p fixture-leaf --precise 1.1.0` changed
the exact lock bytes with the bare manifest byte-identical. Both
old/new `metadata --offline --locked` checks accepted, and a repeated
update preserved exact bytes. No build or registry request occurred.

With exact `=1.0.0` the same precise command returned success/no-op,
preserving the original locked 1.0.0 bytes; putting the independently
generated 1.1.0 lock at that exact declaration instead caused
`metadata --offline --locked` to reject without changing the lock.
The exact flag therefore cannot be inferred from a successful Cargo
exit code. Two independent raw source/lock/receipt captures were
identical, SHA-256
`c579b55fccecb9a2f24ec27bc14d103ba83b50d397189a67af4f726d9f0f5d57`.

```sh
python3 -B scripts/cargo_lock_only_caret_reference.py --cargo FIXED_CARGO \
  --rustc FIXED_RUSTC --check-capture tests/support/cargo_lock_only_caret.json
```

This is a bounded actual solver/source observation, not existing native
lock-only publication, unrelated workspace/control authority, general
Cargo range parity, or remote staging.

#### Generic Cargo lock-only stage and recovery ownership

The independently verified standalone bare-caret local route provides an
explicit receipt-bound alternative to generic lock-only stage/recovery.
The generic gate now requires every changed canonical `Cargo.lock` to be
the nearest committed owner of at least one changed canonical
`Cargo.toml`. This is the converse of the existing owner-completeness
guard. The workspace root lock may be owned by a changed member manifest,
but an unrelated lock, an alias, or an outer root lock hidden by a nearer
owner does not qualify. Recovery additionally counts only actual
modifications of regular content with unchanged Git file mode for both
the owner lock and its corresponding manifest; a deleted, linked, or
mode-only file is not regenerated. Generic withdrawal remains available
and reviewed stage/recovery with the full lock-only receipt remains
available. The guard does not prove any generic lock content authentic,
and does not expand remote authorization. Existing paired, multi-manager
and unrelated non-Cargo operations retain their prior paths.
