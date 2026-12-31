# Public manifest replay

The corpus uses nine public repositories under `mkusaka`. The repository
tracks commit IDs, content hashes, relative names and expected outcomes.
Raw repository contents stay outside this checkout.
Run from the Renovo source root with a trusted build.

```sh
python3 -B scripts/public_corpus.py "$SNAPSHOTS" --binary target/release/renovo
```

Inputs are pinned in [the inventory](../fixtures/public-corpus.json). The script
does not fetch repositories, install packages, invoke their scripts, write
changes or submit PRs. A hash mismatch requires separate review. Do not update
expected counts automatically on drift.

## Stage the public inputs

Use a private, operator-owned parent directory on Linux with Python 3.11+
and curl. Use a single writer. The destination must not exist. Proxy URLs must be free of credentials. Run the following once online
from the Renovo repository root.

```sh
python3 -B scripts/stage_public.py "$DESTINATION"
export SNAPSHOTS="$DESTINATION/corpus"
export NPM_SNAPSHOTS="$DESTINATION/npm"
```

This downloads 63 data files anonymously from immutable revisions under
`mkusaka`. Four threads perform bounded HTTPS GETs without following
redirects. The [revision map](../fixtures/public-refs.json) supplies
the base project commits and eleven first parents. The other inventories
carry the remaining revision IDs. All bytes must match their SHA-256
pins before a completed directory is moved into place. Unavailable
revisions, changed bytes or incomplete downloads stop staging. No source
scripts, Git hooks, package managers or workflow definitions from the
public projects run. Staging is separate from the offline tests.

## Opt-in pnpm workspace age replay

This independent replay fetches six SHA-256-pinned manifest, marker and lock
files into temporary storage. It uses the prepared pinned Renovate checkout
and a trusted Renovo binary. No project code, package manager or install
hook runs.

```sh
python3 -B scripts/public_pnpm_age.py "$RENOVATE" --binary target/release/renovo
```

For an offline run, add `--snapshot "$CODEX_SNAPSHOT"` with the same six files
at their original relative paths. The script verifies each digest again.
The [script inventory](../scripts/public_pnpm_age.py) lists the paths and
hashes. These inputs are separate from the main staged corpus.

Pinned Renovate reads Prettier 3.5.3 in the root importer and 3.6.2 in the SDK
importer. Renovo accepts the ordinary grouping control on the original
files, then refuses the same request when it adds `matchCurrentAge`. The
original marker includes build and release-trust policy outside the native
ownership grammar. Its lock also includes overrides and the SDK has a Git
dependency. The bounded native age reader therefore cannot establish the
required lock evidence on the original input. [Pinned public lock](https://github.com/mkusaka/codex/blob/78400f74817c2088c741a908b7b4102ef6671c67/pnpm-lock.yaml)

A reduced replay keeps the original importer paths, Prettier declarations
and matching lock records. It omits all other dependencies and workspace
policy. Both engines agree on eight importer decisions at the one-day
cutoff using synthetic candidate and timestamp inputs. Renovo retains
`shared_resolution_disabled` for those groups. These decisions cover only the
reduced graph and grant no shared lock write authority.

### Standalone pnpm age guards

The staged `pi-speed-mode` and `mcp-shell-server` locks exercise installed
age grouping and candidate age holds together. Pi uses the final project
document of a two-document v9 lock. Its declaration starts at 1.8.0, while
the exact installed version is 1.11.0. The comparison gives the earlier
floor its own timestamp so it cannot stand in for the installed release.

```sh
python3 -B scripts/public_pnpm_age_guards.py "$SNAPSHOTS" \
  --root "$RENOVATE" --binary target/release/renovo
```

The sixteen decisions use the original hash-checked manifests and locks with
synthetic candidates and timestamps. Each pair runs at the snapshot root and
under a synthetic standalone subdirectory without changes to its bytes.
Pinned Renovate and Renovo agree one second below and exactly at the two-day
installed-age threshold and the one-day candidate threshold. A candidate
below its threshold produces no Renovo group in either installed-age state.

## Full offline replay

The reference workflow passes the action history helper as the third
argument to `scripts/verify_reference.sh`. This stages the reviewed inputs
in its disposable directory and requires every replay stage to pass.

Run the complete set from the Renovo root on Linux with Python 3.11+,
Git with SHA-256 repository support, Node.js 24 and executable temporary
storage. Supply the trusted CLI and Actions example from the same build.
Prepare the [pinned Renovate source](oracle.md) with its archive and dependencies in
advance. No install, fetch or live observation is part of this command.

```sh
python3 -B scripts/public_replay.py \
  --binary target/release/renovo \
  --actions-helper target/release/examples/provider_action_history \
  --corpus "$SNAPSHOTS" --npm-corpus "$NPM_SNAPSHOTS" \
  --renovate-root "$RENOVATE"
```

- `SNAPSHOTS` contains the [nine projects](../fixtures/public-corpus.json),
  [Bun projects](../fixtures/public-bun-graphs.json), Go and Homebrew history
  described below and `CASE-before` / `CASE-after` directories for the
  [npm](../fixtures/public-history-npm.json), [Actions](../fixtures/public-actions-history.json)
  and [Docker](../fixtures/public-docker-history.json) cases. Preserve the
  relative paths and exact bytes at each merge and its first parent.
- `NPM_SNAPSHOTS` contains one directory per [npm graph project](../fixtures/public-npm-graph.json),
  each with `package.json` and `package-lock.json`. See the
  [npm comparison](lockfile.md#pinned-renovate-npm-comparison).

The driver hashes both executables before copying them to temporary storage.
It compares the staged digests to those originals before any stage runs
and checks the copies again at the end. To require specific reviewed
builds, add both `--binary-sha256 "$CLI_SHA256"` and
`--actions-helper-sha256 "$HELPER_SHA256"` to the command. Supply full
lowercase SHA-256 values from an independent trusted record. Missing one
approval or a mismatch stops the replay before dispatch. Omitting both
options checks copy integrity only. Keep the staging environment private
and use trusted executables throughout.

The 27 stages include comparisons against the pinned Renovate build
for best-practices settings, regex manager edits, Yarn, pnpm and npm dev pins, both npm
catalogs, Cargo target-specific edits, Ruby locks and Go version selection.
They also check both Git object formats and replay offline lifecycle decisions.
The five-run performance checks cap peak RSS at 65,536 KiB and median wall
time at 2,000 ms. The sum of four planner RSS peaks must stay within
192 MiB. Individual peaks can occur at different times. All Git
writes stay in disposable repositories. Only stage names and status go to
stderr. The JSON report on stdout contains both build hashes and per-stage
results. The `failures` map is empty on success. Each failed stage records
its process `exit_code`, a positive `signal` number if terminated directly
by a signal, or `driver_error: true` when no process status was available.
Each driver runs in its own POSIX session with a ten-minute deadline.
On expiry the coordinator kills the stage process group, waits for the
driver and records `timeout_seconds` with value 600. Subsequent stages
still run. This covers commands that stay in the stage process group.
On SIGTERM during replay the CLI stops the active stage group, reaps
the driver, removes the scratch directory and exits 143. It skips later
stages and does not emit a partial JSON report.
The `best_practices` driver maps a nested child timeout to exit code 124
and a child signal to 128 plus the signal number (137 for SIGKILL).
Comparison failures and other child errors return 1. These diagnostics
do not identify why a process was terminated.
Child output, exception messages and paths are omitted. The driver itself
exits 1 for any failed stage and 2 for invalid driver inputs or a changed
executable. Rerun a failed stage individually for details.

## Two distinct checks

1. Try the original JSON5 configuration when present. Both configured projects
   use `config:best-practices`. Renovo rejects them. They also use unsupported
   options such as automatic merging or post-update operations. A successful
   control run cannot establish compatibility with those policies.
2. Extract native dependencies independently and run an explicit control
   policy using numeric loose versioning for GitHub Actions. Keep current Go
   pseudo-versions as evidence. Supply synthetic patch candidates for complete
   triples and synthetic major changes for short action tags and short Ruby
   pessimistic requirements. Compare the same trusted executable through the
   provider protocol, then request each group patch independently. This proves
   neither availability of those versions nor lockfile resolution.

## Baseline

The initial control found 81 dependencies and generated 74 changed groups
without warnings after adding the seven missing Go pseudo-versions to the
test input and selecting loose action tags. Before the input correction,
incomplete lookups correctly prevented patch generation. All 42 Go module
requirements matched their declarations. The first Ruby reader recognized
only two of 21 declarations. The dependency-free Cargo project is a negative
control. Repeated version identities and unversioned or unsupported
declarations can make extraction counts differ from declaration counts.

| Public project | Initial dependencies | Initial changed groups |
|---|---:|---:|
| eslint-plugin-with-tsc-error | 14 | 14 |
| gtok | 5 | 5 |
| lunox | 2 | 2 |
| mcp-shell-server | 15 | 15 |
| modi | 22 | 18 |
| pi-speed-mode | 6 | 6 |
| remelt | 0 | 0 |
| sentry-ruby-issue-repro | 2 | 2 |
| trending | 15 | 12 |

Review [current expectations](../fixtures/public-corpus.json) separately
from the historical baseline. Identical counts alone cannot detect a change
in membership or replacement bytes.

## First expansion

The first expansion yielded 89 dependencies and 82 changed groups on the
same nine snapshots. The three additional Go updates targeted explicit
toolchain directives and left minimum language versions alone. Ruby
extraction rose to seven of 21 declarations with short pessimistic
requirements. The original policies remain unsupported.

Run `python3 -B scripts/public_go_sums.py "$SNAPSHOTS"` for separate checksum
row inspection. The snapshots contain 622 rows, with 41 requirements covered
by both package and module rows and one by a module row alone. This does not
authenticate the archives.

With the pinned reference checkout and native binary, the `go_sums`
stage also compares [Go pseudo-version updates](planner.md#go-pseudo-version-digest-policy).
The five synthetic catalogs for the public trending declaration cover
a later commit, an older candidate, an unchanged revision, a prerelease
outside the pseudo-version grammar and a stable release. The two modi
cases each enable a single indirect requirement. The comparison checks
the selected group, exact manifest bytes and convergence after editing.
No package archive is needed for this check.

## Workflow input control

The `mcp-shell-server` workflow contains a literal pnpm major alongside the action version. The [offline input reader](providers.md#offline-pnpm-action-inputs) adds one tool dependency and one independent synthetic update. The project now has 12 package dependencies, three action tags and one workflow tool input. Its pnpm lock evidence still concerns the 12 package dependencies only. The nine-project inventory expects 92 dependencies and 81 patches. The historical baseline above remains unchanged.

## Conditional rollback

Use `python3 -B scripts/public_branches.py "$SNAPSHOTS" --binary target/release/renovo`.
Each trial creates a private Git repository without templates or remotes,
compares the generated commit with its expected parent and exact patch,
and resubmits the request to check idempotence. A rollback using a stale
object ID must fail before a conditional delete of the observed tip. The
original branch, index and working files must remain unchanged. All 82
first-expansion groups passed. This checks manifest changes only.

For the first planned group in each nonempty snapshot, the current
rehearsal also installs a dangling symbolic recovery ref while the
proposal exists. Both retry and staging must refuse it. After rollback,
the same control places a dangling symbolic ref at the candidate name.
A branch retry must leave the link and its missing target untouched.
These controls run inside the disposable repositories for both Git
object formats. They do not change the historical counts above.

## Historical changes

Stage each project's `go.mod` at the indicated commit as
`PROJECT-after/go.mod` and its first parent as `PROJECT-before/go.mod`.
Use `python3 -B scripts/public_history.py "$SNAPSHOTS" --binary target/release/renovo`.
The two controls use independent SHA-256 checks on both versions. The expected
files are never passed to the planner before its first edit.

- [trending](https://github.com/mkusaka/trending/commit/3005ffda82593e5b8fdf1085b6ff8b1b82445d4d)
- [tftidy](https://github.com/mkusaka/tftidy/commit/ce52e6699e9d89109a2c9436b5e6f92bb3a20436)

Both complete files matched byte for byte. A second plan returned no groups
or warnings. The catalog included only the recorded module requirements
and the two toolchain releases. These two updates do not exercise module
replacement or dependency resolution.

## Lock evidence and policy differences

The second expansion recognizes two more explicit Ruby lower bounds. Default
Ruby planning now preserves satisfied constraints. A repeat with local build
55 yielded 91 dependencies, 80 independently checked group patches and no
planner warnings across the nine control projects. Both original JSON5
configurations were still rejected. Of 21 Ruby declarations, 12
are still outside the editor. Unversioned, complex and option-bearing lines
must not be inferred from the lockfile.

Run these commands after the hash check using the same private staging tree.
For the Homebrew replay, stage the unmodified `Formula/gtok.rb` bytes from
each revision of [mkusaka/homebrew-tap](https://github.com/mkusaka/homebrew-tap)
under its own directory. The replay checks both file digests before comparison.

| Revision | File in the staging tree |
| --- | --- |
| `0c34dc5a4eb2df359cc3edb147612edffe74cd8f` | `$SNAPSHOTS/gtok-before/Formula/gtok.rb` |
| `ee9ebaa4a5c180edf2201ddbce1a3f421bcdeffb` | `$SNAPSHOTS/gtok-after/Formula/gtok.rb` |

```sh
python3 -B scripts/public_cargo_locks.py "$SNAPSHOTS" --binary target/release/renovo
python3 -B scripts/cargo_graph_oracle.py "$SNAPSHOTS" --binary target/release/renovo --root "$RENOVATE"
python3 -B scripts/public_npm_locks.py "$SNAPSHOTS" --binary target/release/renovo
python3 -B scripts/public_ruby_lock.py "$SNAPSHOTS" --binary target/release/renovo
python3 -B scripts/homebrew_replay.py "$SNAPSHOTS" --binary target/release/renovo
python3 -B scripts/public_performance.py "$SNAPSHOTS" --binary target/release/renovo --runs 5 --max-rss-kib 65536 --max-median-ms 2000
```

- The Cargo graph stage checks both Rust projects, then proposes synthetic
  patch updates for `rustix` and `signal-hook` in lunox. Pinned Renovate checks
  the manifest edit. All four orderings of the update and receipt batches
  must yield identical bytes. Reversing the dependency list in either
  receipt must fail with a redacted diagnostic. A synthetic copy repeats
  version and checksum literals inside UTF-8 comments to catch unintended
  replacements. Two generated batches exercise the 256-approval limit.
  A reversed batch of 256 updates must reproduce both complete expected
  files with alternating longer and shorter versions. The 257-update case
  must fail without partial output. The replay checks the lock bytes independently, verifies
  one disposable branch and retries the identical request. The fixture
  archives are synthetic and do not verify registry availability.
- The two Rust projects produced no updates with only locked releases.
  In lunox, both direct requirements are under `cfg(unix)`. The optional
  `signal-hook` dependency and the development dependency `rustix` matched
  exact root edges. Nine additional registry packages were reachable.
  The check validates the crates.io source and checksum format for all
  eleven entries. It does not assert host activation or authenticate
  downloaded artifacts. The remelt lockfile contains only the root package.
- The three JavaScript projects supply 31 direct npm selectors and one
  package manager. Four wildcard peers have a matching development declaration.
  With only locked versions available, the default strategy raised three
  compatible caret floors on pi-speed-mode. Explicit `replace` proposed no edits.
  The replay also checks that explicit npm `auto` agrees with `replace`
  for these already-satisfied exact and caret declarations. A proposed
  update under either explicit strategy, a missing declaration or a
  planner warning fails this check. Wildcard
  peers remain outside the update set. Wildcard peers are outside the caret widening contract.
  The controller does not resolve a new lockfile during this test. Lock-only
  changes and publishing remain on hold.
- The Ruby lock contains 89 specs. The independent Python reader checks
  every reachable edge against the selected version, including constraints
  on Bundler itself. All 122 edges must be accounted for. The Python and
  Rust readers must both reject each of 122 single-edge mutations. The
  replay tightens the Action Pack and Bundler bounds and excludes the
  selected version on other edges, including unbounded dependencies.
  Each mutation preserves all selected versions and counts. The loop
  stops at the first mismatch and has a shared 30-second deadline.
  The locked-only plan proposed no edits.
  A separate trial exercised nine edits under explicit rules and checked
  that a second plan was empty.
- The [tap update](https://github.com/mkusaka/homebrew-tap/commit/ee9ebaa4a5c180edf2201ddbce1a3f421bcdeffb)
  changed four URLs, four digests and a version. The historical check
  compares text only. It provides no evidence for the archive contents.
- The Linux timing probe runs an untimed extraction and measures the
  complete planner child using the same control policy as the replay.
  It checks output stability and records a separate no-op child peak.
  The [matched benchmark](benchmark.md#matched-public-controls-across-two-builds)
  shows how startup overhead can mask planner memory use. The sandbox,
  broker and resolver are outside this measurement.

## Historical patch checks

All commands use previously staged public text under a trusted root,
verified against repository SHA-256 inventories. They never fetch, install
or run the selected projects. Targets are taken from observed changes.
This measures reconstruction separately from release discovery.

| Replay | Observed result |
| --- | --- |
| [npm](../scripts/public_history_npm.py) | Two previously merged updates of seven and five declarations. Both manifest results matched exactly. Replanning was empty. Yarn and Node changes are excluded. |
| [GitHub Actions](../scripts/public_actions_history.py) | Two short-tag changes and two CodeQL groups with two annotated SHA changes each. Six edits across four merges matched. |
| [Docker](../scripts/public_docker_history.py) | Three monthly CircleCI image updates matched under the explicit calendar strategy. |
| [Grouping](../scripts/public_grouping.py) | Four root manifests combined for one controlled experiment. Nineteen updates across four jobs. Missing releases in any one job held the group. |

The Actions replay uses a separately built `provider_action_history`
example for reviewed annotations. No replay creates a branch or pull
request in a source project.

### Dual Git object formats

At `20fca13`, `scripts/public_branches.py` exercised all nine public
snapshots with both `--object-format sha1` and `--object-format sha256`.
Each run checked 80 proposed branches, including idempotent replay,
exact staging metadata and conditional deletion in a disposable local
repository. The targets are synthetic. No remote ref was changed.

### Public npm observation

`python3 -B scripts/public_shadow.py --binary "$BINARY" --public "$SNAPSHOTS"`
checks the original declarations for tslib and compare-versions against the
hash-bound eslint-plugin-with-tsc-error snapshot. Without a snapshot directory
the same two reviewed declarations are embedded. Only those declarations
and an explicit range and group policy enter the plan. The remaining project
settings and dependencies are excluded.

By default the observation uses fixed release lists. Adding `--live`
requests two public metadata pages using separate grants and no credentials.
The observation requires both updates, checks job and dependency identities
and emits counts. It then constructs an offline catalog with just the two
declaration floors and the observed targets. Replanning must yield the same
report. The harness applies each group in memory, checks the complete manifest
bytes after each change, and requires an empty final plan without warnings.
This checks edit convergence for the selected targets. It cannot establish
that an independent resolver would select the same targets from all live
versions. No packages are installed and no branches are created.

## Rehearse a switch using the public npm history

The reference workflow also checks 16 shadow pairs. Four public manifests
and their npm locks each supply two catalogs (installed alone or with the
declaration floor) and two explicit strategies (`auto` and `bump`).
The pinned Renovate npm implementation supplies expected declaration
changes. One explicit group named `combined` collects them. This comparison
does not exercise upstream branch naming or authorize lockfile writes.
The graph trials separately reject stale root identities.

Use an absent destination under a private directory, with one writer.
The exporter constructs the pairs without consulting the candidate.
A checked-in digest binds the ordered pairs, the 65,536 KiB RSS ceiling
and the 2,000 ms median limit. Changing any input requires independent
review of the differences before replacing the commitment. The optional
binary check then replays the same pairs through the activation validator.

```sh
python3 -B scripts/public_shadow_export.py "$RENOVATE_ROOT" "$NPM_SNAPSHOTS" \
  "$PUBLIC_SHADOW" --binary "$SECOND_BUILD"
python3 -I -B scripts/rehearse_activation.py "$FIRST_BUILD" "$SECOND_BUILD" \
  --public-shadow "$PUBLIC_SHADOW"
```

The [activation rehearsal](release.md#bind-activation-to-reviewed-shadow-plans)
runs in a disposable namespace. It verifies a private copy of the 16
public pairs against the published commitment before adding the nine
synthetic pairs. Its trust and runtime adapters are simulated.
Do not use the rehearsal or a public test digest to approve production inputs.

## Offline Yarn Classic development pin preview

`renovo preview-yarn-dev-pins` accepts the same strict stdin JSON as
`verify-yarn-graph`. Set `schema` to 1 and provide `manifest` and `lock`
as the original UTF-8 text of package.json and yarn.lock. The reply
includes `schema`, `pins` and both full replacement strings. Keep stdout
private because it includes all unrelated input fields. The command
performs no registry, network, Git or package-manager operation.

The caller explicitly requests a preview of **all** supported development
ranges. The default mode takes no repository policy. It verifies the
whole supported Yarn v1 graph, selects each direct development dependency
with a stable three-component caret or tilde range, and pins it to the
version already in its matching lock record. Exact declarations remain
unchanged. A matching lock record keeps its range selector when a
reachable dependency still uses that range. The preview reuses an
existing exact selector on the same record or adds it when missing.
Otherwise unused old selectors are removed. Record bodies, including
integrity values and outgoing edges, retain their original bytes.
The result must pass the graph checks again with unchanged counts
except for the expected additions or removals of selectors. No archive
is fetched or authenticated. The result confers no permission to publish.

Unverifiable graphs, duplicate root declarations across sections,
unsupported development ranges and escaped development literals fail
the preview. No partial result is returned. This path does not change
ordinary range handling.

Run the public differential check from the repository root.

```sh
python3 -B scripts/public_yarn_pins.py "$SNAPSHOTS" --root "$RENOVATE_ROOT" --binary target/release/renovo
```

On the hash-checked eslint-plugin-with-tsc-error snapshot the pinned
Renovate config resolver selected pinning for all 11 development ranges.
Its npm manager produced identical package.json bytes using the locked
release as the only supplied candidate. Its Yarn reader confirmed all 239
selector-to-version mappings in the preview. A second preview returned
zero pins and identical files. This compares the manifest and parsed
lock resolutions. It does not compare Yarn-generated lock bytes or
establish full support for the repository's best-practices policy.

Three separate synthetic Yarn graphs exercise production dependency edges
that use the old range, an existing exact selector, or both. The pinned
Yarn reader confirmed the expected selector map in each preview.
The production record bytes were unchanged, and repeating the preview
made no further edits.

### pnpm v9 direct development pin preview

`preview-pnpm-dev-pins` uses the same schema 1 manifest and lock string
envelope. It accepts a single root importer with development dependencies
and any production and optional dependencies in the supported pnpm v9
serializations. A separate pnpm tool document may precede the project
when it uses the exact package manager version from the manifest.
The tool version must identify a package and snapshot in that document.
The verifier walks tool dependencies separately and checks the complete
set of tool package identities without authenticating tool metadata.
Each project declaration must match its importer specifier, stable locked version,
direct package record with SHA-512 integrity syntax and snapshot key
including any supported peer suffixes. The preview replaces only the
development caret and tilde literals in package.json and the corresponding
importer specifiers. Existing exact pins stay unchanged. The tool
document, dependency graph and peer declarations retain their original bytes.

A root `peerDependencies` entry must have a nonempty string value and
repeat a name from the runtime or development dependencies. The repeated
name uses that direct importer entry. The peer specifier is preserved,
including `*`, `catalog:` and `workspace:*`. An unmatched peer can
require another resolution under `autoInstallPeers`, so the entire
preview is held. This restriction also applies to unmatched optional
peers. Repeating a name does not prove its peer range is satisfied or
resolve a catalog or workspace link independently.

The preview walks the resolved graph starting at all importer entries,
including those excluded from pinning. Dependency and optional edges
must identify exact snapshots, including any alias destinations and
nested peer suffixes. Peer suffixes allow up to eight levels of nesting
and 4,096 total peer occurrences across the walk. Sibling peer names
must be unique. Each reachable identity needs a package record with
SHA-512 integrity syntax. Duplicate, missing or unreachable records,
including disconnected cycles, block the preview.

A required dependency path takes precedence over an optional one.
Optional-only paths require an optional snapshot flag. A peer context
alone does not establish the role. The preview checks the recorded graph
without resolving versions from a registry or validating archives.
Production and optional ranges must match their original locked versions
and remain untouched. Names shared across direct sections, unsupported
importer sections, overrides and conflicting selectors block the preview.
The output has no write authority and cannot replace a verified pnpm
publication transaction.

```sh
python3 -B scripts/public_yarn_pins.py "$SNAPSHOTS" --root "$RENOVATE_ROOT" --binary target/release/renovo --pnpm
```

On the hash-checked pi-speed-mode snapshot the pinned Renovate npm manager
selected pinning for all five direct development declarations. Two were
already exact. The other three yielded identical manifest bytes in the
preview and upstream editor. Renovate's pnpm reader found the same five
resolved versions after the edit. Independent YAML parsing checked that
only the three importer specifiers changed across both documents. A
repeat preview produced no changes.

The same command also checks the mixed mcp-shell-server snapshot. Its
staged files contain no Renovate policy, so this case explicitly supplies
a synthetic rule selecting `rangeStrategy: "pin"` for devDependencies.
The pinned upstream manager and native preview agreed on all seven
development pins, including a nested peer context. All five runtime
ranges and the package and snapshot records retained their original
bytes. The second preview made zero changes.

The pnpm replay also mutates the `ws` peer in pi-speed-mode and the
`yaml` peer in mcp-shell-server. For each, replacing only its package
identity, replacing only its snapshot identity or changing its integrity
algorithm must reject the entire preview without emitting partial edits.
Each lock also has four controls for a stale transitive destination,
a duplicate edge, a missing optional flag and an unreachable self-cycle.
The pi-speed-mode fixture adds three independent mutations in the tool
document, changing only the package key, the snapshot key or a platform
edge. Together the two projects supply seventeen invalid lock variants.

### npm v3 development pins

`preview-npm-dev-pins` takes the same schema 1 envelope, with a
`package-lock.json` string in `lock`. The existing npm v3 graph audit
must pass before and after pinning. The root must contain 1–256 direct
development dependencies with stable exact, caret or tilde requirements.
Only range literals and the corresponding root lockfile requirements
may change. Package records, resolved identities and integrity values
stay untouched. An exact declaration remains unchanged. The command
does not invoke npm or grant the existing floor-raising publisher any
new authority.

Run `python3 scripts/public_npm_graph.py "$NPM_CORPUS" --binary "$RENOVO" --reference "$REFERENCE" --branches --peer-history`
to include the hash-bound public cases. This applies a synthetic
`:pinDevDependencies` policy to the staged manifests. The pinned
Renovate npm lock reader and updater provide the reference manifest.
The lock candidate is checked separately against the original JSON
with only the development specifiers changed. The two cases with
inconsistent package names remain held. Both accepted graphs also run
the synthetic single-package exception used in the Yarn and pnpm checks.
The two npm graphs yielded 23 pins with the standalone preset and 21
with exceptions. Each candidate must pass both stdin verification and
a synthetic Git HEAD check.

### Checking the development pin policy

Use `preview-npm-dev-pins --policy`, `preview-yarn-dev-pins --policy` or `preview-pnpm-dev-pins --policy`
to require the development pin strategy before creating the preview. Add
one field to the schema 1 request, `config`, containing JSON or JSON5
**text**. The reply adds `policy_source` and `full_config_supported: false`.
It contains the manifest and lockfile but no configuration text. Keep the
reply private. A failure never returns a partial preview.

The accepted policy shapes are deliberately narrow.

| Policy source | Supported input |
| --- | --- |
| `pin_dev_dependencies` | Only `{extends:[':pinDevDependencies']}` |
| `package_rule` | Only `{packageRules:[{matchDepTypes:['devDependencies'],rangeStrategy:'pin'}]}` |
| `best_practices` | A leading `config:best-practices`, optional `group:allNonMajor` and `group:definitelyTyped`, and validated local fields that preserve the pin strategy on all development declarations |

The last case uses the typed best-practices inspection. Root and npm
manager strategies precede the preset's development rule. Local rules
can override them. If a local rule sets a range strategy, the manifest
must pass the [direct declaration inspection](compatibility.md), and all
development declarations must still resolve to pin, including exact pins.
A runtime-only rule can pass. A single matching exception holds the entire
preview. Value-sensitive range rules, enablement changes, ignored presets,
ignored paths and unsupported settings block this mode. Commands without
the flag reject the extra field. The native policy check covers only
development pin selection. It does not evaluate schedules, age gates,
artifact generation, approval or publication.

The Yarn and pnpm comparisons check the preview against the pinned
Renovate npm rule resolver for the staged or synthetic policy and the
standalone preset. Two additional synthetic policies exercise the real
manifests with an npm manager setting, a runtime-only rule and a single
development exception. Three accepted policies use the same locked
candidate per declaration and require unchanged files on a second run.
The fourth must fail without returning a partial preview.

### Previewing a selected subset

Use `--selected` instead of `--policy` with the same envelope to permit
individual strategy exceptions. At least one development declaration
must retain the pin strategy when a local rule overrides the strategy.
The response adds `excluded_declarations`, including exact versions
excluded by policy. Skipped dependencies still participate in all graph
checks. Their requirements and importer entries are unchanged. The command
does not apply alternative strategies or produce a publishable change.

The pinned comparison tests the same synthetic exception pattern on
each supported public snapshot, excluding the first sorted development
name with a caret or tilde requirement. It compares the selected manifest to the
upstream npm editor and the selector or importer changes to the original
graph with only eligible pins applied. Repeating the preview must change
nothing. A separate synthetic CLI matrix uses the same manifest with
three independent projects. Each verifier must accept its own lockfile
and reject both foreign formats.

### Checking a proposed development pin change

Use `verify-npm-dev-pins`, `verify-yarn-dev-pins` or `verify-pnpm-dev-pins` on stdin. Supply the
same schema 1 request as `--policy`, with two more string fields named
`candidate_manifest` and `candidate_lock`. The entire envelope must fit
within 16 MiB. Pass `--selected` for a subset. The verifier reconstructs
the expected pair from the supplied original files and policy, requires
at least one pin and compares both files byte for byte. It rechecks the
candidate graph and policy and requires an unchanged second projection.
A successful response reports only the schema, pin count, excluded
declaration count, zero repeat pins and `full_config_supported: false`.

This verifies **consistency with the supplied inputs**. It cannot establish
registry provenance, validate an untrusted starting snapshot or authorize
publication. For each public replay the pinned npm editor supplies both
expected manifest variants. The lockfiles come from the native projection
and are checked against upstream selector or importer observations. The
replay verifies both variants and rejects a one-byte discrepancy in each.

### Binding a consistency check to a local commit

In the root of a trusted local Git repository, use
`verify-npm-dev-pins --head BASE_SHA`, `verify-yarn-dev-pins --head BASE_SHA` or
`verify-pnpm-dev-pins --head BASE_SHA`, optionally followed by
`--selected`. Supply only `schema: 1`, `candidate_manifest` and
`candidate_lock` on stdin. Additional fields are rejected. The exact
full commit ID must match HEAD at capture and after verification.

This mode reads the committed `package.json`, lockfile and one root
`renovate.json` or `renovate.json5`. It rejects conflicting or nested
configuration files, embedded Renovate settings, workspaces, competing
lockfiles, nested manifests, symlinks and submodules. The repository
tree must fit the bounded Git inventory. The original files together
must fit a separate 16 MiB snapshot. Dirty and staged edits do not
affect the result. Tests check unchanged refs, object counts, index
bytes and working files in synthetic local repositories.

The operator still supplies the expected commit and must establish
its trust independently. This is a point-in-time check. It does not
lock a branch, attest to registry origin or authorize a later write.

The public replay stages only the original manifest, lockfile and
configuration in disposable, remote-free Git repositories. It compares
the committed and stdin reports byte for byte, using SHA-1 for the full
preview and SHA-256 for the selected subset. It checks that refs, index
bytes and all three files remain unchanged. These commits are synthetic.
The configuration comes from the staged public policy for the two
full-policy projects. The mixed pnpm example uses a synthetic dev rule
and all subset checks use synthetic policy exceptions.

After the read-only assertions the Yarn replay exercises branch creation
in the same disposable fixture. It changes one digit of a synthetic review
digest and requires rejection without a ref change. The matching test
digest must produce exactly the requested pair. A retry must reuse the
same commit and ref. Neither operation may change HEAD, the index, the
checkout or the policy. The test digest carries no production authority.
The separate Yarn and Bun synthetic leaf comparisons also require a
repeat request to reuse its original local commit.

### Intervening branch writer

On the first update group of each nonempty public case the local replay
advances the generated branch with a new commit over the same tree and
the generated tip as parent. A retry must reject the changed parent with
the specific branch divergence diagnostic and leave the new tip intact.
The original rollback must also fail. Only the simulated second writer
restores its own tip with a conditional update. The normal rollback then
runs against the original commit. The rehearsal uses temporary repositories
with no remotes. Both Git object formats passed on a single-package fixture.

### Race during create-only publication

A concurrent local publisher can finish the same plan between the initial
ref listing and the create-only transaction. If creation fails, Renovo
makes no second write. It attempts the normal existing-ref check once.
That check compares the commit tree and sole parent, then verifies the
planned HEAD and the observed branch tip together in Git. A matching
result is reported with `created: false`. Missing, divergent or moving
refs can still cause the operation to fail.

The Linux integration test makes only the initial ref listing stale.
Git performs the real duplicate creation attempt and reference checks.
The test covers SHA-1 and SHA-256 repositories and refuses a different
commit with the same tree and a different parent.

### Withdrawing the first group

For each nonempty repository in both object formats, the trial withdraws
its first candidate after the simulated writer restores the original tip.
The candidate branch must be absent, the recovery ref must name the
approved commit, and staging and branch retry must fail without writing
a result.

The trial then recreates the absent branch at the approved commit to model
an interrupted external restoration. With both direct refs at that commit,
withdrawal, restoration, staging and branch retry must all reject the state
with empty standard output. Both refs must still name the approved commit.
The trial deletes the branch it created only if the tip still matches.
Restoration must then consume the recovery ref and allow reuse of the
original commit without recreating the branch. Only the disposable local
repository is modified.

### Contention replay

The performance stage runs each consecutive pair of public inputs twice
in a four-process batch. The ninth input fills the last batch by itself.
The serial and parallel runs must agree on the complete input bytes and
report digest. Each process retains the 64 MiB ceiling. The sum of their
peak RSS readings must fit 192 MiB. See [measurement limits](benchmark.md#four-planner-memory-budget).
Use `--max-total-kib 196608` with the standalone performance command
to reproduce the additional checks. These offline catalog probes cover
planning only. They do not measure package installation or private traffic.

After validating the 16 pinned npm shadow pairs, the reference driver
also replays each pair on four planners with identical input. The
four reports must each match the serial digest. A failed contention
check fails reference verification while the independent public
replay still runs. The contention result is not an activation receipt.

### Four different public inputs per batch

The reference driver also runs the 16 approved pairs in export order.
Each batch combines the two range strategies and two catalog selections
from one history. The driver compares each serial plan with the pinned
reference before passing its exact output digest to the four-process
launcher. A report in the wrong slot fails even if the set of reports
is unchanged and the misplaced outputs have different bytes.

```sh
python3 -B scripts/mixed_shadow.py "$PUBLIC_SHADOW" --binary "$RENOVO" --public-npm \
  --max-rss-kib 65536 --max-median-ms 2000 --max-total-kib 196608
```

For a different reviewed corpus, use `--approved` with the independently
reviewed `rollout_shadow.py` commitment. The corpus must contain a
positive multiple of four pairs. The commitment covers ordered input
pairs, the per-child RSS cap and the serial median limit. Review the
combined limit separately. A successful run reports only aggregates.
The sum of child peaks bounds the batch conservatively. It cannot show
that all four peaks coincided. The slowest concurrent duration is an
observation, outside the serial median gate. This exercise does not
authorize activation.

For a second pass with Linux process sampling, append
`--observe-overlap-if-available`. The reference driver uses this mode.
The sampler checks all four output digests again. It reports the
number of batches with samples and the total complete sweeps. RSS
and proportional set size (PSS) sums appear only when at least one
sweep covers all four children. Each maximum may come from a different
sweep. Short processes can exit between reads, so these observations
can miss a peak. Use `--observe-overlap` to require at least one complete
sweep in every batch. Both modes retain the independent child peak
limits and reject changed output.

### Local switch and rollback

With two distinct trusted local Linux builds, run the approved 16-pair npm
corpus through the disposable switch rehearsal as an unprivileged user.

```sh
python3 -B scripts/rehearse_public_switch.py "$PREVIOUS" "$CANDIDATE" "$PUBLIC_SHADOW" \
  --scratch "$SCRATCH"
```

The driver uses the reviewed public corpus digest and its existing per-child
memory and serial timing limits. It installs the previous build, rejects a
wrong corpus digest, switches to the candidate and repeats that selection
without renaming the pointer. It rejects a stale expected digest and rolls
back to the previous build. The rehearsal verifies both installed digests
after measuring the rollback. The monotonic interval in `rollback_ns`
includes the public shadow audit, switch receipt and selector check.
The final inspection of both retained files falls outside that interval.
All installation and shadow scratch files
stay under the supplied directory and are removed afterward. This exercises
the local switch with public planner inputs. It provides no signing,
publication, production workload or deployment evidence.

### Concurrent local recovery

For the first changed group of each public trial, four local CLI
processes request the same withdrawal and then four request the same
restoration. A barrier releases the callers together. They need not be
scheduled simultaneously. Each wave must produce one acknowledgement
and three recognized rejections with empty stdout. The driver rechecks
both refs, the proposed tree, the original index and working files.
Unrelated errors, signals and partial replies fail the trial.

A local isolated replay of the production Git move, with the companion
check restricted to a single Dockerfile, ran eight withdrawal/restore
pairs per object format. All 32 waves had one winner and the expected
ref state. This covers local Git transactions. The integrated CLI and
remote recovery require independent evidence.

The default rehearsal keeps Git on `/usr/bin:/bin`. An explicitly
reviewed alternate local Git executable can be selected for additional
toolchain compatibility checks while preserving the same private
repository, fixed environment and lack of remotes:

```sh
python3 -B scripts/public_branches.py "$PUBLIC_CORPUS" --binary "$RENOVO" \
  --object-format sha256 --git-binary "$TRUSTED_GIT"
```

The driver adds only the named executable through its private temporary
tool directory, not the caller's full PATH or Git configuration.
A local Debian 13 replay with the fixed release candidate
`3aee7324755dc0650eb8104d73a93108ce7f4f68dff76327e2974366f6f8e226`
passed the nine selected public branch trials and all 81 group
rehearsals with both SHA-1 and SHA-256, first under Git 2.47.3 and
then under Git 2.56.1. Each of the four runs checked 18 contested
withdrawal/restore waves. Exactly one of four callers won each wave;
the expected three rejections and the final refs were checked.
The alternate executable's SHA-256 was
`97544cf49c1d8cd7e4963e396bea2b7a54c408992c7afbea6ecee013fe51a755`.
This is local conditional Git recovery, not remote publication or
production recovery.

### Four public npm major proposals

The npm history stage also checks the proposed manifests from ESLint
PRs [34](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/34),
[35](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/35),
[38](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/38) and
[40](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/40).
The staged package.json matches the base manifest for all four.
Each run supplies one observed alternative to the declaration floors
and requests bump mode. The two lint-staged heads are separate cases.
The driver checks the exact update identity, compares the entire patch
against the SHA-256 of the pinned head manifest and requires an empty
second plan. This excludes Yarn lock changes, original registry timing,
the repository's full configuration and decisions about closing or
merging a PR. No proposal is treated as an approval.

The Yarn graph stage checks PRs 34 and 35 separately. For these two
single-leaf changes the recorded selector blocks reconstruct the whole
lock file at each head. The stage verifies both file digests before
checking the graph. It also crosses each old and new manifest with the
opposite lock and expects a specific graph rejection. The check covers
selector reachability and recorded metadata. It does not run Yarn or
authenticate package archives.

### Consecutive public Go updates

The Go history stage tests the toolchain change from
[modi PR 97](https://github.com/mkusaka/modi/pull/97) and the module
changes from [PR 102](https://github.com/mkusaka/modi/pull/102). The
first merge and second base have identical go.mod bytes. A frozen
catalog supplies the observed go-git update and two indirect changes.
Only those two indirect dependencies are enabled. A separate candidate
checks that an unrelated indirect stays out of the plan. The driver
checks both groups, compares each intermediate go.mod byte for byte and
requires convergence. It does not run the Go resolver or reproduce go.sum.

### Review the pinned Pi actions

The [Pi digest replay](public-pi-digest.md) keeps the three original
workflow references, projects their digest age and grouping policy,
and checks replacement proposals against pinned Renovate. Each full
policy must still be rejected by native digest review. No workflow
is changed or executed.

The [public migration inventory](public-migration-inventory.md) checks which staged snapshots include a reviewed policy and records the remaining holds.
