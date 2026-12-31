# Pinned Conan identity and lookup audit

This is fixed-source evidence and a design boundary, not a claim that
Renovo supports the following Conan registry behavior. The existing
ordinary locked-companion hold remains in force.

## Observed extraction and registry identity

The pinned Conan manager's short `depName` is not the lookup
`packageName`. The latter retains the exact current selector and the
effective user/channel. The actual extractor produced:

| Declaration | Short name | Lookup identity |
|---|---|---|
| `widget/1.2.3` | widget | `widget/1.2.3@_/_` |
| `widget/1.2.4@_/_` | widget | `widget/1.2.4@_/_` |
| `widget/1.2.3@alice` | widget | `widget/1.2.3@alice/_` |
| `widget/1.2.3@alice/stable` | widget | `widget/1.2.3@alice/stable` |
| `widget/1.2.3#<revision>` | widget | `widget/1.2.3@_/_` |
| `widget/[>=1.2.3 <2.0.0]` | widget | `widget/[>=1.2.3 <2.0.0]@_/_` |
| `tool/1.0.0@ci/testing` in build requires | tool | `tool/1.0.0@ci/testing` |

The revision-bearing source separately carries `currentDigest`, original
replacement text, and a revision-aware replacement template. The pinned
Conan versioning also supports broader selectors and nonstandard release
forms. The initial native proposal must not collapse these into one
short-name release inventory.

The default registry identity is `https://center2.conan.io/`, but the
actual pinned datasource requests a GitHub API raw YAML recipe configuration
from `conan-io/conan-center-index/contents/recipes/<name>/config.yml` and
projects the keys of its `versions` map. A named user/channel is not
supported by this default route. The trailing-slash form is normalized
for routing but remains part of the datasource's direct cache-key input.

A supplied nondefault registry instead uses `v2/conans/search?q=<name>`
and projects the version values matching the exact `@user/channel` in
the JSON results. In the synthetic deliberately mixed-name response,
the pinned implementation's post-parse filtering retained a different
package with the same channel; the URL was assumed to have already scoped
the package. A native independently reviewed response must refuse this
inconsistency, not use it to authorize a short-name release update.
Bare rows without a channel do not enter the pinned schema's valid
result roster. A named channel, default channel and user-only
`@user/_` remain separate.

Digest lookup uses the requested new version regardless of the old
selector: `v2/conans/<name>/<newVersion>/<user>/<channel>/revisions`.
The actual schema returns the first revision record; a missing new
version or empty revisions list returns no digest. The direct datasource
cache keys retain the operation, exact registry URL and full original
`packageName`, and additionally the requested new version for digest
lookup. Two different old selectors may use the same endpoint but have
distinct cache keys. Source-host Artifactory metadata, multiple-remote
merge semantics, credentials, live transport and cache persistence are
not exercised in this audit.

## Reproduction and evidence

```sh
python3 -B scripts/conan_identity_reference.py /trusted/pinned-renovate \
    --legacy-binary target/release/renovo
```

The comparison verifies the fixed reference source archive, executes the
actual extractor, Conan package-identity function, Conan versioning,
public datasource `getReleases` and `getDigest`, raw YAML parser and
JSON schema. Only synthetic fixture transports and a nonpersisting
cache wrapper are substituted; each requested endpoint, method,
default-YAML header and cache key is checked. It does not fetch public
or private metadata and never runs Conan package code or a lock solver.

The source-only run returned the expected seven declarations and all
13 lookup/digest/cache cases. The optional previous native binary
SHA-256
`2d872cddd54821e30c6965fe7249f7a1f8b5b8ea9b488b462cb28bc4cdd61c1e`
accepted one existing unqualified single-package JSON inventory and held
the three full-identity, mixed-channel and default-YAML requests. This
records the previous fail-closed behavior, not newly implemented
compatibility.

## Original bounded native design (before the explicit implementation)

A separate opt-in read-only exact Conan inspection/lookup mode could
preserve the native short dependency name while exposing full original
lookup identity, channel provenance, and registry-specific release
observations as typed records. The first finite profile should accept
only literal stable three-component `[requires]` declarations in
`conanfile.txt`, complete independently reviewed path/identity roster,
and one configured registry scope per declaration: canonical default
Conan Center YAML or separately approved private v2 response. Exact
source/name/channel and the full cache identity must be bound before
candidate planning, with wrong names, missing/unknown channel, ambiguous
URLs, mixed registries, unknown selectors and revisions held. A
separate review would be needed for the revision-bearing template,
range semantics, Python recipes, package-manager lock graph,
private worker execution, or publication authority. The existing
ordinary companion guard for sibling/ancestor `conan.lock` remains
unchanged. No native mode, resolver or write capability is added by this
source audit.

## Explicit finite read-only `inspect-conan-registry`

The separately reviewed native route accepts one canonical stable three-component
literal in the root `conanfile.txt` `[requires]` section. The supplied file roster
must be case-fold unambiguous and exclude other Conan project/config/lock owners.
It exposes the short dependency name, full package name including exact old value
and normalized `@user/channel`, the original replacement spelling, registry,
endpoint, default YAML accept header and exact source cache key. With one
caller-attested response and independent base/files/observation digests, it
checks a closed literal Conan Center `versions` YAML mapping or a finite HTTPS
private v2 JSON search. The YAML profile is intentionally narrow (one folder
scalar per canonical version), not an arbitrary YAML parser. The private profile
accepts only one recipe name and filters the exact user/channel; mixed recipe
names, malformed bare rows and duplicate references are errors. The original
caller-provided registry URL spelling remains part of the cache key: two old
selectors or slash variants cannot borrow identity from each other.

The actual pinned extractor, datasource schema/cache/route and lookup establish
nine additional synthetic finite profiles, 28 returned release rows and 12
lookup/literal preview updates. Source `doAutoReplace` executes against an
isolated disposable fixture directory. In particular, the actual pinned Conan
lookup refuses a missing exact current release with `invalid-value`; the
reviewed native mode retains that distinction rather than inventing a current.
The actual fixed default maximum major increment is 500: the boundary 501 is
filtered. Eligible exact values are separated into highest same-major and
highest new-major preview. Source `getReleases` does not supply publication
timestamps; missing required timing, positive effective age and stale response
receipt cannot authorize candidates. The explicit preview only uses supplied
bytes; it makes no transport, credential, cache mutation, digest update,
Conan package execution, solver, graph or Git operation.

The fixed source observation digest is
`e564141ab0f7756ffb0f010a127c9a710ba625ebde8b504da1c7b9133d0a716b`.
The reference command validates actual source before native comparisons:

```sh
python3 -B scripts/conan_registry_review_oracle.py /trusted/pinned-renovate \
    --binary target/release/renovo
```

This does not certify Python recipes, revision/range selectors, Artifactory
source properties, arbitrary registry merges, actual release availability,
metadata authenticity or general Conan lock generation. Ordinary companion
holds are unchanged; preview completeness is not full config, artifact or
execution authority.

Actual native verification at source commit
`d11df6d1f4e9bb4168fd5d95e58865234a88004225785371f6ceec3dff6a904e`,
fixed debug executable SHA-256
`71bcfd6a31a4e630f19d6190abfc7f572363ce76ed47f26b22fc402975b362ca`:
Rust official 1.101.0 Nextest **616/616** selected across eight binaries
(13 environmental/selector skips not counted), focused all-feature Clippy
with warnings denied, exact fixed source/native nine profiles and all 12
manifest previews, 37 malformed/identity/hidden owner controls, and three
observation-age/timestamp controls. Existing registry, provider, ordinary
artifact and lock companion tests remain green. All compared data were
synthetic and no Conan process or live registry was used.
