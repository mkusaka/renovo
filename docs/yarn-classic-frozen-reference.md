# Fixed Yarn Classic frozen acceptance (inert fixtures)

This is an independently fixed **Yarn Classic 1.22.22** runtime comparator for
the existing highest-existing-version Yarn preview. It is separate from the
[fixed standalone deduplicator](yarn-deduplicate-tool-reference.md) 6.0.2 replay
and the pinned Renovate parser/projection. These three observations concern
the bounded fixture subset, not the real Renovate runtime's unversioned npx
choice, arbitrary registry resolution, arbitrary Yarn install scripts, or
write/publish authority.

Official package release:

- [Yarn Classic v1.22.22](https://github.com/yarnpkg/yarn/releases/tag/v1.22.22)
- [Registry package artifact](https://registry.npmjs.org/yarn/-/yarn-1.22.22.tgz)
- Compressed size **1,238,429**; SHA-256
  `c17d3797fb9a9115bf375e31bfd30058cac6bc9c3b8807a3d8cb2094794b51ca`;
  SHA-1 `ac34549e6aa8e7ead463a7407e1c7390f61a6610`;
  official SHA-512 SRI
  `sha512-prL3kGtyG7o9Z9Sv8IPfBNrWTDmXB4Qbes8A9rEzt6wkJV8mUvoirjU0Mp3GGAU06Y0XQyA3/2/RQFVuK7MTfg==`.
- All 11 regular member names, sizes, and SHA-256 digests fixed by the
  comparator (5,340,487 bytes). Exactly one official bundled CLI, zero runtime,
  optional, or peer dependencies. The package's preinstall is present, **not
  run**. No npm install or npm lifecycle is used to bootstrap the tool.
  Extraction is manual, exact allowlist only; no symlinks, special/sparse
  entries, duplicates, or arbitrary paths. The official archive is supplied
  explicitly; the comparator performs no downloads.

## Isolation and invocation

On Linux x86-64 only (fixed Node 24.22.3 and its dynamic system libraries), with
`unshare` and `bubblewrap` supported by the host:

```sh
python3 -B scripts/yarn_classic_frozen_reference.py PREPARED_PINNED_RENOVATE \
  --archive VERIFIED_YARN_1_22_22_TGZ --node PINNED_NODE_24_22_3 --binary RENOVO
```

An initial attempt with Node's `--permission` denied Yarn's own legacy
`process.binding()` package validation. No frozen acceptance was claimed from
that failure. The actual pass used kernel isolation instead, not an
unrestricted Node invocation:

- Outer user/network namespace via `unshare -Urn`, inner bwrap user, mount,
  PID, IPC, UTS and supported cgroup namespace with the already isolated
  network namespace retained. Nested user namespaces disabled; all caps
  dropped; no-new-privileges checked; clean environment; die-with-parent.
- Exactly the fixed Node binary, seven required platform runtime-library files
  and extracted official tool mounted read-only. The host filesystem,
  workspace, HOME, /etc and credentials are not mounted; no shell or package
  manager is supplied. The only writable host-backed directory is the new
  fixture/cache/mirror directory. /tmp, /dev and new proc are private runtime
  mounts.
- Every fixture first passes an independent trusted Node preflight: distinct
  net/mount/PID namespaces, no effective capabilities, no-new-privileges,
  loopback-only and empty/no data routes, read-only runtime/tool open denied,
  fixture-private temporary write succeeds, host paths absent and environment
  key allowlist. Failure holds; there is no fallback to an unrestricted
  invocation.
- Fresh project, cache, offline mirror, home and config each time. Only
  checked-in synthetic tarballs with one regular package.json and no code,
  scripts, peer or optional dependencies. `install --offline --frozen-lockfile
  --ignore-scripts --non-interactive --no-progress --no-bin-links`; explicit
  rc/cache/global paths, no default rc, no inherited registry, no real repo.
  The test verifies exact unchanged manifest/lock bytes and all installed
  package metadata, reachable copies, exact dependency edges and version
  resolution.

## Actual result

Using native immutable pre-existing binary SHA-256
`437e69fb0f9f286c29184f2aa457d35cac780ffa6e20c832f6d23e1e6f104669`
(Gradle reviewed-stage wave), official Yarn Classic 1.22.22 and Node 24.22.3:

| Bounded fixture | Original installed copies | Deduped installed copies | Frozen acceptance |
| --- | ---: | ---: | --- |
| partial | 4 | 4 | 2/2 |
| collapse-identical-edges | 5 | 4 | 2/2 |
| highest | 5 | 4 | 2/2 |
| scoped-zero | 5 | 4 | 2/2 |
| no-op | 3 | 3 | 2/2 |

All **10/10** cold frozen installs passed; package.json, yarn.lock and every
mirror receipt remained byte-identical. All actual identities and resolved
edges matched the corresponding original or proposed selector map; this is
not an assertion that original and deduped graphs have identical versions.
Missing mirror archive was rejected in offline mode without changing manifest
or lock or any other mirror entry. Replacing one correctly named mirror
archive by a different valid inert archive was rejected: Yarn evicted only
the invalid receipt, then reported the exact target URL could not be fetched
offline. Thus **2/2** negative cases held; byte-exact project files remained
unchanged. No network or package scripts were used. No general solver,
network, plugin, workspace, dependency-script, or live-registry claim.

## Existing authority observation (before any typed Yarn dedupe change)

Separately, the four moving admitted previews were each materialized as an
exact local **lock-only** Git candidate in disposable SHA-1 and SHA-256 test
repos (8 cases); no external repository was touched. For the same immutable
native binary, generic `stage-check BASE TREE COMMIT` succeeded 8/8,
`withdraw-local` 8/8, generic `restore-local` 8/8 and the recovered generic
stage check 8/8. HEAD, index, checked-out files and exact candidate lock blob
remained unchanged. This generic boundary did not distinguish a candidate
with the independently frozen, typed preview receipt from a lock-only
candidate with merely matching committed tree identity. The observation is
not an endorsement of broader generic authority. A separate receipt-bound
local-only route can preserve the existing paired Yarn manifest/lock and
verified-group routes while distinguishing this bounded lock-only operation.

## Separate reviewed local operation

The independent supervisor may use the exact native preview and independently
frozen bytes to form a distinct sealed request (not the ordinary release plan):

```json
{
  "schema": 1,
  "revision": "EXACT_BASE_COMMIT_SHA",
  "input": {
    "schema": 1,
    "manifest": "ORIGINAL_PACKAGE_JSON",
    "lock": "ORIGINAL_YARN_LOCK",
    "trusted": []
  },
  "frozen": {
    "yarn_version": "1.22.22",
    "yarn_archive_sha256": "c17d3797fb9a9115bf375e31bfd30058cac6bc9c3b8807a3d8cb2094794b51ca",
    "manifest_sha256": "EXACT_MANIFEST_SHA256",
    "before_lock_sha256": "EXACT_ORIGINAL_LOCK_SHA256",
    "after_lock_sha256": "EXACT_INDEPENDENT_FROZEN_LOCK_SHA256"
  }
}
```

Here `trusted` represents the complete archive metadata/bytes roster required
by the existing preview (the illustrative empty array is **not valid**). The
supervisor must independently inspect the actual archive package metadata and
registry identity and observe the frozen acceptance. The declared digests, official fixed tool archive hash and
version bind that evidence to exact bytes; they do not prove the supervisor
executed Yarn, attest a remote system, or grant publication authority. The
native verifier independently reconstructs and checks the complete projection,
including each bounded SHA-512 archive hash, and compares both source and
replacement SHA-256 fields. The URL SHA-1 fragment is a bound locator, not a
second native archive digest; the fixed independent fixture oracle verifies
both archive digests. No package is inflated, installed or executed here.

```sh
renovo branch-yarn-dedupe-highest BASE_SHA < sealed.json
renovo stage-check-yarn-dedupe-highest BASE_SHA TREE_SHA COMMIT_SHA < sealed.json
renovo withdraw-local BASE_SHA TREE_SHA COMMIT_SHA
renovo restore-yarn-dedupe-highest BASE_SHA TREE_SHA COMMIT_SHA < sealed.json
```

The local branch is create-only and content-addressed, hence the identical
live candidate may be observed on retry but a withdrawn one cannot be silently
recreated. The exact unchanged root package.json and changed yarn.lock are
bound to the real committed base; no-op holds. The full tracked root roster
must be bounded, regular, portable and casefold-unique, with no alternate
package manifest, lock, workspace, manager config/runtime, vendored archive,
symlink or submodule. Unrelated regular code/documents remain possible.
Working files and index are preserved; no worker or remote runs. The typed
stage check is read-only and rechecks both exact committed blobs, the complete
single regular-file diff, tree, sole parent, current HEAD and live/recovery
ref state. Typed restore uses the same sealed receipt and CAS. Generic
`stage-check` and `restore-local` now hold every Yarn lock change without a
changed same-directory canonical package.json; paired Yarn updates and
verified multi-manager group paths remain governed by their previous checks.
Withdrawal remains possible. No generic or remote authority is extended.

The comparator's optional `--reviewed-local` separately checks four moving
fixtures in disposable local Git repositories, exercises the typed local
transitions and freezes the exact resulting committed candidate bytes. This
is an additional native/actual fixture gate, not a general solver proof.

### Verified local result

The exact native source `32bfbd8c51387b730a3f8a9e80860ef6d34b3824881ed363667b7c80724cffce`
was compiled in a fresh private target with official Rust 1.101.0, mold,
and locked offline dependencies. Focused Nextest ran **647/647** with 13
existing skips across twelve binaries including the library; Clippy passed with
warnings denied and formatting/diff checks passed. The old paired Yarn
leaf, existing development pin branches, pnpm workspace, generic ordinary
artifact guard and npm/Cargo/Bundler verified mixed group regressions passed.
All four moving graphs exercised SHA-1 and SHA-256 disposable Git repositories
(eight native exact local transitions), dirty operator index/checkout
preservation, receipt and hidden-owner rejection, no-op hold, candidate
mode/extra-path/wrong-blob controls and exact recovery.

The immutable checked debug executable SHA-256 was
`b33a2aa1511898885cfeabc5bf66af8ebbabda7c45bdefae1d5d15bf251186dc`.
The fixed Yarn Classic comparator with `--reviewed-local` replayed the
10 original/deduped cold installs plus four actual receipt-bound
local branch/recovery results (partial SHA-1, collapse SHA-256, highest
SHA-1, scoped SHA-256), and independently rejected both negative mirror
cases. **16/16** kernel preflights and expected outcomes; exact original
project files, index and HEAD preserved for all four Git candidates, no
generic stage or restore grant, typed restoration and retry verified.
The four actual frozen committed graphs had exactly the same package
identities, reachable copies and dependency edges as their corresponding
expected deduped fixture. No real registry or package scripts ran.

The separate fixed yarn-deduplicate 6.0.2 comparator again matched all
five admitted bytes and semantics, five repeat no-ops, and native two
conservative wider-case holds. Python 3.12 and 3.13 all 20 Yarn static
regression tests passed each. These are exact, bounded local fixture results,
not evidence for remote stage, general Yarn solver behavior, arbitrary
workspaces, or formal end-to-end proof.
