# Registry metadata scopes

An operator approves a specific job, datasource, package and HTTPS URL.
The proxy checks all four before issuing a credential-bearing request.
The [origin matcher](../src/isolation/registry_path.rs) additionally binds
known registries to their metadata contracts. A matching path never
creates an approval. Other origins, including private mirrors, still need
independent review of their complete URLs and response formats.

## Bearer authorization

The low-level job proxy, the registry gateway and the lookup protocol
pass bearer grants through the same operation check. A URL must use
canonical HTTPS with no query, match its datasource and package, and
select an operation explicitly eligible for credentials. The response
decoder applies the same operation check to authenticated reads. A new
typed route starts public-only. Existing generic mirror grants still
require a trusted operator to approve the exact URL and reader.

## Known public origins

| Datasource | Origin | Metadata contract |
| --- | --- | --- |
| python-version | `api.github.com` | CPython tags |
| ruby-version | `api.github.com` | Ruby tags |
| rust | `api.github.com` | Rust tags |
| gradle-version | `services.gradle.org` | All versions index |
| bazel | `bcr.bazel.build` | Module metadata |
| node-version | `nodejs.org` | Node.js release index |
| jsr | `jsr.io` | Scoped package metadata |
| helm | `charts.helm.sh` | Public incubator archive index only |
| conda | `api.anaconda.org` | One exact owner and Conda package |
| typst | `packages.typst.org` | Public preview index with package selection |
| elm-package | `package.elm-lang.org` | Author and project release timestamps |
| hackage | `hackage.haskell.org` | One package's release statuses |
| hex | `hex.pm` | Public package JSON |
| clojure | `clojars.org` | Artifact JSON for the exact Leiningen or EDN key |
| maven | `repo.clojars.org` | Artifact-level Maven metadata from the repository root |
| dart | `pub.dev` | Dart package version listing |
| github-tags | `api.github.com` | One repository's tag list |
| github-releases | `api.github.com` | One repository's release list |
| gitlab-tags | `gitlab.com` | One URL-encoded project tag list |
| npm, maven | `gitlab.com` | Package-specific project, group or instance feed |
| unity3d | `packages.unity.com` | One literal Unity package, anonymous reads only |
| npm | `registry.npmjs.org` | Exact packument, including supported scoped spellings |
| npm | `npm.pkg.github.com` | One lowercase scoped package with exact version identities |
| rubygems | `rubygems.org`, `api.rubygems.org` | Gem versions JSON |
| crate | `crates.io` | Crate metadata or version list |
| pypi | `pypi.org` | Normalized project release index |
| nuget | `api.nuget.org` | Lowercase flat-container version index |
| packagist | `repo.packagist.org` | One tagged or development P2 document |
| docker | `hub.docker.com`, `registry-1.docker.io`, `quay.io`, `ghcr.io` | [Image-specific tag routes](security.md#qualified-docker-image-grants) |
| julia | `julialang-s3.julialang.org`, `julialang2.s3.amazonaws.com` | Stable runtime keys in the public release index |
| pod | `trunk.cocoapods.org` | Public overview for one root pod |
| orb | `circleci.com` | One public v3 package using an exact encoded name filter |
| devbox | `www.nixsearch.com` | Public v2 package search by one exact name |
| buildpacks-registry | `registry.buildpacks.io` | Public namespace and buildpack document |
| glasskube-packages | `packages.dl.glasskube.dev` | Public versions YAML for one package |
| galaxy | `galaxy.ansible.com` | Public v1 role search with exact owner and name |
| puppet-forge | `forgeapi.puppet.com` | Public module document with a fixed field projection |
| flutter-version | `storage.googleapis.com` | Linux release catalog under the public Flutter bucket |
| dotnet-version | `dotnetcli.blob.core.windows.net` | Public SDK release document for one approved channel |
| golang-version | `go.dev` | Anonymous current download list for package `go` |
| go | `proxy.golang.org` | Case-encoded module version list |
| maven | `maven.pkg.github.com` | Literal approved GitHub owner and repository followed by artifact metadata |
| maven | `repo.maven.apache.org`, `repo1.maven.org` | Artifact-level Maven version metadata |
| terraform-provider | `registry.terraform.io` | Provider namespace and type |
| terraform-module | `registry.terraform.io` | Module namespace, name and system |

This list describes origin-specific checks for 41 of 48 datasources
in the [lookup policy](../src/isolation/lookup.rs). It does not measure
end-to-end provider parity. The Docker gateway also validates qualified
Distribution paths. CircleCI, Devbox, Galaxy, Quay, Puppet Forge and Go download queries remain public-only.

## Runtime and build tool indexes

The first repository-specific GitHub guard recognized only repository
keys. That excluded the official tag feeds for three runtime readers
whose fixture keys name the language. These readers now accept only
the following fixed combinations on `api.github.com`. The example tags
are synthetic decoder controls.

| Catalog | Path | Raw tag | Planned version |
| --- | --- | --- | --- |
| `python-version:python` | `/repos/python/cpython/tags` | `v3.12.1` | `3.12.1` |
| `ruby-version:ruby` | `/repos/ruby/ruby/tags` | `v3_3_1` | `3.3.1` |
| `rust:rust` | `/repos/rust-lang/rust/tags` | `1.83.0` | `1.83.0` |

Each reader expects a JSON array of tag objects with a string `name`.
It keeps stable three-part semantic versions after its own normalization.
A runtime key cannot select another runtime, a fork or a releases page.
The separate `github-tags` contract still requires a repository key.
The GitHub single-page check below also applies to runtime tags.
An index advertising older pages fails admission to the planner.

The Gradle wrapper reader uses `gradle-version:gradle`. Only
`/versions/all` is eligible on `services.gradle.org`. An extracted
distribution URL does not authorize archive retrieval. On the
[Bazel Central Registry](https://bazel.build/external/registry),
`bazel:rules_go` binds `/modules/rules_go/metadata.json`. The proxy
checks the module component before resolution. The decoder excludes
versions listed as yanked. Source descriptors and module files are
outside this metadata operation.

## Julia runtime index

A `Project.toml` runtime pin under `[compat]` has the key `julia:julia`.
It may use the public `/bin/versions.json` index at the host listed by
the [Julia downloads page](https://github.com/JuliaLang/www.julialang.org/blob/eac1ef8ffa23754ef0a2c00d3e7f379cf04cffd4/downloads/manual-downloads.md)
or the host used by [juliaup](https://github.com/JuliaLang/juliaup/blob/528d252fb1895603c42a482259c0d5869ffbc129/scripts/versiondb/updateversiondb.jl).
Each grant binds exactly one URL. A grant on either host cannot switch
to the other, use a bearer credential or retrieve an archive. These
endpoints are unrelated to Julia General package metadata or repository
clones. The package route still needs its own registry and UUID checks.

The [release reader](../src/isolation/julia.rs) borrows version keys
from the response, reads the Boolean stability flags and skips archive
metadata. Only stable semantic versions are returned. A stable flag on
a prerelease, duplicate release or stability field, invalid key, empty
selection or trailing data invalidates the response. The reader caps
the entire catalog at 4,096 literal version keys of at most 64 bytes
each, including nonstable rows. The 16 MiB transport limit still applies.

## CocoaPods Trunk overview

The [Trunk server](https://github.com/CocoaPods/trunk.cocoapods.org/blob/6583ef9d9a664a132e74439a96f347bfc1ac6c4c/app/controllers/api/pods_controller.rb)
serves the published versions and owner details for a single pod without
requiring an authenticated owner. The [Trunk client](https://github.com/CocoaPods/cocoapods-trunk/blob/1e6d8c93241ba09a7e2e2c732caaabee8acde6ed/lib/pod/command/trunk/info.rb)
reads the version names from that overview. For the `Podfile` entry
`Widget/Core`, the extracted root is `Widget` and only
`/api/v1/pods/Widget` on Trunk is eligible. The response has no root
key, so the URL is the identity check. The decoder discards owners
without building a JSON tree and returns only distinct version names.

The public grant excludes bearer credentials, specs and owner endpoints.
The CDN's version shard format used by the [pinned Renovate
reader](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/pod/index.ts)
is outside this contract. Trunk is an explicit alternative chosen by an
operator. No CDN or automatic fallback is enabled.

## CircleCI public orbs

The [pinned reader](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/orb/index.ts)
builds a v3 package query with `URLSearchParams`. For `example/orb` the
only approved path is
`/api/v3/orb/packages?filter%5Bname%5D=example%2Forb`. The owner and name
use the same ASCII letters, digits, underscores and hyphens accepted
by the extractor. A different escape, repeated key, unencoded slash,
additional page argument or bearer grant is rejected.

The [pinned fixture](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/orb/index.spec.ts)
does not echo the package key. Identity therefore depends on the exact
query and trusted origin. When present, the package name must match.
Only a single result marked explicitly public with nonempty, distinct
semantic versions is eligible. Unknown envelope, package, package
attribute or reference fields fail closed, including pagination links.
The broker never requests another page. Approved mirrors retain the
GraphQL format. This is a strict subset of the public API and does not
establish compatibility with responses containing extra fields.

## Devbox package search

The [pinned Devbox reader](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/devbox/index.ts)
joins the [v2 registry root](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/devbox/common.ts)
with `/pkg?name=` and the encoded package name. Renovo accepts exactly
`/v2/pkg?name=nodejs` for `nodejs`. Its current package keys use ASCII
letters, digits, dots, underscores and hyphens. They need no escaping.
An extra parameter, encoded alias, different letter case, alternate port
or bearer grant fails preflight. The response's top-level name must match
the request before any versions can be returned.

## Buildpacks and Glasskube

A `project.toml` grant for `example/pack` can select
`/api/v1/buildpacks/example/pack`. The public [Buildpacks v1
response](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/buildpacks-registry/index.spec.ts)
identifies a package through the namespace and name of its latest release.
The nested release ID can be an opaque UUID. The broker requires the
exact namespace, name and an entry for the latest version. It rejects
conflicting top-level package IDs and ignores links. Offline and mirror
pages continue to require the top-level package ID.

A Glasskube `ClusterPackage` pin for `widget` can select exactly
`/packages/widget/versions.yaml`. The index contains no package key,
so the path binds the approved name. The latest version must appear
in the list, including any build suffix. Unlike the [upstream
reader](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/glasskube-packages/index.ts),
this grant does not fetch the release manifest or project links.
Both public origins exclude bearer credentials.

## Galaxy v1 roles

A role in `requirements.yml` such as `org.role` can use exactly
`/api/v1/roles/?owner__username=org&name=role`. No bearer, extra
parameters or implicit alternate owner is eligible. The broker reads
only role headers and version names. The returned count must equal
the number of results and both pagination links must be null.

The [upstream v1 search](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/galaxy/index.ts)
can return multiple spellings of the owner. Exactly one result must
have the requested case. Username, GitHub user and namespace must
agree within each row, and the role name must match exactly.
A case variant cannot supply any candidate versions.

This public origin does not yet accept v3 collections. The [pinned
collection page](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/galaxy-collection/__fixtures__/community_kubernetes_versions.json)
has a next link even though the reported count equals the number of
rows. Following that link would exceed a one-request grant. The role
route cannot authorize it. Separately approved mirrors still use their
existing flat role or collection formats.

## Puppet Forge module releases

A `Puppetfile` pin such as `org-widget` uses the [upstream module
request](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/puppet-forge/index.ts)
at `/v3/modules/org-widget?exclude_fields=current_release`. The public
grant must match that exact owner, module and query. The two parts
of the slug permit ASCII letters, digits and underscores. Other
projections, bearer credentials and artifact URLs are excluded.

The broker checks the owner slug, name and module slug, then binds every
release slug to that module and its semantic version. A mismatched row
invalidates the whole response, including rows marked deleted. After
checking the bindings it drops deleted releases. Mirrors and the offline
reader continue to use `results` pages. A module response containing
both `releases` and `results` fails validation.

## Flutter release catalog

For an FVM pin in `.fvmrc`, the public `flutter-version:flutter` grant
selects the [Linux metadata path used by Renovate](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/flutter-version/index.ts)
at `/flutter_infra_release/releases/releases_linux.json`. No bearer
credential can be sent to this catalog. Other paths in that bucket,
the bucket subdomain and ambiguous bucket names with percent escapes
are denied. This is a shared storage origin. Independent grants for
other datasources can still use separate, plainly named buckets.

The response must identify the official release directory in `base_url`.
Renovo never follows this field or archive references. It keeps only
stable rows with semantic versions, preserving a legacy `v` prefix.
This excludes preview releases that upstream can return. It does not
change the offline reader or enable downloads, platform selection or
automatic channel discovery.

## .NET SDK release channels

A `global.json` pin uses the key `dotnet-version:dotnet-sdk`. On the
listed .NET host, an operator can approve a public request for
`/dotnet/release-metadata/6.0/releases.json` or another explicit numeric
`major.minor` channel. The major must be positive. Both components must
be canonical unsigned 16-bit decimal strings without extra leading
zeroes. The broker never sends a credential, follows a channel link or
selects a channel from the project. A release index, a runtime key or
an archive URL is outside this contract.

The document's `channel-version`, release versions and SDK versions
must agree with the selected channel. All SDK feature bands in the
`sdks` lists are eligible. Runtime versions, links and payload files
cannot contribute candidates. A mismatched row invalidates the whole
document. The [pinned Renovate reader](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/dotnet-version/index.ts)
also discovers channels from a release index. Renovo's grant covers
only a single channel and does not promise completeness across channels.
The offline SDK reader retains its prior format.

## Helm incubator archive

The operator must select the repository independently of the chart
name. The only supported request on `charts.helm.sh` is a public GET
of `/incubator/index.yaml`. Each grant selects one chart. An archive URL
listed in the response, another repository on the same host, a bearer
grant or a replacement Artifact Hub JSON document cannot satisfy this
request. This historical index is an interoperability fixture. Renovo
does not choose it as a default repository or recommend its packages.

The [Helm YAML reader](providers.md#helm-repository-indexes) checks
each release name against its enclosing chart and returns versions only
for the selected chart. A dependency mapping may include a nested
`tags` list of scalars after its first field. Tags do not select
dependencies. Duplicate keys, nested mappings in tags, aliases and
empty tag lists fail validation. The parser keeps its existing limits
of 16 MiB, 250,000 lines and 16,384 bytes per line.

The [archived repository](https://github.com/helm/charts/tree/gh-pages)
has separate incubator and stable indexes. The stable index at Git blob
`b5cffe4ebf6c2634e78cc3ac2b800e8e661c6710` contains a line 250,001.
The configured endpoint excludes stable. The truncated fixture in
Renovate's tests cannot establish full stable index compatibility.

## Conda packages on Anaconda.org

A Pixi pin supplies a bare package name. The operator chooses the owner
by approving the complete URL. For `conda:pytest` an example route is
`https://api.anaconda.org/package/anaconda/pytest`. One literal owner
and the exact extracted package must follow `/package/`. No channel
discovery, label resolution, redirect, individual release, file download
or Prefix.dev request is implied.

The response must identify the approved owner in `owner.login`, the
package in `name` and both together in `full_name`. The only accepted
package type is `conda`. When file metadata is present its type and
package name cannot contradict the selection. The broker reads the
version array from the same duplicate-checked document. This stronger
decoder is internal to that origin. The offline `conda` decoder and
reviewed mirrors keep their existing contracts.

The [pinned Renovate fixture](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/conda/__fixtures__/pytest.json)
identifies `anaconda/pytest`, though the [mock request](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/conda/index.spec.ts)
uses `main/pytest`. Renovo requires an exact match. A mocked response
does not establish an owner alias. Both public and bearer grants remain
subject to the complete URL and job approval.

## Typst preview index

Only a public grant for a Typst preview import can select
`https://packages.typst.org/preview/index.json`. Bearer grants fail
before credential resolution. There is no automatic lookup or archive
download. A package mirror still requires its own reviewed grant and a
prefiltered page for one package.

The [pinned Renovate reader](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/typst/index.ts)
uses the namespace and package together. Renovo's extractor recognizes
only `@preview` imports and uses the bare name. For example, an import of
`@preview/widget:1.0.0` selects `typst:widget`. The broker decodes one
index row at a time from the bounded response and retains only unique
versions of `widget`. Missing package identity, a conflicting namespace
on a selected row, an invalid selected version, duplicate JSON fields,
an absent package or trailing data invalidate the operation. Direct
offline decoders continue to reject mixed-package pages.

The 16 MiB response limit applies to the whole index before filtering.
If it grows beyond that limit, the lookup must fail. Offline tests do
not establish the current size or availability of the live index.

## Elm and Hackage release maps

These two JSON objects map versions to values and carry no package
identity. The proxy checks the exact path and name before contacting
the registry. The route layouts follow the pinned Renovate readers.

- [Elm](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/elm-package/index.ts)
  uses `/packages/elm/core/releases.json` for `elm/core`. Both components
  must match, including case. A global package list or a version-specific
  manifest cannot substitute for the release map.
- [Hackage](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/hackage/index.ts)
  uses `/package/demo-lib.json` for `demo-lib`. Each hyphen-separated
  component must contain a letter to keep numeric release suffixes out
  of package keys. The decoder skips deprecated and unpreferred versions.

## Hex and Clojars

Mix, Rebar and Gleam share the public [Hex HTTP API](https://hexpm.github.io/hexpm/).
The proxy compares the complete package component of
`/api/packages/sample_pkg` to the extracted name. A private repository
would also require a repository identity. The package key alone cannot
select that route, an individual release or a tarball.

On that exact public route the response must name the approved package,
identify the `hexpm` repository and carry the canonical package API URL.
Any supplied release link must reference that same package and its exact
semantic version. The broker never follows those links. A release with
a non-null retirement object or a matching entry in the package's
`retirements` map is omitted. The [pinned Renovate decoder](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/hex/schema.ts)
marks package-level retirements as deprecated. Renovo returns only version
names and filters those releases before planning. Offline JSON and
operator-selected mirror formats retain their existing behavior.

Leiningen and deps.edn can supply either a bare key or a qualified
coordinate. At the [Clojars API](https://github.com/clojars/clojars-web/wiki/Data)
`demo` selects `/api/artifacts/demo` and `org.sample/lib` selects
`/api/artifacts/org.sample/lib`. The proxy never adds or drops a group.
The recent version list does not establish artifact identity on its own.
The [Clojars handler](https://github.com/clojars/clojars-web/blob/main/src/clojars/routes/api.clj)
uses the same group and artifact ID for a bare name. A qualifying
response must supply both `group_name` and `jar_name` at the top level.
For `demo`, both must be `demo`. For `org.sample/lib` they must be
`org.sample` and `lib`, respectively. Contradictory identities inside
`recent_versions` invalidate the response. Coordinates of child
dependencies may differ and never supply release candidates. These
checks apply to the Clojars artifact API, without enabling the separate
Maven repository search used by Renovate's Clojure datasource.

The separate Maven repository at `repo.clojars.org` uses
`/org/sample/lib/maven-metadata.xml` for `org.sample:lib`. It has no
`/maven2/` prefix. A JSON artifact grant cannot read this XML feed or a
group listing. An XML grant cannot read the JSON API.

## Node.js, JSR and Dart

The six Node.js managers share the release key `node-version:node`.
The proxy accepts exactly `/dist/index.json` and
`/download/release/index.json` on `nodejs.org`. Each grant selects one
URL. It cannot read nightly builds, binary archives or other package
indexes. An offline setup-action catalog does not acquire a live grant.

For Deno imports, the [JSR package API](https://github.com/jsr-io/jsr/blob/main/frontend/docs/api.md)
uses `/@example/foo/meta.json` for `@example/foo`. The broker checks
the complete scope and package name and rejects per-version metadata,
source files and npm requests on this host.

For Dart dependencies, the [hosted package API](https://github.com/dart-lang/pub/blob/main/doc/repository-spec-v2.md)
uses `/api/packages/my_pkg` for `my_pkg`. The package name follows
the supported pubspec reader. The grant excludes advisories, archive
downloads and individual version endpoints. It does not select a Dart
SDK distribution or grant any access to a shared storage service.

## GitLab project and package metadata

The `gitlabci-include` manager identifies a project by the exact path in
the include. A `gitlab-tags` grant for `Org/Group/Tool` can select
`/api/v4/projects/Org%2FGroup%2FTool/repository/tags` on `gitlab.com`.
The path can refer to a user's project or a group with nested subgroups.
The broker preserves case for every name. It accepts `%2F` and `%2f`
only at the slash positions. Raw slashes, double encoding, numeric
aliases, individual tags, repository files, branches and merge requests
are outside this [tag-list contract](https://docs.gitlab.com/api/tags/#list-project-repository-tags).
The separate GitLab SCM inspector retains its own approvals.

For anonymous and bearer tag reads on this origin the broker checks
[GitLab pagination headers](https://docs.gitlab.com/api/rest/#pagination).
It requires one successful page and an `X-Total` matching the number of
distinct returned tags. Empty previous and next cursors are valid.
Any supplied page number must be one, and page counts must describe a
single page or an empty list. First and last links are accepted only for
the exact approved path on page one, with the declared page size when
present. No link is followed. Repeated counters, omitted totals, numeric
path aliases and partial results fail the read. GitLab may omit some
counters, so the operator must use a complete reviewed offline snapshot
where this contract cannot be established. The broker never adds the
`per_page=100` query or paginates automatically as the
[reference datasource](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/gitlab-tags/index.ts)
can do.

The same host serves [npm](https://docs.gitlab.com/user/packages/npm_registry/)
and [Maven](https://docs.gitlab.com/user/packages/maven_repository/)
metadata. Only these three API prefixes select package feeds.

- `/api/v4/packages/`
- `/api/v4/projects/{id}/packages/`
- `/api/v4/groups/{id}/-/packages/`

The operator binds each exact URL and a positive decimal project or
group ID where applicable. No project name is resolved to a number.
The remaining path must select either the approved npm packument under
`npm/` or the approved artifact-level index under `maven/`. A package
grant cannot read the repository tag endpoint. Other public GitLab
feed types and aliases are unsupported. A self-managed instance requires
its own independently reviewed mirror grants.

## GitHub Container Registry

On `ghcr.io` the Docker datasource can read only the approved repository's
Distribution tag list. For example, `ghcr.io/devcontainers/features/node`
and `devcontainers/features/node` both require
`https://ghcr.io/v2/devcontainers/features/node/tags/list`. The wire
repository in the response must be exactly `devcontainers/features/node`.
A bare image without an owner cannot use this origin. Explicit ports,
alternate hostname spellings, manifest reads, token endpoints and query
parameters fail before credential resolution.

The broker accepts an existing independently issued repository-scoped
bearer for this operation. It never exchanges a user credential for a
registry token or follows an authentication challenge. These offline
checks do not establish that a particular credential works with GHCR.

## Unity Package Manager metadata

The exact URL `https://packages.unity.com/com.unity.xr.openxr` selects
one package in the default registry. The matcher enforces the
[Unity naming rules](https://docs.unity3d.com/6000.0/Documentation/Manual/cus-naming.html)
for lowercase reverse-domain names up to 214 ASCII characters. It rejects
extra segments, escaped aliases and bearer credentials. A custom scope
never creates a grant.

The reader follows the pinned [Renovate package request](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/unity3d-packages/index.ts)
and [version record schema](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/unity3d-packages/schema.ts).
The `time` map must contain strings. Each version object must supply
its version, and Renovo additionally checks it against its key. The
[pinned examples](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/unity3d-packages/index.spec.ts)
include nameless documents. The URL establishes the package identity.
Any supplied package names must agree with it. This lookup only collects
versions. It does not fetch package archives or use changelog links.

## Credentialed RubyGems metadata

The [versions endpoint](https://guides.rubygems.org/rubygems-org-api/#gem-version-methods)
returns platform-specific rows without a required gem name. The exact
approved URL on `rubygems.org` or `api.rubygems.org` therefore remains
the binding to the gem. An optional top-level `name` in a row must match
the requested gem. Metadata fields such as the author's URLs never
identify the registry package or grant another read.

Authenticated responses must include a nonempty platform and a Boolean
`prerelease` on every row, as in the [registry payload](https://github.com/rubygems/rubygems.org/blob/master/app/models/version.rb).
The `number` must match the [registry's anchored pattern](https://github.com/rubygems/rubygems.org/blob/master/lib/patterns.rb)
for [Gem::Version](https://github.com/ruby/ruby/blob/master/lib/rubygems/version.rb).
Platform variants of one release collapse to one version after validation.
This check does not select a compatible platform for the project. A
missing or malformed field rejects the complete authenticated response.
Anonymous inventory and approved custom mirrors keep the sparse format.

## Credentialed npm metadata

For an authenticated GET on `registry.npmjs.org`, the proxy verifies
the [packument](https://github.com/npm/registry/blob/main/docs/responses/package-metadata.md)
before releasing any versions. The document name and each version's name
must match the approved package. Every version object must identify its
own version key. One missing or inconsistent identity rejects the entire
response, even if other rows are valid. Inventory retains deprecated
versions. The credentialed interface deliberately excludes incomplete
legacy documents. Anonymous inventory and custom mirror reads keep their
existing sparse-record behavior. Public planning retains its independent
deprecation filter and full-document requirement.

## GitHub Packages npm metadata

The [GitHub npm registry](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-npm-registry)
uses lowercase scoped package names. On `npm.pkg.github.com` a grant
for `@example/tool-kit` can select an exact packument such as
`https://npm.pkg.github.com/@example%2ftool-kit`. The ordinary npm path
matcher also accepts a literal slash, uppercase `%2F` and the encoded
scope prefix `%40`. Each grant authorizes one spelling. A tarball,
a version endpoint, an unscoped package or a different datasource fails
before credential resolution.

Both anonymous and authenticated reads require the exact package name at
the top level and on each version, with matching version keys and values.
Inventory keeps deprecated releases. Public planning continues to filter
them. The operator supplies a read-only credential for one approved
package. This path never reads npm configuration or authenticates to the
GitHub REST API. Synthetic route and payload checks do not establish
live GitHub Packages access.

## GitHub repository metadata

On `api.github.com`, a grant for `owner/tool` can select only
[`/repos/owner/tool/tags`](https://docs.github.com/en/rest/repos/repos#list-repository-tags)
with `github-tags` or
[`/repos/owner/tool/releases`](https://docs.github.com/en/rest/releases/releases#list-releases)
with `github-releases`. The registry response may contain only a list of
names. The broker compares the owner and repository case-insensitively
before transport while preserving the exact approved URL. A repository
suffix such as `.git`, a nested action directory or another API operation
does not identify a valid list endpoint. An action in a subdirectory
must use the repository key supplied by the extractor.

GitHub [indicates pagination with the Link response header](https://docs.github.com/en/rest/using-the-rest-api/using-pagination-in-the-rest-api).
For authenticated and anonymous metadata requests on this origin the
broker includes response headers in the existing 16 MiB response budget.
It requires one complete 200 response, at most 64 KiB of headers and no
Link, partial range or authentication challenge. An otherwise valid
first page with a next link fails before version selection. This affects
large tag histories including the fixed runtime repositories. A missing
header alone cannot prove the registry supplied every release.

The broker never follows response URLs. A metadata approval cannot
authorize pull requests, files, commits, workflow runs, release assets
or the latest release endpoint. SCM requests and publication use separate
approvals. The offline setup-action runtime catalogs still cannot enable
`github-actions` plus `github-releases` live lookup. Other mirror origins
retain their own response contracts.

### Importing an approved public GitHub snapshot

For a repository with multiple pages, a trusted Rust caller can use
[`isolation::github_pages::insert`](../src/isolation/github_pages.rs)
to populate the candidate map passed to `planner::plan_with_diagnostics`.
This is an offline operation for `github-tags` and `github-releases`.
Supply the ordered URL and SHA-256 manifest through a separate authenticated
channel. Deriving the pins from untrusted receipts at import time would
defeat the approval. No tokens, private responses or authorization headers
belong in these fixtures.

Each approved URL must use the exact owner, repository, operation and
query order, for example
`https://api.github.com/repos/owner/tool/tags?per_page=50&page=1`.
Each digest covers a full response as captured with included HTTP headers
and the three-byte final status suffix. Up to 128 numbered pages of
1–100 items each must fit within a single 16 MiB aggregate budget.
A nonfinal page must be full. The final page can be empty only for a
single-page empty catalog. Draft releases count towards page size and
are excluded from the resulting candidates.

Each nonfinal page must link to its exact approved successor. Every page
after the first must link back to the approved predecessor. Optional
first and last links must match their approved destinations. The parser
accepts only one Link header with comma-separated `<URL>; rel="next"`
style entries. Numeric repository aliases, reordered query parameters,
missing links, repeated rows, changed digests and unsolicited pages
fail the complete import. Existing lookup keys cannot be overwritten.
The reader verifies declared continuity. The producer still needs to
establish consistency across collection times because numbered pages can
shift between requests.

No link induces another request. The live route still rejects query
parameters. Future live pagination would require independent one-shot
approval of every exact URL, one aggregate deadline and an authenticated
snapshot identity before any complete list could be used.

## Go toolchain downloads

The `golang-version:go` grant is public-only and accepts exactly
`https://go.dev/dl/?mode=json`. The [reader](../src/isolation/go_downloads.rs)
streams the current download headers and discards archive metadata.
Each header must carry a string version and a Boolean stability flag.
Only stable headers contribute candidates. The reader strips the
literal `go` prefix and requires a numeric, three-component semantic
version of at most 64 bytes. An empty result, duplicate stable version
or more than 64 stable releases rejects the response. This route
cannot select historical releases, previews or download files.

## Go module version lists

Both `gomod` and `ocb` can request the `go` datasource. On
`proxy.golang.org` only the module's [GOPROXY version list](https://go.dev/ref/mod#goproxy-protocol)
is eligible. For example, `example.org/Go-Tool/v2` requires
`/example.org/!go-!tool/v2/@v/list`. The broker compares the approved
module name to the URL one byte at a time. Each uppercase ASCII letter
requires a literal exclamation mark followed by its lowercase form.
An already escaped module name, raw uppercase path, percent-encoded
marker or changed major suffix cannot select the same grant.

A flat list of version lines carries no module name. The path check
therefore runs before response parsing, for both public and bearer
modes. It never selects a fallback URL. The latest-version endpoint,
source archives, individual version files, checksum database and Go
toolchain metadata are outside this grant. The check enforces identity,
component boundaries and spelling. It does not implement every Go module
naming rule or decide which release matches the requested major.

## Terraform provider and module metadata

A single Terraform job can refer to both kinds of registry object. The
proxy checks the approved datasource, address and version-list path before
resolving the credential, even when the same job is allowed to read both.

- The [provider protocol](https://developer.hashicorp.com/terraform/internals/provider-registry-protocol)
  uses `/v1/providers/hashicorp/aws/versions` for `hashicorp/aws`.
- The [module protocol](https://developer.hashicorp.com/terraform/internals/module-registry-protocol)
  uses `/v1/modules/example/vpc/aws/versions` for `example/vpc/aws`.

The route comparison permits a literal `registry.terraform.io/` prefix
on either address. It preserves the plan key and exact URL. An address
qualified with another host cannot be shortened for this origin. A module
response that includes a source field still needs to match the supplied
package key exactly. Service discovery, redirects and package downloads
are outside these approvals.

## Maven Central

The nine Maven-backed managers use the same `groupId:artifactId` key.
The proxy interprets only group dots as directory separators, following
the [repository layout](https://maven.apache.org/repositories/layout.html).
For example, `org.example:My.Library` maps to
`/maven2/org/example/My.Library/maven-metadata.xml` on either listed
Central host. Case and artifact dots must match. An approval for one host
does not permit the other.

Only the [artifact-level metadata](https://maven.apache.org/repositories/metadata.html)
can list available versions for that key. Plugin group metadata,
version-level metadata, POM files, checksum files, JARs and wrapper
archives fall outside this route. Extracting a Maven wrapper distribution
URL does not grant access to its ZIP. The XML parser independently
compares supplied group and artifact fields with the package key.

## GitHub Packages Maven

A trusted grant must fix both the lowercase owner and the repository in
the [GitHub Packages repository URL](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-apache-maven-registry).
For example, the artifact `org.example:demo` can be approved at
`https://maven.pkg.github.com/publisher/Tools/org/example/demo/maven-metadata.xml`.
Neither a wildcard repository nor a Git clone alias is accepted. The
consumer repository is independently checked against the job. It need
not be the publisher. The resolver receives the exact approved URL
including the registry repository, with no substitution from the job.

The same group and artifact comparisons apply as for Maven Central.
The XML cannot prove who controls the publisher. Choosing a trusted
publisher and configuring its exact endpoint remain operator decisions.
No Basic authentication, token exchange or repository discovery is added.
The offline checks do not establish credential acceptance by GitHub.

## Limits of origin matching

A chart name alone cannot identify a Helm repository. Many independent
repositories can each serve an index containing that name. Similarly,
a shared object store can serve several SDK channels and unrelated
content under one hostname. These routes still require individual
operator review of the full URL, source and package. A future check
needs an explicit repository or bucket and channel binding before
matching a path on a shared host.

The metadata request remains a GET. APIs requiring a GraphQL body or a
new query string need a separate bounded request contract. The Quay
exception cannot authorize them.

## Offline evidence

Use the local toolchain from the [build instructions](../README.md).

```sh
cargo nextest run --locked --lib -E 'test(every_metadata_pair_respects_known_registry_ownership) | test(route_preflight_binds_known_metadata_paths_in_both_modes) | test(isolation::registry_path::tests::) | test(isolation::julia::tests::) | test(julia_runtime_grants) | test(pod_overview_returns) | test(orb_public_search) | test(devbox_public_search) | test(public_buildpack_requires) | test(glasskube_versions_never) | test(galaxy_role_selects) | test(puppet_module_rejects) | test(flutter_linux_catalog) | test(sdk_channel_approvals) | test(clojars_artifact_responses) | test(hex_metadata_binds) | test(helm_archive_grants_only) | test(dependency_tags_are_only) | test(anaconda_metadata_requires) | test(typst_public_index) | test(isolation::typst::tests::)'
cargo nextest run --locked --test lookup_matrix -E 'test(terraform_job_cannot_resolve_a_credential_for_its_sibling_route) | test(maven_coordinates_from_all_managers) | test(github_list_grants_preserve_extracted_repositories) | test(runtime_and_package_catalogs_preserve_real_extraction_keys) | test(raw_runtime_tags_are_normalized) | test(julia_runtime_grants) | test(pod_subspec_grant) | test(circleci_orb_grant) | test(devbox_grant_accepts) | test(buildpack_and_glasskube) | test(galaxy_role_grants) | test(puppetfile_module_grant) | test(fvm_selects_only) | test(dotnet_sdk_requests_one) | test(helm_archive_uses_each) | test(typst_preview_index_keeps)'
```

Replaying the [pinned Devbox sample](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/devbox/index.spec.ts)
returned 21.7.3, 22.0.0 and 22.2.0 for `nodejs` and rejected a different
package name. The pinned CircleCI v3 sample produced ten versions from
3.0.0 through 4.2.0. The mirror decoder rejected the same v3 page.

Both public Heroku Buildpacks samples in the pinned reader tests
lacked a top-level package ID. The mirror decoder rejected both.
Offline replay through the public route returned 0.17.0 and 0.17.1
for `heroku/python`, and 1.0.0 and 1.1.0 for `heroku/nohomepage`.
Swapping the package identity rejected each document. The [pinned
Glasskube index](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/glasskube-packages/__fixtures__/versions.yaml)
retained both `v1.22.0+1` and `v1.23.1+1`.

The [pinned Galaxy responses](https://github.com/renovatebot/renovate/tree/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/galaxy/__fixtures__)
returned three versions for `yatesr.timezone`. The same two-result
role search returned 11 versions for `DataDog.datadog` and 11 for
`datadog.datadog`, starting at 4.13.0 and 4.14.0 respectively.
An unrelated owner received no results from either page.

The [pinned Puppet Forge document](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/puppet-forge/__fixtures__/puppetforge-response.json)
returned four versions for `puppetlabs-apache` in offline replay.
The same page failed under a different owner with the same module name.

An isolated replay of the [pinned Flutter Linux index](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/flutter-version/__fixtures__/index.json)
returned all ten stable versions. No preview rows entered the result.
A separate synthetic page with a changed storage bucket was rejected.

Four [pinned SDK channel documents](https://github.com/renovatebot/renovate/tree/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/dotnet-version/__fixtures__)
returned 4, 6, 7 and 2 distinct SDK versions for channels 3.1, 5.0, 6.0
and 7.0 respectively in an isolated replay of the response parser.
Supplying any of these documents to the 8.0 route failed. This is
offline fixture evidence only.

The [pinned Hex fixtures](https://github.com/renovatebot/renovate/tree/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/datasource/hex/__fixtures__)
gave 20 raw versions of `certifi`. The official route returned 19 after
omitting `0.1.1` from the retirement map. A document naming a private
repository was rejected on the public route even with the matching
bare package name. The Clojars controls use synthetic fields based on
the [server tests](https://github.com/clojars/clojars-web/blob/main/test/clojars/integration/api_test.clj).

The archived [incubator index](https://github.com/helm/charts/blob/gh-pages/incubator/index.yaml)
at Git blob `064b0ef2840e557d6f1b6e09d6b9d2d3cdf9bd56` has 1,026,770
bytes across 27,980 lines and 73 chart keys. The previous decoder failed
on Jaeger's dependency tags. A control copy with only ten tag lists
removed succeeded. An isolated replay of the unchanged archive through
the new response parser selected Jaeger and Artifactory independently,
rejected an absent chart and rejected a bearer marker. The pinned
Renovate fixture still returned 27 Ambassador versions. These checks
use static repository files, without network transport or chart downloads.

An isolated replay of the pinned Anaconda fixture returned all 94
distinct versions when the route and document both named
`anaconda/pytest`. It rejected that same response for `main/pytest`.
The replay supplied synthetic public and bearer transport results to
the response parser. It did not contact an Anaconda server.

A separate Typst check selected one version among 98,689 unrelated
rows in a synthetic 16 MiB index. The response parser rejected one
additional byte. The isolated debug test process peaked at 19,220 KiB
RSS on one Linux run, including the input buffer. This measurement
excludes network transport, the supervisor and workers. It gives no
live index size or production memory guarantee.

An isolated Julia replay projected one stable version from a synthetic
16 MiB document containing a large file manifest. Adding one byte
caused rejection. A single debug test process peaked at 19,596 KiB RSS
including construction of the input buffer. This excludes transport,
the supervisor and any worker. The Trunk control projected two version
names and omitted a synthetic owner with a version-like name.

The typed grant matrix checks all 150 manager and datasource pairs at
54 paths on 45 origins in both modes. Of 16,200 decisions, 538 must return
the exact approved URL and 15,662 must return an invalid endpoint.
The same 8,100 bearer inputs also exercise the job proxy and the gateway.
Exactly 256 should reach a synthetic resolver that stops without issuing
a credential. The remaining 7,844 must stop before resolution. No test
performs a transfer or claims network-level egress isolation.

The Maven integration test checks the extracted coordinates for every
Maven-backed manager on all four hosts and in both modes. It compares
artifact-level admission with version-level denial. The GitHub test
checks all 22 registered manager and datasource pairs with extracted
repository names. Both grant modes must reject swapped list endpoints
and pull-request paths. The runtime and package tests check
31 extracted manager and datasource pairs covering Node.js, JSR, Dart,
Python, Ruby, Rust, Gradle, Bazel, Hex, Clojars, Elm, Hackage and Conda. A
separate Typst case checks the extracted preview key and public mode.
The fixed Go runtime list is eligible in public mode for all five
`golang-version` manager pairs. Eligibility at the lookup layer does
not enable automatic planning for every manager.
All eight Helm managers exercise grant admission and bearer denial
using their extracted keys. Admission alone does not imply that a chart
is present in this repository.

A local standalone run with Ohm and mold passed
the matrix and matched an independent case-encoding calculation on 20,480
Go URL cases. The check varied four characters in a module component over
`aA0.-~_Z`, then tested the encoded name, raw spelling, lowercase spelling,
an extra byte and percent-encoded markers. No network was involved.
These tests do not exercise a live Go proxy or the Go toolchain.
