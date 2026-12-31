# Workspace diagnostics

`renovo plan` reports a `workspaces` array when a snapshot declares a supported
JavaScript or Cargo workspace. The graph uses only the supplied manifest strings. It does
not read directories, resolve symlinks, run a package manager, or fetch
metadata. A checkout adapter must supply validated regular files.

For example, with these two paths in `files`:

```json
{
  "apps/package.json": "{\"workspaces\":[\"packages/*\"]}",
  "apps/packages/web/package.json": "{\"name\":\"example-web\"}"
}
```

The workspace entry is:

```json
{
  "manager": "npm",
  "root": "apps",
  "manifest": "apps/package.json",
  "lockfile": "apps/package-lock.json",
  "members": ["apps/packages/web/package.json"]
}
```

`root` is repository-relative, with `.` for the repository root. The
declaring manifest is separate from its children. `lockfile` is the
conventional path for the given manager and can be absent. Mixed npm and
Cargo projects in one directory have independent entries. Ordinary nested
manifests do not create a workspace implicitly.

## Matching and completeness

- npm accepts `workspaces` as an array or an object with a `packages`
  array. A leading `!` adds a pending exclusion. Following npm's
  `@npmcli/map-workspaces` 5.0.3, a later positive pattern whose text
  matches a pending exclusion cancels that entire exclusion. For example,
  `["packages/*", "!packages/*", "packages/api"]` restores every package.
  The reverse case `["packages/*", "!packages/api", "packages/*"]` still
  excludes `api`. When a match is removed during a scan, npm skips the
  immediate successor until the next scan. Remaining exclusions apply to
  both the positive pattern text and the final directory paths.
  npm treats directories as having a trailing slash, so `packages/**`
  also selects `packages/package.json`. Pattern text keeps an explicit
  trailing slash when cancelling exclusions. For example, a final
  `packages/api` leaves `!packages/api/**` in place, while `packages/api/`
  cancels it.
- npm wildcard traversal skips hidden directories unless the corresponding
  selector segment starts with a literal dot. For instance, `packages/**`
  skips `packages/.hidden/b` and `packages/.hidden/**` includes it.
  npm's ignore list can still exclude hidden directories. A positive dot
  segment immediately after `**` is rejected because npm's filesystem glob
  and partial ordering matcher can disagree about those paths.
- Cargo uses explicit `workspace.members`, then `workspace.exclude`.
  A member's explicit `package.workspace` may point to an ancestor in the
  same snapshot using dot components. It must agree with observed ownership.
  Renovo checks inherited package fields, lints and dependency keys against
  that owner's tables, including root packages and target-specific build,
  development and normal dependencies. A renamed dependency must use its
  workspace alias. A matching key in a sibling workspace cannot satisfy it.
  Missing keys produce one warning per manifest and block lock generation.
  This checks the presence of defaults only. Cargo still validates values,
  feature combinations and edition constraints.
- Cargo also adds in-tree path dependencies transitively from root packages
  and selected members. Local dependency paths are relative to the declaring
  package. Inherited paths resolve from the workspace root, only when a member
  actually uses that alias. Explicit exclusions still apply. Paths outside
  the workspace are never followed. Missing in-tree manifests raise a warning.
  The traversal reuses the supplied map and keeps the owner and active
  package documents in memory. A shared budget of four million units charges
  each traversed edge for its base and dependency path bytes plus the number
  of exclusions. Cycles and repeated edges do not requeue an existing member.
  This does not resolve symlinks or enable shared lock execution.
- Cargo `workspace.default-members` selects packages for root commands.
  Renovo checks these selectors after adding automatic path members and
  retains every owner for shared lock decisions. A nonmember or unmatched
  selector emits one warning per root and blocks shared resolution.
  An observed excluded directory is accepted only when the original
  member selectors also matched it. As in Cargo, regular files are filtered
  out, and a virtual root may select itself without selecting any packages.
  The same pattern and path traversal limits apply. The inheritance oracle
  compares 16 synthetic cases with offline Cargo metadata and checks that
  planning preserves all three child manifests even for invalid defaults.
- Cargo package names must be unique across the owner package, explicit
  members and automatic path members. An excluded package or another
  workspace may reuse a name. A missing name in a partial snapshot supplies
  no identity. Diagnostics omit the package name.
- Match directory paths using case-sensitive `*`, `?` and recursive `**`.
  A single star does not cross a slash. Paths are rooted at the declaring
  manifest's directory. The matcher ignores descendants of `node_modules`.
  Absolute paths, parent traversal in globs, backslashes, character classes
  and conflicting claims are rejected. Cargo does not accept brace expansion.
- A positive selector matching no observed manifest or an unresolved
  explicit Cargo parent generates a warning. Capturing only some of a
  wildcard's matches can still leave a partial graph without warnings.
  For Cargo `*` and literal-prefix `apps/*` patterns, observed child
  directories without a Cargo.toml also produce a warning. Regular files
  at the wildcard level and explicitly excluded directories are ignored.
  The same README-only directory beside an npm member was skipped by
  `@npmcli/map-workspaces` 5.0.3 in a filesystem probe. The Cargo check
  applies only to Cargo owners.
  This inventory scan charges the shared Cargo path budget for each
  observed file and any additional exclusion checks. Empty directories
  and omitted trees remain invisible. A complete source snapshot is
  essential before acting on membership.
- Limits are 16,384 manifests, 256 roots, 4,096 patterns, 512 bytes per
  normalized pattern and four million potential pattern/manifest pairs.
  npm arrays and object-form `packages` lists stop decoding at the first
  excess entry. The raw bound allows four additional bytes for `!`, `./`
  and a trailing slash. Cargo lists are checked before copying paths out
  of the TOML document. Literal paths borrow their normalized text. Only
  selectors containing `*` or `?` require a compiled glob. With positive
  literals only, discovery sorts the borrowed paths once and uses binary
  search per candidate. Normalized duplicates share a single match flag.
  Inputs are charged in full before this optimization.
  Repeated identical globs count against both input and matching budgets.
  Discovery compiles each raw glob once per polarity, retaining repeated
  events for npm exclusion processing. Each owner has a separate budget
  of four million exclusion comparisons. Missing positive patterns
  continue to warn even if the same glob also excludes paths.

### npm member identity

Within one owner, two included npm members with the same package name
fail discovery. Excluded paths and other workspaces have independent
namespaces. For a missing or empty name, the fallback is the directory
basename, including its immediate scope when present. For example,
`apps/cli` becomes `cli` and `apps/@team/cli` becomes `@team/cli`.
The workspace report and duplicate-name error omit the package names.

Synthetic filesystem checks with `@npmcli/map-workspaces` 5.0.3 confirmed
duplicate explicit names, duplicate fallback names and a scoped fallback
colliding with an explicit name all produced `EDUPLICATEWORKSPACE`.
The same checks allowed an excluded duplicate and distinct scoped and
unscoped packages.

### Literal npm workspace alternatives

For an npm declaration such as `["packages/{web,api}", "!packages/api"]`,
discovery checks both paths and assigns only `packages/web/package.json`
to the shared lock. Adding `"packages/api"` at the end restores that member.
Both forms matched the filesystem and virtual lockfile results from
`@npmcli/map-workspaces` 5.0.3 in npm 11.21.3 on synthetic packages.

Use one brace list as a complete directory segment in a positive selector.
Each list accepts 2–16 literal names, each 1–128 ASCII letters, digits,
underscores, hyphens, periods or `@` characters. Normal path safety checks
still apply. Each arm counts toward both discovery budgets. An absent arm
raises the same incomplete-membership warning as a missing literal path.

In a declaration using braces, put all brace selectors before exclusions.
Other selectors must be literal paths, without a trailing slash on an
exclusion. A negated brace or wildcard can
interact with later inclusions by cancelling a whole npm exclusion, so
these combinations are rejected. Brace discovery does not enable implicit
membership in `verify-workspace`, which still requires explicit paths.

### Replaying the npm membership cases

With Node 24 and npm 11.21.3 installed, run
`python3 -B scripts/npm_workspace_oracle.py --capture` to verify the
twenty-nine synthetic reference outcomes using npm's bundled
`@npmcli/map-workspaces` 5.0.3. Three inputs are expected to produce
duplicate-name errors. The command reports `compared_with_renovo: 0`
in this mode. Run the comparison with the built planner using
`python3 -B scripts/npm_workspace_oracle.py --binary target/release/renovo`.
The accepted cases compare member paths, the shared lock's affected
group, lock blockers and each job's update-to-directory assignment.
The standard, reference and candidate lanes call the offline comparison
from `scripts/rehearse.py` once per binary. Reproduce it without npm or
Node using `python3 -B scripts/npm_workspace_oracle.py --replay target/release/renovo`.
The live probe reads disposable
synthetic files and does not install packages or execute project code.

The offline replay also reports `diagnostic_owners` separately from the
29 npm observations. It passes ten owners in one planner request. For
each of five npm roots it checks every marker directory against each
manifest using a full path component boundary. Four roots receive
4, 4, 6 and 4 conflicting marker paths respectively. The independent
root and the colocated Cargo workspace receive no lock changes.
The fixture distinguishes `app/u`, `app/ui` and `app/u-extra`, and
covers markers above, between and alongside member packages.

Four more owners exercise pnpm tool and project documents. A matching
tool pin and root importer retain only the shared-resolution hold.
A missing project root, a repeated quoted root and a tool version
mismatch must also produce `unverified_pnpm_importers`. The replay
checks that each of the 18 catalog updates appears exactly once across
11 npm jobs, even when one marker affects several owners. A second
pass adds six noncanonical lock or marker paths. Five owners must
report eight additional conflicts in total. An uppercase directory
prefix remains outside the affected roots. The complete plans must
otherwise agree, including manager selection, dependencies and jobs.
This compares Renovo's diagnostics to synthetic expectations. It does
not attribute those expectations to npm or pnpm.

## Execution boundary

Membership is diagnostic. Job partitioning still uses manager and manifest
parent. A workspace declaration grants no credentials, additional files,
shared writable directory or permission to regenerate the shared lock.
Package manager execution for multi-manifest workspaces requires separate
validation of the full input set and the resulting shared artifact.

## Planning shared lock changes

For each workspace touched by a proposed group, `discover_for_plan` adds
a `shared_lock` field. The following example has two groups affecting the
same lock. Each group would require its own transaction against its own
base revision. A path appears at most once per group. Direct edits to a
canonical or competing lockfile at a root or member directory also appear
in the affected group, even for custom managers. Cargo and npm scopes stay
separate when both own the same directory. These lock paths are rejected
by the same single-manifest guard as their owners.

The planner indexes member directories by ecosystem and scans supplied
lockfiles once for conflicts. This avoids building up to six hypothetical
lock paths for each JavaScript package. The mixed scale fixture previously
required 13,325 candidate paths for this step. The current scan checks only
observed lock inputs and handles pnpm markers separately. The count follows
from the fixture layout and supported formats, independently of measured
RSS and latency.

```json
{
  "affected_groups": {
    "frontend": ["apps/packages/web/package.json"],
    "tooling": ["apps/package.json", "apps/packages/web/package.json"]
  },
  "conflicts": [],
  "blockers": ["shared_resolution_disabled"]
}
```

Every entry has `shared_resolution_disabled`. A missing root lock adds
`missing_base_lock`. A member lock or competing npm lock format at the
root or member adds `conflicting_locks` and lists the paths in `conflicts`.
Any unresolved membership warning in the supplied graph conservatively adds
`incomplete_membership` to all affected workspaces. This includes observed
Cargo dependency, package or lint inheritance without an identified owner.

The dispatch generator, native npm candidate builder and batch validator
refuse known shared manifests and snapshots with unresolved membership.
Always include ancestor manifests and all member and lock files in the
snapshot. A missing ancestor can hide a workspace declaration from these
checks. A single-manifest input alone cannot establish independence.

An explicit [pnpm shared-lock proposal](pnpm.md#explicit-shared-lock-proposal)
can reconstruct one reviewed leaf-only workspace independently of worker
dispatch. The planner still reports the shared-resolution hold for every
owner. The proposal does not grant publication rights.

### pnpm shared importer inventory

For a touched pnpm owner with a base lock, `unverified_pnpm_importers`
means the planner could not match the complete set of direct importer
paths to observed workspace members. The planner compares member
directories relative to the owning marker. A root package requires
`.` in the lock, while a virtual root must omit it. For example, offline
pnpm 11.25.0 generated `apps/cli` and `apps/lib` for a virtual workspace
with a local `workspace:*` link and added `.` when the same workspace
included a root package.

This diagnostic reads a v9 lock of at most 8 MiB. It accepts one
`importers` map, optional settings, catalogs, packages and snapshots
sections and an optional separate pnpm tool document matching the root
`packageManager`. The latter uses the same document boundary check as
the pnpm preview. Only importer keys are compared. Missing, extra,
duplicate and unsupported keys add the blocker. Nested declarations,
link targets and package resolution remain unverified. Both successful
and failed inventories retain `shared_resolution_disabled`.

Three public inputs illustrate the distinction. The pinned
[yaml-dts-gen](https://github.com/mkusaka/yaml-dts-gen/blob/9f7650f66c105039a010c4036452958ee9ae72ae/pnpm-lock.yaml)
and [json-dts-gen](https://github.com/mkusaka/json-dts-gen/blob/54057a3108885630b99ad9e008a697a94f996b26/pnpm-lock.yaml)
locks each have one project importer. The
[ts-no-unused lock](https://github.com/mkusaka/ts-no-unused/blob/9f670e6ec0659a9a763b2ddada38d3f39eeb6558/pnpm-lock.yaml)
has a separate pnpm 12 tool document as well. All three select just
the root package. The tool importer cannot stand in for a missing
project importer.

### Nested standalone pnpm age control

Run the optional synthetic scale check with a trusted Renovo executable.

```sh
python3 -B scripts/nested_age_scale.py --binary target/release/renovo
```

The replay starts with 512 nested standalone pnpm projects. Each has a
sibling v9 lock with one verified direct range. All 512 updates land in
the same installed-age group. Adding 32 unrelated npm workspaces with
256 total members preserves that group exactly and leaves those owners
without affected-group records. The third run adds one update to a member
of workspace 17. Only that owner gains an affected group and the
`shared_resolution_disabled` hold. The standalone group remains identical.
The script reports each run's elapsed time without applying a timing gate.

### npm shrinkwrap precedence

The plan folds ASCII case when detecting conflicting lock basenames
and pnpm workspace markers. Directory spelling remains exact. Only a
canonical filename can select the manager or satisfy the base lock
requirement. For example, `NPM-shrinkwrap.json` beside `package-lock.json`
is a reported conflict, while `CARGO.LOCK` alone leaves `Cargo.lock`
missing. Changes to these files are attributed to their original paths.
Each copy of a noncanonical marker propagated to a workspace consumes
its path length plus one byte from the existing marker budget.

A root `npm-shrinkwrap.json` is the diagnostic npm lock even alongside
`package-lock.json`. Any competing root format or member lock still adds
`conflicting_locks`. The explicit shared transaction only accepts its
reviewed package-lock inputs. A shrinkwrap cannot authorize a new resolver
job or a shared commit.

An independent package can also have a shrinkwrap. Manifest approval,
native package-lock generation, worker admission and verified lock batches
hold changes to a package.json or package-lock.json beside a supplied
shrinkwrap. The Git resolver preflight, local publisher and staged diff
reader also inspect the tracked base even if the request omitted that
file. Restoration repeats the check. An old conflicting branch can still
be withdrawn, leaving its recovery ref intact. The comparison folds ASCII
case on the companion filename only. A sibling directory or an unrelated
ancestor package remains independent. The Git inventory uses the existing
8 MiB path budget and 4,096-byte per-path limit.

The npm replay checks the chosen filename and virtual membership with
npm's bundled Arborist. In separate npm 11.21.3 offline probes,
`npm install --package-lock-only --ignore-scripts` wrote workspace records
to shrinkwrap both alone and alongside an unchanged package-lock. With a
Yarn lock and no shrinkwrap, npm wrote records to both the Yarn lock and
a package-lock. A competing format therefore remains a blocker.

### Bun and Yarn workspace locks

For a `package.json` workspace with only a root `yarn.lock`, `bun.lock` or
`bun.lockb`, diagnostics identify the Yarn or Bun owner and that lock path.
Competing root formats retain the npm conflict report. This labels the
shared artifact only. Each manifest still gets its own job and selects its
provider independently. A root Bun lock does not switch every child job
to Bun or grant it Bun credentials. Binary locks are markers only.

An independent npm job holds when its package directory already contains
a Yarn, Bun or pnpm lock. A generic manifest-only review can retain one
of these formats, but cannot silently choose between multiple locks.
Git checks the approved base for competing inputs before creating,
staging or restoring a branch. A pnpm workspace marker at the package
directory or an ancestor prevents independent publication. Marker checks
use full directory components, so `app/u` does not match `app/ui`.
The dedicated Yarn, Bun and pnpm commands still require their own
reviewed pair and reject competing manager configuration.

The Yarn and Bun reference checks extend their leaf snapshots with an
additional workspace package to exercise grouping and isolation. These
synthetic planner checks do not establish native workspace regeneration
or equivalent package-manager behavior.

### Internal npm dependencies

For snapshot-based plans, Renovo defaults `updateInternalDeps` to
`false` for npm dependencies in observed npm or Yarn package.json
workspaces. An explicitly named child identifies internal declarations in
its root and fellow members. Matching uses the local key of an npm alias,
even when its registry target differs. A sibling workspace with the same
registry target keeps its own lookup. A folder-derived identity, unmatched
member declaration, virtual pnpm root or Bun owner does not establish an
internal dependency in this profile. Ambiguous ownership fails discovery.

Set `{"updateInternalDeps":true}` to include internal declarations, or
set the boolean inside `npm` to override the repository value. Package
rules and other managers cannot set this option. Name matching does not
depend on a satisfying version, so a Classic registry fallback can remain
internal for Renovate planning while the lock projection below reports
an unverified link.

The [snapshot planner](../src/planner/internal.rs) reuses the discovery
index for lookup filtering and keeps the same graph for lock aggregation.
The CLI retains the original extraction count and unfiltered `extract`
result. Online plans run [policy preflight](security.md#explicit-public-plans)
on the remaining rows before matching public metadata permits. If no
rows need a lookup, use the offline plan. Empty permits are rejected.
The file-aware library planner uses the same identity checks. APIs without
source manifests cannot infer membership.

The npm workspace replay includes three named members connected by
production and development dependencies. The snapshot supplies releases
only for the shared registry leaf. The plan must retain all five extracted
declarations, schedule exactly the two leaf consumers and report the
shared-resolution hold. The replay compares both manifest edits byte for
byte, applies the independently checked lock and requires an empty second
plan with the same membership. No registry lookup or credentials are used.

Exact npm tool declarations in `packageManager` and
`devEngines.packageManager` follow the same local-key rule. For example,
a child named `yarn` suppresses a root `yarn@4.0.0` lookup by default.
A child named only `@yarnpkg/cli-dist` does not. Explicitly enabling
`updateInternalDeps` restores that lookup under the registry target
`@yarnpkg/cli-dist`, while `ignoreDeps` matches the declaration key
`yarn`. A direct dependency on `@yarnpkg/cli-dist` keeps its own name.

The [Yarn replay](../scripts/yarn_oracle.py) checks nine declaration
identities with pinned Renovate's `detectMonorepos`, including aliases
in both directions, a mismatched internal version and an independent
owner, plus five tool collisions. With the pinned checkout, five policies feed those declarations
through Renovate's `fetchUpdates`. The probe sets `ignoreDeps` for every
local key and disables updates so that an eligible lookup stops at
`ignored` while an internal dependency stops earlier at `internal-package`.
The 45 decisions cover defaults, explicit values and npm override precedence.
Each Renovo policy uses offline releases and checks the selected updates,
affected files and exact manifest patch bytes independently. This comparison
grants no publication or workspace execution capability.

### Yarn Classic workspace diagnostics

For affected Yarn owners the [read-only projection](../src/lockfile/yarn/workspace.rs)
checks private roots with literal or immediate directory array selectors
and explicitly named, stable-version child packages. Identical descriptors
from several packages are combined. Direct local references must match the
child version using the [Classic selector subset](lockfile.md#read-only-yarn-classic-graph).
The remaining external descriptors must cover the entire Classic lock
graph. Registry records shadowing child names remain unsupported. A
local-only workspace can have an empty Classic lock with the v1 header.

The projection checks at most 1,024 child manifests, 1 MiB per manifest,
4 MiB of manifests in total, 4,096 declared dependency entries and an
8 MiB lock. Divergent selectors for one name, unrecognized fields, stale
records and mismatched versions all add `unverified_yarn_workspace`.
A leading Berry `__metadata:` section adds `unsupported_yarn_berry`.
These diagnostics retain the observed owners and the shared execution
hold. They cannot establish the completeness of a partial snapshot.

An offline `yarn workspaces info` comparison with Classic 1.22.22 and
scripts disabled confirmed that a local 1.2.3 matched 1.2.3, ^1.0.0 and
`*`. It reported mismatches for 1.2.4 and `workspace:*`, ignored a
versionless member and rejected a non-private root. A mismatch can trigger
a registry lookup in Classic. Renovo leaves that case unverified.
The synthetic planner replay checks a repeated external descriptor, a
missing child version, an empty stale lock and the Berry distinction.

To repeat the seven local-link checks, supply the original npm archive
to `python3 -B scripts/yarn_workspace_oracle.py yarn-1.22.22.tgz --binary target/release/renovo`.
This optional comparison requires Node. It verifies the archive against
its pinned SHA-512 digest before extraction, uses a disposable home,
runs only `workspaces info` and checks the planner's hold reasons.

### pnpm membership and lock guards

A `package.json` without npm workspace declarations can use a sibling
`pnpm-workspace.yaml` containing a literal `packages` list. The
diagnostic owner is `pnpm`, its root manifest is `package.json`, and the
shared lock path is `pnpm-lock.yaml`. A directory without a root
`package.json` uses the marker itself as the declaring manifest. No
synthetic package or extra job is created. For example:

```yaml
packages:
  - 'apps/*'
  - '!apps/docs'
```

The reader accepts this block form, an unindented list or a single inline list.
Use positive literal or wildcard patterns before quoted exclusions.
Whitespace-separated comments and one trailing comma in inline lists are
accepted. One flat `catalog` mapping can precede or follow the list. Each
entry uses two spaces of indentation, a unique plain or quoted package
name (quote scoped names), and a SemVer value optionally prefixed by
`^`, `~` or `=`. The reader borrows at most 4,096 names of at most 214
bytes each. A pin may contain at most 96 bytes. An invalid entry drops
the entire membership declaration.

After the list and optional catalog, ownership discovery accepts five
top-level policy settings at most once each. `minimumReleaseAge` takes a
canonical unsigned 32-bit decimal integer. `minimumReleaseAgeStrict`,
`strictDepBuilds` and `blockExoticSubdeps` accept only `true`, and
`trustPolicy` accepts only `no-downgrade`. These settings do not change
the selected paths. The planner does not apply the settings or infer
permission to run installs. For example, the
[public yaml-dts-gen declaration](https://github.com/mkusaka/yaml-dts-gen/blob/9f7650f66c105039a010c4036452958ee9ae72ae/pnpm-workspace.yaml)
selects just the root package with all five settings present.

YAML aliases, named catalogs, complex scalars, other settings, a
`.yml` spelling and unsupported forms remain
conservative lock guards. Explicit npm declarations retain
their own owner and report a competing pnpm marker.

Always supply both `pnpm-workspace.yaml` and `pnpm-workspace.yml` when present
in the project directory or any ancestor. Either marker blocks independent
npm lock generation and validation throughout its tree, even for excluded
packages, empty markers and unrecognized YAML. Sibling trees and Cargo jobs
remain independent. Competing markers above or alongside a root or member
are reported once. Catalog extraction remains separate. A direct marker
update is associated with every JavaScript workspace containing a manifest
at or below the marker directory. Duplicate updates and multiple members
do not duplicate a path. Propagation charges the group and path byte lengths
plus one per distinct association against a four-million-unit budget.

For marker propagation and conflict checks, the planner walks directories
from each member towards the root. When the previous member shares a
directory, that directory and its ancestors have already been checked.
The planner retains the previous path and the matching marker set. A
regression test counts 1,162 marker lookups per pass for 1,000 sibling
packages below a 160-component root, down from 163,161 with independent
ancestor walks. The counts measure directory probes only.

Local `pnpm 11.25.0` recursive list probes covered block and inline selectors,
an excluded directory, hidden directories, recursive parent membership
and a virtual root. The eight cases include both positions of a default
catalog, a scoped package and two policy examples selecting the root
alone or the root and its application packages.
The pinned `scripts/pnpm_oracle.py` replay compares the same synthetic inputs
with the Rust planner in the reference lane.

## Explicit npm workspace review

The ordinary single-manifest commands continue to reject shared ownership.
The separate `verify-workspace GROUP BASE_SHA` command checks a complete
transaction supplied by a trusted operator. The operator must bind the
group to a reviewed plan and authenticate all release records independently
of any resolver. The command takes one JSON object over stdin with these
fields.

| Field | Required value |
| --- | --- |
| revision | Full approved base commit matching the argument |
| group | Exact reviewed Group including name and updates |
| files | Root package.json, every declared member package.json and root package-lock.json as file contents |
| members | Unique relative paths to all member manifests, excluding the root |
| candidates | One proposed package-lock.json from the resolver |
| trusted | One verified npm release record per affected member and package |
| archives | One object per unique package with package and tgz_base64 fields |

The CLI accepts one repository-root workspace and up to 64 explicit
members. Each compressed payload must match the SHA-512 integrity in the
independently trusted receipt and the proposed root lock. The supervisor
checks the bytes without extracting or executing the archive. Verification returns counts only. The isolated resolver must
never supply the complete envelope or choose the members. The operator
must supply the full reviewed snapshot and corresponding release records.
No live lookup or package installation runs in either command.

`branch-workspace GROUP BASE_SHA` adds Git checks. It captures every
reviewed manifest and the original lock from the approved revision,
including unchanged members. It checks for competing lockfiles at the
root and each member, then commits the verified manifest changes and
candidate lock to one create-only local ref. A conflicting lock, stale
input, unapproved release or changed target rejects the whole transaction.

The controller can use [workspace_review.current](../scripts/workspace_review.py)
for a single npm group before local branch creation and each retry. Supply a
trusted `plan` callback that accepts a snapshot and returns the CLI JSON bytes,
the reviewed request, approved base, configuration, release catalogue, current
Unix time and independently verified publication timestamps. The helper sends
only planning inputs. Archives, receipts and resolver candidates stay outside
that call. It checks the exact updates and job partitions, checked files,
workspace membership and shared lock diagnostics. It requires one group and
the ordinary shared-resolution hold, with no other blockers or warnings.
A false return or an exception stops the operation.

This check does not establish the authenticity or freshness of caller inputs.
The controller owns those checks. The standalone `branch-workspace` command
does not consult a clock or reevaluate policy. Never reuse a previous planning
result as approval for a later retry. The archive rehearsal exercises both
Git object formats in separate runs, with synthetic timestamps around the
release threshold and schedule close.

## Tracked ancestor ownership

Before a locked worker starts or an independent local branch is created,
Renovo checks the approved Git tree for ancestor `package.json` files even
if the submitted snapshot omits them. It reads at most 256 ancestor blobs
and 8 MiB of contents. The existing workspace matcher checks only whether a
target directory belongs to a tracked declaration. Unrelated siblings and
explicitly excluded targets stay independent. Invalid declarations, ambiguous
membership and exceeded budgets stop the operation. The working tree cannot
override the reviewed revision.

The explicit npm workspace transaction checks its own root and every member,
including unchanged members. Intermediate owners still cause a hold.
Staging and restoration check ancestor declarations again. A diff changing
the root `package-lock.json` can represent a reviewed root transaction,
so those checks still require the operator's independent tree approval.

## Scheduled npm groups

The reference lane runs `scripts/age_migration_oracle.py` on the two-member
`fixtures/npm-workspace` snapshot. It combines Renovate's independently
captured monthly UTC window with its patch release-age threshold. Renovo
migrates the one-day policy with `--renovate-age-buffer`, including the
30-minute buffer. At 03:59:59 UTC on January 1 the release is one second
too young. At 04:00:00 and 04:59:59 both manifests must change together.
At 05:00:00 the window closes.

The replay checks the exact manifest previews and the shared resolution
hold. It also checks a missing release timestamp, a minimum group size of
three, a stricter age rule on one member and convergence on the reviewed
after-snapshot. These are new-group planning checks. They do not run
Renovate's live branch workflow or authorize a shared lockfile write.

### pnpm importer age under contention

The synthetic `pnpm-age` profile generates 64 pnpm importers with 64
direct dependency declarations each. Half the importers meet the
grouping age threshold. The planner must place each declaration in the
correct group, report no warnings and preserve the shared lock hold.

From the Renovo checkout, select a trusted local Linux build in
`RENOVO`. The following procedure checks three serial reports, then
runs three batches of four identical planners. A separate batch samples
proportional set size when Linux exposes process memory accounting.

```sh
PYTHONPATH=scripts python3 -B - "${RENOVO:?}" <<'PY'
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import sys
import time

from compare import require
from parallel_memory import NoOverlappingSample, observe
from scale_gate import concurrent_batch
from workspace_scale import OUTPUT_LIMIT, check_ownership, ownership

profile = "pnpm-age"
binary = str(Path(sys.argv[1]).resolve(strict=True))
snapshot, members, declarations = ownership(profile)
serial = []
reference = None
for _ in range(3):
    start = time.monotonic_ns()
    run = subprocess.run([binary, "plan"], input=snapshot, env={},
                         capture_output=True, timeout=30, check=True)
    serial.append((time.monotonic_ns() - start) / 1_000_000)
    require(not run.stderr and len(run.stdout) <= OUTPUT_LIMIT)
    check_ownership(run.stdout, profile, members, declarations)
    if reference is None:
        reference = run.stdout
    else:
        require(run.stdout == reference)

digest = hashlib.sha256(reference)
batches = [concurrent_batch(binary, [(snapshot, digest.hexdigest())] * 4,
                            65536, max_total_kib=196608,
                            output_limit=OUTPUT_LIMIT) for _ in range(3)]
try:
    overlap = observe(binary, [(snapshot, digest.digest())] * 4,
                      output_limit=OUTPUT_LIMIT)
except (NoOverlappingSample, PermissionError):
    overlap = None

print(json.dumps(dict(declarations=declarations,
                      serial_median_ms=statistics.median(serial),
                      report_sha256=digest.hexdigest(),
                      batches=batches, overlap=overlap), sort_keys=True))
PY
```

In one local run, each of the 12 concurrent planner reports matched the
serial report digest across 4,096 declarations per child. The serial
median was 223.096 ms. The three slowest children within their batches
took 436.933, 362.280 and 467.536 ms. Sums of the four individual peak
RSS readings were 52,156, 51,944 and 51,968 KiB, under the 192 MiB batch
limit. The largest individual child peak was 13,160 KiB, under 64 MiB.

The overlap batch also matched the serial report. Across 71 complete
Linux `smaps_rollup` sweeps, the largest sampled sum was 52,288 KiB RSS
and 26,244 KiB PSS. The sum of individual peaks is a conservative budget
check and those peaks can occur at different times. An overlap sweep
reads each process in sequence. Its maxima are sampled estimates, and
RSS counts shared pages for each process while PSS apportions them.
Timing and memory depend on the host and scheduler. The measurements
cover offline planner processes on the synthetic workload. Worker
memory, installation and production throughput remain outside this check.
