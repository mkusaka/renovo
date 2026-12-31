# Fixed standalone Yarn deduplicate reference (read-only native scope)

The pinned Renovate source invokes the unversioned
`npx yarn-deduplicate --strategy highest` for the Yarn Classic
`yarnDedupeHighest` policy, then invokes Yarn install. Its production
dependency inventory does not include an exact yarn-deduplicate
version. The original
[pinned parser/range comparison](lockfile.md#highest-existing-yarn-classic-version-preview)
therefore could not establish the real standalone CLI behavior.

This **separate reference-only** comparison pins the official
[scinos yarn-deduplicate npm release](https://www.npmjs.com/package/yarn-deduplicate/v/6.0.2)
6.0.2 and four exact runtime dependencies:

| Published package | Exact version | Compressed bytes | SHA-256 |
| --- | ---: | ---: | --- |
| yarn-deduplicate | 6.0.2 | 17,705 | `280966ca5d7d80d6a298a5a0fbe0e79b09e3bfb51d1091a8241385bf2f857584` |
| @yarnpkg/lockfile | 1.1.0 | 75,114 | `1fc6fdaf70323755351ae9e10c719891a20c03e6d12d4fc940877aece1993944` |
| commander | 10.0.1 | 44,918 | `ea1f4642cf8b38ab798a87915022d00f81bc1d108811a4b635b3926f5a1ff7d2` |
| semver | 7.8.6 | 33,566 | `c6584c324e8b1e5d0403c6c16ee2b25dd61567c13f0449a58820350c21cd71bf` |
| tslib | 2.8.1 | 18,477 | `66f635d5eeabae44807534976913a102cf615b9a045368359c9f79ae6ee2119e` |

The official npm registry's exact release metadata and tarball bytes
were checked against each published SHA-512 SRI and SHA-1. The
[reference tool pin](../scripts/yarn_deduplicate_tool_pin.json)
records the exact official archive URLs, observed SHA-256 and sizes,
dependency closure, all 99 archive members and every regular member's
exact SHA-256 and size. The four dependencies have no runtime,
optional or peer dependencies in these selected releases. This
is a fixed candidate reference, not a claim that unversioned npx
resolves identical versions on every future invocation.

## Bounded reference procedure

Supply the five fixed official archive files under their exact recorded
filenames before invoking the comparator. It never downloads a package
or invokes npm, npx, Yarn install, package lifecycle scripts or package
fixture code. It verifies the archive SHA-256, published SRI and SHA-1,
the exact finite member allowlist, member sizes and content, package
identities and dependency closure before writing any runtime file.
Only regular files and the explicit package directory are admitted.
Absolute/traversal paths, empty or nonportable components, duplicate
or case-folded aliases, sparse/symlink/hardlink/special entries and
bounded compressed/member/expanded size violations hold. Extraction
uses explicit individual writes into a new private temporary directory,
not a general tar extraction command.

The actual fixed standalone CLI is executed via trusted Node 24.22.3
in a private user/network namespace (`unshare -Urn`) with read-only
tool filesystem permissions, write access only to the disposable
fixture and no child/addon permissions. Its entire working directory
contains only the inert synthetic `yarn.lock`; no user repository,
credential, real registry, package or external network route is
available at tool execution. The reference parser from the pinned
Renovate source independently normalizes the before/native-expected/
tool-after/repeat selector-record graphs under Node filesystem
permissions. The five admitted outputs must match exact bytes and
semantic selector records, with repeat byte and semantic no-op.
The wider tool-accepted cases remain explicit native holds.

```sh
python3 -B scripts/yarn_deduplicate_tool_reference.py /trusted/pinned-renovate \
  --archives /trusted/fixed-yarn-dedupe-archives \
  --node /trusted/node-v24.22.3-linux-x64/bin/node \
  --binary target/release/renovo
```

The optional `--binary` check executes the native read-only preview,
graph inspection and ordinary empty availability replan over the same
checked-in synthetic fixture. It does not use the external tool in
Renovo's production path.

## Verified exact standalone fixture result

The official fixed archives were downloaded independently from the
URLs in the pin, with all five archive SHA-512/SHA-1/SHA-256 values,
99 members and their per-member SHA-256 checked. Python 3.12 and 3.13
static extraction and existing dedupe fixture suites each passed 8/8,
including archive/member hash rejection, traversal/special path and
symlink denial. The standalone actual 6.0.2 CLI, using the verified
complete dependency closure and isolated namespace, matched all five
native-admitted fixture lockfiles **byte for byte and semantically**;
all five repeat executions were byte/semantic no-ops. Four cases
moved one selector each (`partial`, `collapse-identical-edges`,
`highest`, `scoped-zero`); `no-op` moved zero. The same final
native executable from source `b682142b` (SHA-256
`437e69fb0f9f286c29184f2aa457d35cac780ffa6e20c832f6d23e1e6f104669`)
passed the independent native five exact bytes, five repeat no-ops,
five empty replans and both expected holds.

The actual standalone tool accepts both deliberately held cases:
`changed-edges` moves one selector, while `cycle` moves zero.
Native retains these conservative holds because a changed dependency
edge or cyclic graph is outside its reviewed closed projection.
There were no npm installations, package lifecycle executions, Yarn
install invocations, production authority or external route at tool
execution. The comparison expands evidence only for this fixed
standalone highest-strategy subset, not complete Yarn deduplication,
peer graph solving or unattended publication.
