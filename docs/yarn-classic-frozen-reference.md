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
