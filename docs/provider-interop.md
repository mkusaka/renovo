# Independent provider interoperability

The Linux [integration test](../tests/protocol_interop.rs) runs a
[Python standard-library peer](../tests/support/provider.py) against the
[version 1 Rust client](protocol.md) and the real `check-provider` command.
It tests the opposite direction from the Python client in `scripts/wire.py`.

Use `cargo nextest run --locked --test protocol_interop` on a disposable
Linux runner with `/usr/bin/python3` and executable temporary storage. Local
builds should use the repository's Ohm Rust environment and mold. The test
copies the fixture into a temporary directory with owner-only execute
permission. It invokes the interpreter in isolated mode without loading
site packages. Inputs are synthetic and require no credentials or network.

## What the checks establish

- The peer verifies the request envelope, operation fields and invocation
  argument. It requires an empty working directory and checks that the
  supervisor's test variable, home and search path are absent.
- The client negotiates a reordered operation list, sends a manifest larger
  than a typical socket buffer and accepts a pretty-printed UTF-8 reply
  delivered in chunks. Native and Python results must agree on extraction,
  sorted metadata and an edit preserving CRLF and non-ASCII text. A stale
  edit yields a correlated domain error. The next call still succeeds.
- The supervisor compares two sequential edits within one group. It emits
  counts on success and withholds the report if the peer adds one space.
- A future response schema, a nonzero exit after a valid response, and a
  process that closes the socket before sleeping all fail. The deadline
  covers child exit even after a complete response and EOF.

The Python peer handles only these synthetic npm shapes. It is a test
fixture and must never process real manifests or select an executable from
repository configuration. These checks do not demonstrate schema 2 support,
general npm compatibility, filesystem confinement or descendant cleanup.

## Python requirements example

[provider_requirements.py](../examples/provider_requirements.py) implements
all four v1 operations without importing Renovo. The second pair of tests
selects `requirements.txt` and `requirements.in` from the
[provider matrix](../fixtures/provider-matrix.json) and checks the
[PyPI page](../fixtures/registry-matrix.json) through the independent peer.
The supervisor's `check-provider` result must report two manifests, two
dependencies, one group, two edits and no custom dependencies. The separate
release page check matters because `check-provider` receives a release map.

A separate grouped test covers `requirements-dev.txt`, `ci/requirements.test.txt`
and `ci/requirements_py312.txt`. The text filename profile permits a single
suffix of ASCII letters, digits or underscores after a dash, dot or
underscore. It remains narrower than Renovate's complete file selection.
Two files repeat one package pin. The expected update preserves extras,
CRLF and an old version in a comment. The second pass must have zero edits.
Hash flags anywhere in a source, including comments, block both extraction
and editing in this example. The peer cannot authorize lock regeneration.

For a standalone check on Linux, review the example and run the following
from a trusted Renovo source tree. The repository file requires no executable
bit. The temporary copy is private to the current user.

```sh
(
  set -eu
  work=$(mktemp -d)
  trap 'rm -f "$work/peer"; rmdir "$work"' EXIT
  install -m 700 examples/provider_requirements.py "$work/peer"
  target/release/renovo check-provider "$(realpath "$work/peer")" <<'JSON'
{"config":"{}","files":{"requirements.txt":"sample[cli] == 1.2.3 # keep\n"},"releases":{"pypi:sample":["1.2.4"]}}
JSON
)
```

The peer handles literal `==` pins with canonical three-part versions,
optional extras, markers and comments. It preserves markers as text without
evaluating them. It rejects duplicate normalized names, includes, unsupported
lines and stale or non-increasing edits. A release needs at least one
non-yanked file. Non-triple releases reject the entire input. This covers
a constrained subset of requirements syntax and PyPI data. Project identity
and metadata origin remain the supervisor's responsibility.
The peer validates all PyPI metadata, including fields ignored by the
selector. It rejects duplicate decoded keys, non-finite numbers, unpaired
surrogates and nesting beyond 127 containers.

The peer limits both frames to 16 MiB and each manifest or metadata body
to 1,048,576 characters. It limits manifests to 16,384 newline characters
and 4,096 pins. No interpreter is selected by an incoming request. It
does not install dependencies, access registries or authorize edits.

The independent decoder rejects malformed envelopes, duplicate names,
negative zero in unsigned fields and incorrect nested shapes before schema
negotiation. After negotiation the peer checks the common v1 path rules
before applying its stricter requirements filename policy. The Python
suite checks the same 128 field combinations as the Rust decoder. It
also runs the sixteen process boundary cases and checks full-width IDs
on invalid edit paths.

## Historical GitHub Actions checks

Use the [hash inventory](../fixtures/public-actions-history.json) to stage
the workflow at each listed revision under `CASE-after/PATH` and its first
parent under `CASE-before/PATH`. Each case key includes the public repository
name under `mkusaka` followed by its pull request number. Preserve raw bytes.
Only the trusted Renovo CLI and [helper](../examples/provider_action_history.rs)
are executed. The checks do not run the workflows or contact GitHub.

```sh
cargo build --locked --bin renovo --example provider_action_history
python3 -B scripts/public_actions_history.py "$SNAPSHOTS" \
  --binary target/debug/renovo --helper target/debug/examples/provider_action_history
```

- Trending PRs [374](https://github.com/mkusaka/trending/pull/374) and
  [379](https://github.com/mkusaka/trending/pull/379) each contain three
  short action tags. The script compares a narrow independent text scan with
  native extraction and runs the CLI against itself through `check-provider`.
  Supplying the two revisions' observed tags under explicit loose versioning
  yields one byte-identical workflow patch per case and empty follow-up plans.
  Both revisions go through the peer, which must report zero edits after
  the update.
- Ghactivity PRs [477](https://github.com/mkusaka/ghactivity/pull/477) and
  [487](https://github.com/mkusaka/ghactivity/pull/487) each change two
  annotated CodeQL subpaths. A separate text check confines the historical
  change to those two SHAs and labels. Even with a synthetic newer tag,
  ordinary extraction, planning and peer comparison must return no
  dependencies, update groups or edits on either side. The helper applies the existing annotated
  digest editor in memory to `init` and then `analyze`, rebinding the second
  edit to the intermediate bytes. It outputs only the completed workflow's
  SHA-256. Both checksums match the recorded results. Applying the original
  approval to the new source must fail without output. The same command
  replays ten [lifecycle controls](lifecycle.md#historical-github-actions-checks)
  per Ghactivity PR against the CLI, binding the observed check runs to
  each head. Only simulated open and approved inputs can pass. The 21
  additional [SCM controls](github-scm.md#historical-ownership-controls)
  per PR inspect ownership, target identity, missing publisher records
  and safe withdrawal of an obsolete group. In the aggregate replay
  these controls belong to `actions`. The `lifecycle`
  stage separately checks synthetic GitHub and offline GitLab inputs.

These are historical target-assisted replays. They do not discover releases,
authenticate upstream commits, infer a tag's target or grant publication.
Digest substitutions use the dedicated library API outside protocol v1.

## Historical Docker image checks

Run `python3 -B scripts/public_docker_history.py "$SNAPSHOTS" --binary target/debug/renovo`
with the [CircleCI image inventory](../fixtures/public-docker-history.json)
staged using the same directory convention. Circli PRs 75, 77 and 212 each
change one monthly image tag. Both Docker and Docker calendar policies
must select the recorded target, reproduce the exact source bytes and
report one edit before the update and none afterward through the peer.
The six cases use only observed tags and cannot establish parity on
unusual registry labels.

## Upgrade and rollback checks

Run `python3 -B scripts/peer_matrix.py "$OLD" "$NEW"` on two independently
trusted executables. The script uses the current mixed and provider fixtures
to compare extraction and intermediate edits in each direction. Each
provider first receives a capability request with the maximum unsigned
64-bit ID, followed by a future-only schema offer that must be rejected
with its own ID. Capability order can differ. Missing, extra or duplicate
operations and a different frame limit fail negotiation. The script sends
all registry fixtures with a schema range of 1 through 2 and distinct
high IDs. It requires integer correlation fields, schema 1 and matching
version strings. It records both executable digests. Any error stops the
check.

Local builds at revisions `54d380b` and `20fca13` agreed on 125 edits and
88 registry responses per direction. CI checks debug against the extracted
release executable at one revision. This detects build-mode differences.
Keep the previous verified executable for cross-revision testing. The
public fixtures do not establish equivalence for private policies or
arbitrary manifests.

## Direct Renovate npm peer

Prepare the pinned, isolated source tree from the reference guide and run
`python3 -B scripts/renovate_peer.py "$work" --binary target/release/renovo`.
The harness checks the upstream archive and TypeScript files, creates a
temporary executable and runs the normal Rust `check-provider` command.
The peer uses Node.js 24 with read access limited to the prepared source
tree. The supervisor supplies the synthetic grouping snapshot, without
credentials, repository scripts, network access or a write operation.
Each call starts a new process. No third-party code ships in the Rust CLI.

Before importing a manager, the bridge awaits Renovate's logger initialization
with `LOG_LEVEL=fatal`. The first extraction otherwise writes an initialization
warning to stderr. Strict wire comparisons still reject any diagnostics on
valid frames. Metadata and negotiation requests do not load the logger.

The pinned npm extractor and dependency editor operate on a single
package.json with ordinary dependency sections. The bridge maps plain
names directly, without the repository-wide manager normalization pass.
In the local trial that larger import exceeded the shared 60-second
deadline under load. The focused import completed five extractions in
one manifest and four edit comparisons across two groups in 19 seconds.
For direct edits the synthetic peer accepts three decimal components
with up to 15 digits each, optionally preceded by a caret or tilde. A
replacement may repeat the current operator or leave it implicit. The
peer re-extracts every resulting declaration to check the selected
replacement and all unchanged pins. Six requests compare the peer and
native wire responses for both operators, operator changes, an empty
target, a dist-tag and an alias replacement. The separate range and
alias oracles continue to cover planning behavior.

The alias profile accepts an existing literal `npm:package@version` in
dependencies or devDependencies when the pinned extractor reports the
same alias, section, registry target and exact or simple range. The
wire name is the registry target. The pinned editor receives both names.
Re-extraction verifies that the local key, alias flag and target survive.
Ambiguous edits and changes to the alias target fail. The paired fixture
`fixtures/npm-alias-profile.json` mirrors `tests/npm_alias.rs` with two
scoped/unscoped directions, decoy releases for local keys and CRLF.
It checks caret and tilde bumps and a zero-edit repeat.

Two package manager profiles pair an ordinary pin with a root
`packageManager` for Yarn 4 or a `devEngines.packageManager` object
for pnpm. The bridge checks the exact tool name, three-part version,
section and registry package against the pinned npm extractor. Modern
Yarn uses `@yarnpkg/cli-dist` while its declaration still uses `yarn`.
Re-extraction rejects changes across the Yarn registry boundary and
changes to `onFail`. Only one tool declaration is allowed. Runtime
objects, arrays, checksums and ranges are outside this profile.
No package manager or Corepack process runs.

The separate metadata probe checks a local npm inventory decoder against
the Rust CLI. The Python launcher rejects duplicate keys anywhere in the
page, non-finite numbers, malformed rows, conflicting version fields and
blank, oversized or control-bearing release names. It orders names by
Unicode scalar value, matching the Rust UTF-8 ordering. Inventory retains
deprecated entries. Public registry policy and identity checks belong to
the separate authenticated lookup path. No HTTP datasource or manager
module runs for this operation. The pip-only peer rejects it.

Four more local decoders compare fixed pages against native release
inventory. Crates require an explicit boolean yanked flag. RubyGems
permits a missing flag. PyPI requires at least one available artifact and
validates every artifact, even after finding a usable one. NuGet accepts
a list of version strings. A malformed row rejects the complete page.
These probes have no registry connection and do not exercise upstream
manager code.

Docker accepts plain tag lists, Hub-style result rows and Quay-style tag
objects with an explicit boolean pagination flag. The operation inventories
one page. It does not infer completeness or preserve planning order. Go
module lists accept LF or CRLF and a final unterminated version, require
the v prefix and reject malformed SemVer identifiers or an empty line.
The Go decoder scans at most 512 characters plus a CRLF per row and
keeps only distinct versions. Accepted Go versions are ASCII.
All inventory responses sort and deduplicate the validated names.

A stale original version must be rejected without emitting edited content.
The peer is for these synthetic fixtures only.

The Linux launcher enforces a 16 MiB envelope, unique fields and integer
schema bounds before importing a manager. It negotiates every inclusive
range containing v1 and replies with `unsupported_schema` otherwise.
The launcher answers `describe` locally. Neither negotiation nor metadata
inventory starts Node or requests manager filesystem access.
For manager requests an anonymous in-memory file on stdin carries the
normalized frame into Node. The launcher represents the unsigned 64-bit ID as decimal text
internally. Node emits the original exact JSON number without converting
it to a floating-point value. No request data enters arguments or the
environment. The reference driver runs 18 strict `wire.py` cases on both
peers. The 15 baseline cases include IDs near the unsigned maximum.
Three more require the same rejection of unknown fields. A negative
zero token in any of the three unsigned fields must fail before schema
negotiation, even though Python normally decodes it as integer zero.

Another sixteen exchanges per peer isolate record shape and error order.
Fourteen malformed frames must exit with status 1 and empty stdout. They
cover positional envelope, request, update and dependency records, duplicate
decoded keys, invalid schema bounds, malformed requests despite a schema
conflict, and extra input after a valid object. The launcher must be silent
and the CLI must emit only its fixed invalid-request diagnostic. The two
well-formed frames contrast an unsupported schema and a negotiated invalid
path with the same malformed manifest. Neither requires manager access.

Local Node 24 tests use synthetic npm and pip modules. They cover the
wire cases, zero ID, 15 malformed frames, writable scratch scope and
stale edits. Only the isolated reference run exercises pinned Renovate.

The [process recovery contract](protocol.md#process-loss-during-a-comparison)
is opt-in. The Python fixture records request hashes in its disposable
directory to verify that a lost edit is replayed unchanged. A second loss
in another operation aborts the audit even if the first replay succeeded.

### Mixed npm and Cargo comparison

The mixed edit fixture puts the two native managers in one group. The
pinned npm bridge admits the fixture's simple name and numeric version
fields and requires both to remain unchanged after every edit. The worker
receives no scratch grants for npm requests. A Cargo extraction can read
the disposable project. Only an edit matching the Cargo manager and crate datasource may also
write its Cargo.toml. The same operation and identity checks apply to
the separate pip launcher.

The peer must report four edits across two files and one group. The driver
checks the complete offline patch against the pinned, hash-bound reference,
then requires zero edits on those updated bytes. The synthetic launcher
test inspects Node's file permissions in each operation and checks the Cargo
write survives npm metadata and dependency edits unchanged.

### Read-only Bun runtime peer

The runtime comparison pairs `.bun-version` and a `package.json` development
dependency on the npm package `bun`. The pinned runtime manager reports
`Bun` as a display name and `bun` as its package name. The bridge uses the
latter for the wire identity and checks the manager, datasource and
current pin before accepting the pinned npm versioner's replacement.
It accepts only canonical three-part numbers with LF, CRLF or no final
newline, and rechecks the new value through the runtime extractor.

The shared `fixtures/bun-runtime-profile.json` checks both edits against
one release entry. The package's own version and a held npm dependency
stay unchanged. The repeat pass emits no edits. No lock is present in
this fixture. Bun lock-aware package manager checks run independently
in `scripts/bun_oracle.py`.

### Bun manager selection across the wire

A second comparison uses the two-package lock fixtures and verified
synthetic receipts from `scripts/bun_oracle.py`. The supervisor enables
only Bun, identifies its sibling lock, then restores the original npm
identity for the single-manifest peer. The peer checks that the package's
boolean `private` field stays unchanged. The grouped manifest must equal
the pinned Bun manager's captured output. The caller supplies the updated
lock independently for the zero-edit repeat.

The read-only launcher accepts up to two operator-approved lock digests.
An exact `bun.lock` match returns an empty declaration list before Node
starts. Unapproved bytes and lock edit requests fail. No lock contents
are embedded in the launcher. This checks manager selection and manifest
edits. The single-file peer does not parse, regenerate or authorize locks.

### Direct Cargo edit check

The same script starts a separate Cargo peer on a two-dependency slice of
the mixed edit fixture. The pinned Cargo extractor and `doAutoReplace`
recheck an exact requirement and an inline table after each edit. Upstream
writes the candidate before parsing it again. The initial read-only trial
therefore failed. Only the Cargo launcher grants Node write access to
`Cargo.toml` in the empty per-request directory. The loader reads from
the pinned tree. Each edit must match both the temporary file and the
native output, including comments and unrelated features. The npm peer
retains its read-only filesystem policy. This fixture does not run Cargo,
create a lockfile, contact a registry or evaluate repository code.

The alias case in `fixtures/cargo-alias-profile.json` includes a renamed
build dependency, a Unix target requirement and a held dev dependency.
The wire name is the registry crate (`compiler`). The pinned updater
receives both that name and the declaration key (`local`). An ambiguous
edit identity, a skipped dependency or a custom registry is rejected.
The native and process checks compare the complete grouped patch,
including the package version, and verify zero repeat edits.

### Direct Go module edit check

The read-only launcher also checks one synthetic go.mod with two direct
requirements in a block. The pinned Go manager extracts the current lines
on each request and applies two patch updates in planner order. Renovo
compares the complete text, including indentation and a retained comment.
The probe grants no filesystem writes and runs neither Go nor a resolver.
It covers neither module path changes nor go.sum authentication.

A second fixture combines a `go 1.24` language floor, a single direct
requirement and two indirect requirements in a block. All three modules
start on the same version. The peer excludes only the language floor
from the dependency list and preserves the manager's original line
numbers. The native planner disables indirect updates and explicitly
enables one by name. The first comparison requires three dependencies,
one group and two byte-identical edits. A second run with the expected
pins requires zero edits while the other indirect module stays unchanged.
The `gomod_mixed` report lists those two results in order. Duplicate
module names, multiple language floors and replacement directives are
outside this peer's comparison scope. The separate manager rules oracle
covers upstream grouping and enablement policy.

### Read-only NuGet XML peer

The direct peer compares a synthetic `App.csproj` and
`Directory.Packages.props` with a single item group each. It accepts only
the fixture layout with an `Include` name and a literal three-part
version. The original fixture uses a `Version` attribute on
`PackageReference` or `PackageVersion` respectively.
These are bare versions under NuGet rules. The comparison does not assert
an exact restore constraint. The pinned extractor walks XML with a stack.
The bridge joins by unique package name and projects declaration order.
Case-insensitive collisions and unexpected dependencies fail the check.

The [asset fixture](../fixtures/nuget-assets.json) compares child and
attribute versions, a central
`GlobalPackageReference` and asset metadata. The bridge accepts only
literal private assets set to all and one fixed include-assets list.
It does not compute transitive visibility. The bridge rejects conflicting
version sources, conditions and variable substitutions. Both the native
planner test and the pinned comparison require the same complete patch.
It must preserve the retained version,
the project CRLF bytes and the central file's absent final newline.
The expected second-pass inventory has three dependencies and zero edits.

Renovate supplies extraction and NuGet's `bump` version calculation. The
bridge substitutes the selected literal in memory and requires a second
upstream extraction to confirm all names and versions. This does not run
the upstream file writer, MSBuild, restore or any network client. Renovo
checks the entire text after each edit. The `nuget` report must show three
dependencies, one group, two edits and zero edits on the expected updated
files. A second reference with the same initial version stays unchanged.
Variables, bracket ranges, version overrides and discovered lockfiles
are rejected. A v1 frame cannot establish sibling lockfile absence in a
real checkout. The native workspace and publication gates remain required.

### Read-only mise node selectors

The pinned mise manager maps a primary `node` tool to
`node-version:node` with role `tools`. It also treats the first entry of
a longer array as primary. Renovo leaves multi-entry arrays unchanged.
The new native structured profile requires `node` as the only tool in
a tools-only document and an exact numeric triple. It accepts a
version-only inline table or a singleton array of a string or that
table. Explicit selector options, task definitions and escaped versions
stay outside the profile. Conflicting node and nodejs keys are rejected.

`fixtures/mise-profile.json` groups two selectors in separate files.
The read-only bridge checks the pinned extractor before and after
substituting one quoted value and verifies that it reports no lock.
The operator's source directory must have no entry at the fixed empty
probe location. No config, lock or task is written, read from a
checkout, installed or run. Independent native checks cover byte
preservation and holding possible lock owners.

### Mise manifest companion checks

Mise can consult a sibling `mise.lock` or a shared ancestor lock, including
`.config/mise.lock`. Renovo has no native verification for that graph.
For `mise.toml` and `.mise.toml` edits, a possible owner holds the group
before reconstructing or checking a manifest patch. The Git publisher
also scans the approved revision for omitted companions during proposal
creation, staging checks and restoration. Withdrawal remains available.

These checks use exact directory boundaries and compare the lock basename
case-insensitively. Without evaluating monorepo settings, a parent lock
can conservatively hold an independent descendant. A lock in a sibling
subtree has no such effect. Neither the worktree nor a single-file
provider request can establish lock absence in the approved revision.

### Read-only pre-commit repository pins

`fixtures/precommit-profile.json` enables pre-commit explicitly with
`:enablePreCommit` and groups a GitHub and a GitLab hook by the
`repository` declaration type. Native matching accepts public HTTPS
host literals with slash-separated names and an optional `.git` suffix.
The tag datasource comes from the host. GitLab subgroups are supported
with supplied release data. The live GitLab CI include route does not
authorize a pre-commit lookup.

The bridge accepts two literal repositories on distinct hosts, each
with a single hook ID. The pinned extractor must agree with the
repository identity, role and revision before and after each local
literal substitution. No hook runs and no repository is fetched.
The fixture uses distinct names because publication still rejects two
edits with the same manager, file and package name. Separate native
checks cover identical names and tags on different hosts.

### Read-only GitLab CI project includes

A top-level `include` may use a single block mapping with a project,
a literal file and a full numeric ref, or the existing list form.
A mapping with extra keys, a file list, traversal or a dynamic ref
does not select a declaration. The native planner binds the
`repository` role to the original `gitlabci-include` project and ref.

`fixtures/gitlab-include-profile.json` enables the include manager alone
and groups a mapping and list from two manifests by role. The pinned
extractor supplies the project identity and replacement template. The
bridge accepts a quoted full tag in a fixed layout, renders the ref
only and rechecks the result. A repeated tag in a comment must stay
unchanged. No repository or registry request is made.

### Read-only GitHub Actions peer

`fixtures/actions-peer-profile.json` pairs two action steps with a reusable
workflow. The comparison uses the pinned GitHub Actions extractor,
versioner and replacement template. Each declaration must match its
repository, role, tag and exact quoted or bare reference. The workflow
subpath stays in the template. The registry key is the owner/repository.
The bridge checks the rendered replacement against that one source span,
then re-extracts all three declarations. A package rule holds checkout.
The quoted action and reusable workflow change together, then a repeat
must produce no edits.

This profile accepts a fixed block layout with full `vX.Y.Z` tags only.
It excludes digests, branches, expressions, shell steps and extra
metadata. The harness supplies a missing-lock result in memory, so the
manager does not read repository files. The peer has no write grant,
makes no network requests and never runs workflow code. Separate Actions oracles cover
runner labels, container images, services and runtime inputs.

### Offline npm tools in GitHub Actions

The [tool comparison](../scripts/actions_pnpm_oracle.py) supplies each
literal action input to the pinned Actions extractor and npm versioner.
The Git reference and the tool pin are independent. A lowercase full
commit ID stays untouched.

| Action | Input | Offline release key |
| --- | --- | --- |
| `pnpm/action-setup` | `with.version` | `npm:pnpm` |
| `oven-sh/setup-bun` | `with.bun-version` | `npm:bun` |
| `biomejs/setup-biome` | `with.version` | `npm:@biomejs/biome` |
| `cloudflare/wrangler-action` | `with.wranglerVersion` | `npm:wrangler` |

The native scanner accepts a decimal major, quoted major.minor or
three-component release. Each profile checks an unchanged major line,
a major update, a quoted two-component label and a full pin. The
[tests](../tests/actions_pnpm.rs) check unrelated keys and unchanged
action references. These inputs use offline release catalogs. They
do not grant the workflow manager access to npm credentials.

### Terraform public registry addresses

The [Terraform comparison](../scripts/terraform_types_oracle.py) exercises
the same local provider key with `hashicorp/aws` and
`registry.terraform.io/hashicorp/aws`. The pinned extractor must agree
on the package and declaration name and identify the public registry for
the qualified form. Both patches keep the source text intact. Only the
literal version changes.

The explicit form is limited to lowercase namespace/type pairs at the
exact hostname. Ports, alternate hosts, paths with extra components and
the legacy `terraform-providers` namespace are outside this profile.
The legacy namespace uses a different upstream endpoint and is also
excluded when the hostname is omitted.
A module source may select a subdirectory, for example
`example/network/aws//modules/peering/v2`. The package remains
`example/network/aws`. Only the version literal changes in the patch.
Each subdirectory component must contain only ASCII letters, numbers,
underscores or hyphens. Empty components, traversal, interpolation,
queries and host-qualified module paths are outside the profile.
Lookup permissions are unchanged.

### Terraform provider lock ownership

Pinned Renovate looks for `.terraform.lock.hcl` in the manifest directory
and its ancestors. For `.tf` and `.tofu`, a possible owner blocks
manifest-only provider changes until a lock update can be verified.
A sibling directory cannot claim the file. Both supplied files and
the Git base tree are checked, even if the caller omits a tracked lock.

Read-only extraction may still observe a configured custom manager's direct lock-file declaration. An ordinary plan, patch, branch, staged candidate or restoration cannot edit that reserved lock basename directly; direct custom text replacement is not reviewed lock verification.

The provider lock does not directly pin the CLI or module declarations.
For a locked file in a proposed commit, every byte outside recognized
CLI and module version spans must remain identical. A combined update
that also changes the provider or another field stays held. Staging and
restoration repeat this check, and withdrawal remains available.
The comparison is bounded to 256 independent literals per locked file.
It does not verify a transitive module graph or execute Terraform.
The separate [reviewed filesystem-mirror provider lock proposal](lockfile.md#reviewed-terraform-mirror-provider-lock-proposal) reconstructs a bounded h1-only lock from a complete independently reviewed platform roster without lifting those ordinary writing holds.

### Offline Terraform CLI version

A root `terraform` block in a `.tf` file may contain one exact
`required_version` literal. The registry identity is
`github-releases:hashicorp/terraform` and its role is `required_version`.
The offline catalog uses bare stable numeric triples. The comparison
enables the Terraform manager explicitly and checks the pinned HashiCorp
versioner's result alongside the module and provider groups.

Version constraints, expressions, nested blocks, prereleases, duplicate
requirements and `.tofu` files cannot select a CLI edit in this profile.
The Terraform manager does not receive a GitHub lookup grant.

### Pinned Dockerfile peer

A read-only launcher compares two explicit image tags on distinct names
with identical initial versions. The first image defines the build stage,
the second defines the final stage, and a fixed COPY instruction references
the build stage. The pinned extractor must agree on the roles, image names,
tags and replacement spans. The bridge renders the upstream template and
requires exact re-extraction of both stages after each in-memory edit.

The first comparison expects two dependencies, one group and two edits.
The updated input must have no groups or edits. Arguments, digests,
duplicate names and external COPY sources fall outside this fixture.
No build, image lookup or filesystem write is involved.

A separate input starts with an exact `# syntax=docker/dockerfile` tag.
All three tags initially match. A native package rule disables the build
stage, so only the frontend and final image change. The peer sees three
declarations and two edits. The local patch must preserve the initial
build tag even when a newer release is available. Both fixtures compare
the entire offline patch before checking the expected second-pass input.

The [platform fixture](../fixtures/dockerfile-platform.json) compares two
platform-qualified stages, one local alias, a registry port on an external
COPY and a literal RUN mount. The pinned manager assigns the final role
to the last external image, here the mount. A rule disables stage updates
and another re-enables the external COPY by name. Only these two external
tags change. The local alias, platform tokens, version-like path and
command text remain identical. The bridge treats the known platform token
as literal text and never expands variables or executes instructions.

### Read-only Python project peer

The static `pyproject.toml` profile compares one literal PyPI pin per section
in `project.dependencies`, `project.optional-dependencies.docs` and
`dependency-groups.qa`. The pinned manager's TOML parser and PyProject
schema validate names, versions, roles and group labels before and after
each edit. The PEP 440 versioner computes the replacement. The bridge
limits the input to the fixture layout, selects the declaration line and
substitutes only its exact pin. Other sections, duplicate names and
nonliteral requirements are outside this profile. It does not invoke
project processors, lock discovery or a resolver.

Both the native test and the process comparison use
`fixtures/pep621-profile.json`. All three packages have newer releases.
A role rule holds the optional dependency. The expected grouped patch
updates the direct and QA pins, preserves the project's own version and
the held pin, and yields no further edits on the second pass.

### Pinned pip requirements peer

A separate executable permits writes only to the disposable
`requirements.txt` file. The test projects two exact PyPI pins to
the native version fields, then sends each edit through the pinned
manager and the upstream replacement engine. The Rust supervisor
compares the proposed bytes with its own edits. The peer also checks
that the replacement engine wrote those same bytes in scratch.
It rejects include directives, ranges, hashed requirements and
duplicate names. No package installation is involved.

An additional two-pin profile uses CRLF, extras, inline comments and
literal markers for Python version and platform. The peer preserves
markers as text and compares each writer result with the original file
and the one expected version span. Comments repeating old versions must
remain intact. The complete grouped patch is checked, then a second
comparison must produce zero edits. Whitespace after the equality
operator stays outside this profile because a pinned writer trial
changed spacing there.

A second pinned replay groups a comment update from a local regex manager
with two native PyPI edits. Its dedicated launcher rejects a changed comment
or disclosure of the custom target in an incoming edit. The offline patch
must still contain all three updates. The report counts one group, two
native edits and one custom dependency.

Outside the provider channel, a separate reference run uses only this
fixed synthetic fixture. Renovate's regex and pip extractors drive three
`doAutoReplace` steps in each order, with the local edit first and last.
The comparison checks each scratch write and all six intermediate states
against Renovo patches with the corresponding release sets.

The independent Python peer also checks a custom-only group, an incomplete
local release map, two editors targeting the same pin and a regex whose
match depends on a native pin. The last three cases must fail before
negotiation.

The independent launcher test uses synthetic functions to check wire
projection, stale input, local replacement rejection, path restrictions and
denial without write permission. Only the hosted reference job tests upstream code.

### Reference failure codes

The pinned peer driver reports only a fixed exit code on failure. The runner
keeps both output streams private. Codes 10 and 11 cover pin verification
and launcher setup. Codes 20–37 and 41–58 correspond to zero-based contract
vector positions in `scripts/wire.py` for the pinned peer and native binary.
Code 40 checks the pinned exchange count. Codes 60–69 identify npm groups,
npm release and stale edit, Cargo, Go, mixed Go, NuGet, Bundler, pip,
mixed pip and unsupported requirements respectively. Code 70 identifies
the separate six-step mixed-order comparison. Codes 71 and 72 cover the
Dockerfile stage and frontend profiles respectively. Code 73 identifies
the npm edit comparisons. Code 74 covers the mixed npm and Cargo group.
Code 75 compares fourteen local npm page cases against the Rust CLI.
Code 76 adds four cases each for PyPI, crates, RubyGems and NuGet.
Code 77 compares ten Docker pages and sixteen Go lists.
Codes 78 and 79 check the sixteen boundary cases on the launcher and
the native CLI respectively, immediately after the strict exchanges.
Code 80 covers the pinned PyPI extras and markers comparison.
Code 81 covers the read-only Bundler group comparison.
Code 82 covers the two-project Gemfile replay and its source checks.
Code 83 covers NuGet private assets and central references.
Code 84 covers Dockerfile platform selectors and external image roles.
Code 85 covers static Python project pins and the optional dependency hold.
Code 86 covers Cargo aliases, build and target edits and a dev dependency hold.
Code 87 covers a Bun runtime pin and npm development dependency.
Code 88 covers Bun manager selection with single-manifest npm wire identity.
Code 89 covers npm alias registry and declaration names.
Codes 90 and 91 cover root Yarn and nested pnpm declarations.
Code 92 covers action and reusable workflow tag templates.
Code 93 covers GitLab CI include mappings and lists.
Code 94 covers the pre-commit repository pair.
Code 95 covers inline and singleton mise node selectors.

### Contract runner budgets

The Linux contract runner sends one of twelve fixed requests with at most
512 bytes. It drains stdout and stderr concurrently up to 64 KiB each and
requires the process and both pipes to finish within 15 seconds. Timeouts
and overflows terminate the fixture process group. The peer matrix uses
the same reader for direct requests. Its larger `check-provider` inputs
are capped at 16 MiB with a 90-second outer timeout. Nonblocking input
progress shares the deadline with both output streams and process exit.
Production provider frames retain the separate 16 MiB limit. A process group does not provide
a sandbox for arbitrary executables.

### Reader memory trial

An isolated ohm debug build compared the previous raw read and the bounded
reader using the same protocol code, a no-op extraction backend and mold.
The test alternated raw, streaming, streaming and raw in fresh processes
reading prewritten files. Both paths returned identical bytes in each case.
The table reports the two child peak RSS samples in KiB from Linux wait4.

| Input | Raw | Streaming |
| --- | --- | --- |
| Describe padded to 16 MiB | 17,920 / 17,856 | 11,264 / 11,264 |
| One 8 MiB contents string | 17,848 / 17,856 | 18,040 / 18,044 |
| One 1 MiB contents string padded to 16 MiB | 18,916 / 18,752 | 11,264 / 11,264 |

The launcher's memory contributes a floor to these measurements. Streaming
removed the retained wire copy for the padded inputs. A large decoded string
still needs parser scratch space and an owned value during deserialization.
The streaming path was slower on the unpadded input in this debug trial.
Use release builds with real managers for capacity planning. These figures
do not measure complete provider jobs or establish a latency threshold.

### Read-only Bundler peer

The same reference driver runs a separate two-pin Gemfile comparison.
The bridge accepts one quoted literal gem and three-part version
per declaration. It rejects duplicate names, Ruby expressions, includes, ranges
and options before importing a manager. The pinned Bundler extractor
receives text without a file path, so it does not read a sibling lock.
The bridge checks names, order, quoted values and datasource, then
obtains the replacement from Renovate's Ruby versioning API. The bridge
splices that literal into the checked line and preserves the final newline.
No write permission, Ruby process or credential is needed.

The additional grouped Gemfile profile permits flat development and test
groups with two-space indentation. It compares line numbers, group labels
and both quote styles against the pinned extractor before and after each
edit. All three gems start at the same version. A package rule holds the
ungrouped gem by name while the other two change together. The expected
patch preserves CRLF and comments, including an old version in a comment.
The updated fixture must produce no edits. This verifies declaration
metadata and name filtering without promising group-based rule matching
or Gemfile.lock regeneration.

The multi-project probe accepts two fixed nested paths and requires the
first line of each to declare the exact public RubyGems source. The
extractor must return that origin before and after the edit. Additional
sources, path-specific registries, includes and dynamic declarations fail
the comparison. Both projects update the same package in one group.
A filename and package rule holds a third declaration. The patch preserves
each project's quotes, blank lines, comments and line endings. The bridge
never passes the path to Bundler's extractor or connects to the origin.

The local synthetic Node adapter and the Rust client agreed on two
extractions, one group and two edits. A stale edit and unsupported forms
were rejected. This verifies the bridge protocol independently of the
pinned manager imports. The full reference stage remains necessary for
claims about Renovate behavior.

## AC-02/AC-06 independent contract checkpoint

The existing v1 provider protocol and versioned plan report are exercised in
one actual read-only replay, `python3 -B scripts/contract_acceptance.py --binary
/path/to/renovo`. The fixed mixed fixture's schema-1 report is consumed by an
independent Python comparison against the exact two update identities, source
paths, checked-file roster, group and per-manager workspace jobs. Reordered
JSON object inputs and repeated input yield identical serialized plan bytes;
`plan-evidence` preserves the same report fields while adding explicit
completeness. Ordinary patch bytes independently match both provider edit
replies, and the changed snapshot replans to zero groups. This tests an actual
wire consumer, not a new authority-bearing plan import.

Actual optimized integrated source
`0db511b94dfb25358bcdb0ee65ab2c68f0b4397b1ca0ad89491e6864721e6a26`,
CLI SHA-256 `c5628edbf92aa0283f203334a21a131f5ecf59f5b2db03ceb7dd511cd4c10c39`:
18 strict v1 exchanges; 16 malformed/schema/operation boundary exchanges; six
additional exact version or declaration/path identity rejection replies;
three repeat byte comparisons; two exact patch files and empty replan. Exact
schema-1 plan SHA-256
`f85e704d6d84f584be955d7b724ee41af94a4dda7ecb1f21bb9698b6185a8e18`.
The independent npm and requirements Python peers both agreed with the CLI;
a deliberately drifting peer failed with the expected diagnostic and no
report. Native and independent requirements metadata inventories agreed.
An unsupported provider configuration is rejected; only an explicitly
supplied trusted executable path participates in `check-provider`. Python
fixed consumer tests passed two, including schema type/version, path and
identity corruption. These are real process exchanges with empty environment
and temporary storage, not an OS filesystem or mutable publication grant.

The actual full corrected official Rust execution (same production bytes)
passed 1,863 tests with 34 documented skips, including the provider inventory,
registration, native and independent Rust/Python client/process regression
suites. The repaired integrated Python suite passed 912 (before adding the
new replay tests). Actual locked registry dependency/declared-license review
passed 95 normal/98 fuzz components; all normal external dependencies are
checksum-pinned Rust registry components and the only local normal package is
Renovo. Neither the actual CLI plan/editor nor the native provider launches
Renovate or uses a Node runtime. Node is an explicitly separate pinned source
comparison tool, and a trusted external Python peer is a voluntary protocol
consumer, not a production dependency. Manager/datasource support breadth
remains a different acceptance criterion (AC-10).

The [contributor path](../CONTRIBUTING.md) requires narrow static registration,
correct identity/byte/negative tests, inventory regeneration and independent
contract replay. The existing full reference workflow now runs the new actual
contract replay beside the pinned upstream peer. AC-02 and AC-06 have local
exact acceptance evidence; final integrated main revalidation remains separate.
