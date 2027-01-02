# Offline provider contracts

The extraction API accepts a repository-relative path and UTF-8 text. The caller supplies a release map keyed by datasource and package name. No provider invokes an interpreter, contacts a registry, reads credentials, resolves a workspace, or generates a lockfile. The current implementation supports the following literal forms.

| Manager | Manifest | Example lookup key | Coverage |
| --- | --- | --- | --- |
| npm | package.json | `npm:@org/widget` | Top-level dependencies, devDependencies, optionalDependencies, peerDependencies. Literal npm aliases and [unhashed tool pins](#npm-package-manager-declarations) are also recognized. JSON is validated and byte offsets preserve surrounding formatting. |
| bundler | Gemfile | `rubygems:rack` | A single quoted gem name and one quoted version or [supported range](#bundler-requirements) on a line. No Ruby evaluation. |
| dockerfile | Dockerfile or Containerfile and dotted variants | `docker:example/app` | First-line syntax directive, literal FROM, COPY and RUN mount tags and [global tag defaults](#dockerfile-tag-arguments), optional registry port, platform selector and stage alias. |
| cargo | Cargo.toml | `crate:widget` | Normal, dev and build dependency tables at the top level, under workspace or under target selectors. Renamed packages use the package field. |
| github-actions | .github/workflows/*.yml or *.yaml, root or .github/actions/ action.yml or action.yaml | `github-tags:org/tool`, `github-runners:ubuntu` | Block-style job or step uses entries pointing to a remote repository. The repository key excludes the action subdirectory. Literal job container, service and `uses: docker://…` step images use Docker lookups. Numeric hosted runner labels use an approved family catalog. |
| composer | composer.json | `packagist:org/widget` | Top-level require and require-dev entries for vendor/package names. |
| gomod | go.mod | `go:example.org/widget` | Direct and block require entries including indirect modules and SemVer-shaped pseudo-versions. Retains the v prefix. A separate `golang-version:go` lookup updates numeric `toolchain go1.x.y` pins. |
| pip_requirements | requirements*.txt, constraints*.txt, requirements/*.txt | `pypi:foo` | Literal three-part equality pins. Preserves extras and inline environment markers. |
| pipenv | Pipfile | `pypi:foo` | Equality pins under packages and dev-packages. |
| pep621 | pyproject.toml | `pypi:foo` | Literal equality pins in project.dependencies, optional-dependencies and dependency-groups arrays. |
| poetry | pyproject.toml | `pypi:foo` | Main, development and group dependency tables, string or inline version. |
| gradle | *.versions.toml | `maven:org.example:foo` | Literal library versions using shorthand coordinates, module or group/name, including single-use `version.ref` aliases. Shared and ambiguous aliases are skipped. See [paired verification](lockfile.md#gradle-catalog-verification). |
| nuget | *.csproj, *.fsproj, *.vbproj, Directory.Packages.props, Directory.Build.props/targets, packages.config | `nuget:Example` | PackageReference, PackageVersion, GlobalPackageReference and DotNetCliToolReference with literal Version or VersionOverride, plus legacy package entries. |
| maven | pom.xml | `maven:org.example:foo` | Explicit groupId, artifactId and version for dependencies, plugins, extensions and parents. |
| terraform | *.tf, *.tofu | `terraform-provider:hashicorp/aws`, `terraform-module:example/vpc/aws` | Public-style source paths in required_providers and registry modules. Preserves a literal = or ~> operator. |
| helmv3 | Chart.yaml or Chart.yml | `helm:foo` | Block-form dependency lists with literal chart names and versions. |
| docker-compose | compose.yml, docker-compose.yaml and conventional suffixes | `docker:org/widget` | [Literal Compose images](#literal-compose-images) under services or V1 root mappings. Local builds are excluded. |
| nvm, nodenv | .nvmrc, .node-version | `node-version:node` | Numeric version with an optional v prefix. |
| pyenv, ruby-version, go-version | .python-version, .ruby-version, .go-version | `python-version:python`, `ruby-version:ruby`, `golang-version:go` | Literal tool versions. |
| asdf | .tool-versions | `node-version:node` | A single version per line for Node, Ruby, Python, Rust, Go, Terraform, Terragrunt, OpenTofu, Bazel or Bun. |
| rust-toolchain | rust-toolchain, rust-toolchain.toml | `rust:rust` | Literal toolchain version in a raw file or toolchain.channel field. |
| dotnet-sdk | global.json | `dotnet-version:dotnet-sdk` | Exact SDK version, preserving roll-forward policy. |
| dotnet-tools | dotnet-tools.json | `nuget:dotnet-ef` | Version fields scoped to the tools object. |
| gradle-wrapper | gradle-wrapper.properties | `gradle-version:gradle` | Official HTTPS distributions with three numeric version components. Checksum-bearing files are skipped. |
| pub | pubspec.yaml | `dart:widget` | Literal pins or caret versions in dependency, dev dependency and override maps. |
| pre-commit | .pre-commit-config.yaml or .yml | `github-tags:org/hook` | A GitHub HTTPS repo entry followed by a three-component revision, optionally v-prefixed. |
| gradle | build.gradle, build.gradle.kts | `maven:org.example:widget` | Literal Maven coordinates in common classpath, API, implementation and test dependency declarations. |
| gitlabci | .gitlab-ci.yml or .yaml | `docker:org/widget` | Job, default and top-level image tags. |
| circleci | .circleci/config.yml or .yaml | `docker:org/widget` | Block-style jobs and executors Docker image tags. Also accepts explicit versioned orb references in the top-level orbs map. |
| kubernetes | *.yaml or *.yml | `docker:org/widget` | Explicit workload kind followed by spec. Recognizes common pod, deployment and cron job container paths. |
| kustomize | Kustomization, kustomization.yaml or .yml | `docker:org/widget` | Block-form images lists with a newTag. Respects newName and skips digest entries. |
| droneci, woodpecker | .drone.yml and .woodpecker.yml, or .yaml | `docker:org/widget` | Literal Docker tags in block-form steps, services and pipeline entries. |
| npm | pnpm-workspace.yaml or .yml | `npm:@org/widget` | Literal named and default catalog entries. |
| mise | mise.toml or .mise.toml | `node-version:node` | Single-string pins for supported runtime tools under tools. |
| bazelversion | .bazelversion | `github-releases:bazelbuild/bazel` | Numeric literal version. |
| terraform-version, terragrunt-version, opentofu-version | .terraform-version, .terragrunt-version, .opentofu-version | `github-releases:hashicorp/terraform` (Terraform) | A numeric runtime version. A v prefix is retained when present. |
| bazel-module | MODULE.bazel | `bazel:widget` | Direct bazel_dep with name then version. |
| swift | Package.swift | `github-tags:org/widget` | GitHub HTTPS URLs with from or exact. |
| cocoapods | Podfile | `pod:Widget` | Literal pod or subspec, with optional pessimistic operator. |
| mix | mix.exs | `hex:widget` | Two-element Hex dependency tuples. |
| gemspec | sample.gemspec | `rubygems:widget` | Ruby add_dependency and runtime or development variants. |
| sbt | build.sbt | `maven:org.example:sample` | Literal Maven coordinates. Cross-built Scala artifacts with %% are skipped. |
| conan | conanfile.txt | `conan:widget` | Plain Conan package references under requires, test_requires, tool_requires or build_requires. No user or channel suffixes. |
| deno | deno.json | `jsr:@example/foo` | Direct npm or scoped JSR imports. No JSONC, subpath mapping or URL resolution. |
| sbt-version | project/build.properties | `maven:org.scala-sbt:sbt` | A single sbt.version setting. |
| unity3d | Packages/manifest.json | `unity3d:com.example.widget` | Package Manager dependencies. Supply releases for the selected registry. No registry scope resolution. |
| helmfile | helmfile.yaml | `helm:redis` | Literal repository/chart pairs under releases, with unambiguous chart names only. |
| ansible-galaxy | requirements.yml | `galaxy-collection:example.widget` | Block-form collections or roles lists. Skip src, source or type overrides. |
| bitbucket-pipelines | bitbucket-pipelines.yml | `docker:org/build` | Top-level and service image references and simple default pipeline steps. |
| deps-edn | deps.edn | `clojure:example/widget` | Single-coordinate lines with a literal :mvn/version. |
| leiningen | project.clj | `clojure:example/widget` | Simple bracketed name/version pairs. |
| bun-version | .bun-version | `npm:bun` | Literal Bun version, using its npm distribution. |
| fvm | .fvmrc | `flutter-version:flutter` | Only a single Flutter pin, without flavors or other settings. |
| paket | paket.dependencies | `nuget:Widget` | Simple NuGet lines, optionally with an equality operator. The caller selects the registry. |
| kotlin-script | build.main.kts | `maven:org.example:scripting` | Single-coordinate DependsOn annotations in *.main.kts. |
| scalafmt | .scalafmt.conf | `github-releases:scalameta/scalafmt` | One quoted version at column zero. |
| gleam | gleam.toml | `hex:widget` | Literal Hex pins under dependencies and dev-dependencies. |
| pixi | pixi.toml | `conda:widget` | String pins in dependencies, host-dependencies or build-dependencies. No channel or target resolution. |
| quadlet | app.container | `docker:org/app` | One literal Image in the Container section, without continuations. |
| tflint-plugin | .tflint.hcl | `github-releases:org/sample` | Top-level plugin block with GitHub source and version. |
| helm-requirements | charts/requirements.yaml | `helm:chart` | Classic Helm dependency list. Same restrictions as Chart.yaml. |
| proto | .prototools | `node-version:node` | Top-level pins for recognized runtime tools. |
| elm | elm.json | `elm-package:elm/core` | Application direct dependencies and test dependencies. Derived indirect entries are ignored. |
| julia | Project.toml | `julia-general-metadata:Widget` | Legacy literal adapter only; actual [General exact UUID and manifest preview](julia-identity-reference.md) is separate and read-only. Runtime compat is not a registered package. |
| mint | Mintfile | `github-tags:org/tool` | One GitHub release tag per line. |
| puppet | Puppetfile | `puppet-forge:org-widget` | Literal Forge slug and version without source options. |
| cloudbuild | cloudbuild.yaml | `docker:org/builder` | Block-form Cloud Build steps with literal name properties. |
| azure-pipelines | azure-pipelines.yml | `docker:org/build` | Root and job containers or explicit resources.containers image values. |
| tekton | task.yaml | `docker:org/tool` | Task and ClusterTask step or sidecar image values following kind. |
| devcontainer | .devcontainer/devcontainer.json | `docker:org/dev` | Top-level image in strict devcontainer.json or .devcontainer.json. No JSONC or features. |
| crow | .crow.yml | `docker:org/app` | Block-style steps and service image values. |
| cpanfile | cpanfile | `cpan:Example` | Quoted module names and requirements; explicit bounded Perl decimal/dotted module versioning. The checked release parser maps module separators to distribution hyphens. Nonstandard module-to-distribution mappings need a separate release map. |
| typst | document.typ | `typst:widget` | Literal preview imports in .typ documents. |
| rebar | rebar.config | `hex:widget` | Single-line Hex dependency pairs. No Erlang evaluation or dependency block resolution. |
| setup-cfg | setup.cfg | `pypi:widget` | Indented exact pins in options dependency lists and extras sections. |
| pip-compile | requirements.in | `pypi:sample` | Simple equality pins in requirements*.in or requirements/*.in. No output regeneration. |
| gitlabci-include | ci/.gitlab-ci.yml | `gitlab-tags:org/pipeline` | Block-list include project/ref pairs with numeric tags; explicit bounded semver-coerced labels. |
| pep723 | tool.py | `pypi:widget` | One column-zero script metadata block in Python. Exact requirements only. No Python execution or syntax analysis. |
| homeassistant-manifest | custom_components/widget/manifest.json | `pypi:widget` | Exact requirement strings in integration manifests under components or custom_components. |
| crossplane | provider.yaml | `docker:org/provider` | Provider, Configuration or Function package following API version and kind. |
| travis | .travis.yml | `node-version:node` | Top-level node_js scalar or block sequence. |
| jenkins | jenkins/plugins.txt | `jenkins-plugins:widget` | Literal plugin pins in jenkins/plugins.txt or jenkins-plugins.txt. |
| cake | build.cake | `nuget:Example` | Ordered package and version arguments in addin or tool directives. |
| haskell-cabal | widget.cabal | `hackage:widget` | A three-component equality pin on a build-depends line. |
| ant | ivy.xml | `maven:org.example:widget` | Literal Ivy dependency attributes. No resolver selection or revision constraints. |
| maven-wrapper | .mvn/wrapper/maven-wrapper.properties | `maven:org.apache.maven:apache-maven` | Unhashed official distribution ZIP only. Directory and archive versions must match and are edited together. |
| bazelisk | .bazeliskrc | `github-releases:bazelbuild/bazel` | Single version setting without alternate URLs or verification checksum. |
| argocd | app.yml | `helm:widget` | One Application Helm chart in spec.source. No Git paths or multi-source arrays. |
| flux | release.yaml | `helm:widget` | One HelmRelease chart under spec.chart.spec. |
| fleet | fleet.yaml | `helm:widget` | One chart and version under a top-level helm key. |
| helm-values | values.yaml | `docker:org/tool` | Top-level image repository and tag. No separate registry or digest. |
| buildkite | .buildkite/pipeline.yml | `github-tags:buildkite-plugins/docker-buildkite-plugin` | Indented unqualified plugin keys under plugins. No custom source resolution. |
| buildpacks | project.toml | `docker:org/tool` | Docker URI pins in buildpack group tables or a separate buildpack ID and version pair. |
| renovate-config | renovate.json | `github-tags:org/presets` | Top-level extends array of GitHub preset pins in strict JSON. No preset execution. |
| jsonnet-bundler | jsonnetfile.json | `github-tags:org/lib` | GitHub HTTPS dependency sources with literal version tags. |
| xcodegen | project.yml | `github-tags:org/widget` | GitHub package URLs followed by from or exactVersion in a block mapping. |
| pip_setup | setup.py | `pypi:widget` | A multiline literal list of exact requirements only. No Python execution. |
| bicep | main.bicep | `docker:example.org/modules/widget` | Literal br registry module references in resource declarations. |
| html | index.html | `npm:widget` | A single script element on its own line using an exact jsDelivr npm or UNPKG URL. Additional attributes including integrity are skipped. |
| bazel | WORKSPACE.bazel | `github-tags:org/widget` | Ordered name, GitHub HTTPS remote and tag in git_repository. No other arguments. |
| terragrunt | terragrunt.hcl | `github-tags:org/modules` | A terraform block containing only a GitHub HTTPS source with a ref query. |
| ansible | roles/app/tasks/main.yml | `docker:org/app` | Literal Docker container module images in tasks, playbooks or ansible paths. |
| batect | batect.yml | `docker:org/app` | Image property of a top-level container definition. |
| runtime-version | runtime.txt | `python-version:python` | Single python-prefixed runtime pin. |
| smithy | smithy-build.json | `maven:org.example:widget` | Literal Maven coordinates in the maven.dependencies array of a JSON manifest. |
| cdnurl | lib.mjs | `npm:widget` | Static JavaScript or TypeScript import lines with explicit jsDelivr npm or UNPKG URLs. |
| bitrise | bitrise.yml | `bitrise:widget` | Literal step references inside workflows. Requires a single-step library snapshot. |
| nix | flake.nix | `github-tags:org/widget` | Direct inputs.name.url assignments using an exact GitHub tag. No Nix evaluation or flake.lock updates. |
| helmsman | desired-state.yaml | `helm:widget` | Direct app chart and version pairs in YAML desired state. Disabled apps are skipped. |
| vendir | vendir.yml | `docker:org/app` | One Config document with path-first directories and contents and a literal image URL. No vendoring or lockfile updates. |
| apm | apm.yml | `github-tags:org/widget` | Simple GitHub pins under dependencies.apm or devDependencies.apm. Branch and commit tracking are excluded. |
| velaci | .vela.yml | `docker:org/app` | Literal image tags in steps, services and staged steps. |
| glasskube | widget.yml | `glasskube-packages:widget` | One Package or ClusterPackage document with spec.packageInfo fields. Repository selection belongs to the caller. |
| devbox | devbox.json | `devbox:widget` | Strict JSON array of name and version strings. No JSONC, lockfile or Nix resolution. |
| meteor | package.js | `npm:widget` | One exact quoted pair per line in a complete Npm.depends block. Dynamic entries skip the block. |
| osgi | src/main/features/demo.json | `maven:org.example:widget` | Feature model v1 bundles in strict JSON, either strings or objects with Maven IDs. |
| bun | bun/package.json | `npm:widget` | Top-level default catalog and ordinary package declarations when the snapshot includes a sibling bun.lock or bun.lockb. Registry datasource remains npm. |
| ocb | builder-config.yaml | `go:example.org/tool` | Direct gomod entries in common collector component lists of builder or builder-config YAML. No import path migrations. |
| sveltos | profile.yaml | `helm:widget` | One Profile or ClusterProfile with a two-space indented helmCharts block in spec. |

Most readers require a full three-component SemVer literal after removing supported prefixes. Docker images, GitHub Actions uses, Travis Node versions, standalone runtime pins, asdf, mise and proto also recognize one- and two-component numeric tags. Short pins need `versioning: "loose"` or Docker-specific `versioning: "docker"` in the planner. Both strategies require a supplied tag with the same precision. A tag such as v5.1.2 cannot create v5. Loose selection also preserves the v prefix. Explicit Docker selection takes the whole observed tag, including its prefix. The editor matches the original dependency identity and rejects stale or ambiguous locations. A job partition only describes intended work. It does not create an isolated operating system environment.

## Known limitations

- Unsupported paths, expressions and constraints can yield no matches. An empty result does not establish a complete scan. Never prune existing branches based on this output.
- Workspace references, URLs, overrides and compound ranges are unsupported. JSON escape sequences in a version are not decoded for editing.
- Gemfile, Dockerfile, Gradle, Bazel, Swift, Podfile, Mix, gemspec, sbt, EDN, Leiningen and YAML readers are line-oriented and may miss declarations or match text in embedded literals. They are not complete parsers. Review changes before use.
- [Multi-stage Dockerfile tests](../tests/dockerfile_stages.rs) cover identical tags in several literal `FROM` instructions. Renovo plans one update per image, preserves platform selectors, stage names and line endings, and rejects a proposed patch that updates only some matching stages. Distinct recognized tags of one image or duplicate stage aliases make the file ambiguous. A non-comment line containing `<<` holds the file to avoid editing embedded script text. A single backslash continuation may follow `FROM` or the platform selector. Platform-qualified `scratch` and references to earlier stage names preserve the last external image's role. Local stage references, digest pins and general variable expansion have no automatic version edit.
- Docker tags allow an optional v prefix and an exact hyphenated suffix such as -alpine3.20. The numeric precision and suffix must match the current image. Tags with other distributions, digest references and image-name variables are skipped.
- Cargo handles bare one- and two-component requirements in ordinary strings, inline tables and expanded dependency tables. The [Cargo contract](../tests/cargo_requirements.rs) exercises the project and fuzz manifests directly. A stable release outside the current compatible range can advance the requirement while preserving its component count. For example, 0.4.9 satisfies 0.4 and 0.5.7 can move it to 0.5. This does not regenerate Cargo.lock or extend lockfile verification to range requirements.
- Cargo alternate registries, Git, local paths, workspace inheritance at the consumer site, short operator-prefixed expressions and wildcard requirements are skipped.
- Actions commit SHAs, local actions and expressions are skipped. A release list must use the same tag naming convention as the existing reference.
- Multiple identical references within one file cannot be edited independently. Manifest edits do not guarantee a resolver can install the new version.

- Python readers do not process include directives, hashes, links or compound ranges. Pipfile and Poetry skip explicit source overrides. No PEP 440 ordering is implemented.
- Go replacements, excludes and import migrations are outside the reader. The planner filters cross-major changes to v2 or later.
- The .NET JSON readers require strict JSON without comments. XML readers do not expand properties or imports. Gradle catalog references to shared versions are not edited.
- Terraform support uses a limited token reader. Heredocs cause a parse error. Provider and module versions must be explicit literals with a supported operator.
- Clojure names are used verbatim. Supply releases from the configured repository. Neither aliases nor repository overrides are resolved.
- Helm does not resolve repository identity. Supply release data only when chart names are unambiguous. Local and OCI dependencies are skipped.

## Registry response readers

`registry::releases` accepts a single supplied response body. It extracts version names from npm and Unity package documents, JSR package metadata excluding yanked versions, GitHub tag and non-draft release lists, non-retracted Dart package versions, Docker tag pages, RubyGems version lists, crates.io version lists, .NET per-channel SDK release metadata, NuGet flat-container indexes, PyPI release documents, Terraform registry provider/module version lists, Packagist P2 responses, Go module lists, Gradle/Node/Go version arrays and Maven metadata XML. No network requests or pagination are performed. Merge all pages before planning. Explicitly yanked releases are excluded where supported. PyPI requires at least one file that is not marked yanked. Additional readers cover Bazel Central Registry metadata excluding yanked versions, Hex packages excluding retired releases, CocoaPods trunk pod details, Artifact Hub chart details, Docker Hub tag pages, GitLab/Gitea/Forgejo tag and non-draft release arrays, and Bitbucket Cloud/Server tag lists. For Helm repository indexes, use the package-bound reader below.

### Scoped registry identity

A package-scoped PyPI lookup requires ASCII alphanumeric endpoints with
only letters, digits, dots, underscores and hyphens inside. Name comparison
ignores ASCII case and folds internal separator runs. Boundary separators
must never disappear during comparison.

On `pypi.org`, the proxy reserves `/pypi/{project}/json` for the
`pypi` datasource. It checks the project before resolving a scoped
credential. A request for `My__Demo` can bind an exact approved URL
ending in `/pypi/my-demo/json`. The name comparison does not rewrite
the URL. Version-specific documents, Simple API paths, percent-encoded
names and nondefault ports are outside this release-index contract.
A private mirror retains its own exact URL binding. This check does
not grant permission to run a Python lockfile worker.

A scoped Dart lookup also checks
each supplied pubspec name and version against the package and version
row, including retracted rows. Reduced responses without pubspecs still
depend on the supervisor binding the correct endpoint.

### Go toolchains and module pins

The Go reader keeps the `go` language compatibility floor unchanged. A literal
`toolchain go1.x.y` is eligible for a strictly newer numeric Go 1 version when
the floor is absent or a compatible two- or three-component Go 1 version.
Duplicate directives reject the file. A default, custom or incompatible
toolchain yields no runtime pin. Only the numeric span is edited, preserving
`go`, whitespace, comments and module requirements. A runtime release list
cannot update a requirement, which uses the separate `go` datasource.

The [Go tests](../tests/go_toolchain.rs) also cover current-as-release
replays for both `v0.0.0-TIMESTAMP-REVISION` and
`vX.Y.Z-0.TIMESTAMP-REVISION`. These are literal SemVer comparisons. They do
not validate revision ancestry, resolve replacement directives, refresh
`go.sum` or execute Go tools.
Read-only planning remains available when a Go artifact is present. Ordinary manifest patches, local branches, staged candidates and recovery enforce the [Go companion ownership guard](lockfile.md#go-module-companion-ownership).

Run `python3 -B scripts/gomod_oracle.py "$work" --binary "$binary"` with
the prepared reference checkout described below. It generates three
synthetic manifests and compares exact file, manager, source, name and pin
identities for 21 direct and 21 indirect requirements plus three suggested
toolchains. Seven requirements exercise the three Go pseudo-version forms.
The comparison reports counts only. It verifies the reference language
floors separately. It does not compare default enablement of indirect
updates, commit resolution or lockfile regeneration.

### Helm repository indexes

Call `registry::releases_for("helm", approved_chart, bytes)` on a complete
`index.yaml` from an independently approved repository. The supervisor binds
the origin and chart name. This reader does not contact repositories, follow
URLs, download archives, check chart digests or request credentials. Unbound
`registry::releases` rejects YAML. Artifact Hub JSON keeps its separate
single-package `available_versions` contract.

The accepted block form begins with `apiVersion: v1` and `entries:`, optionally
preceded by a document start marker. Each literal chart key has an empty
list (`[]`) or release mappings with a matching name, a three-component SemVer
(possibly prefixed by `v`) and a nonempty block list of URLs. The reader
returns raw versions, including deprecated charts. It ignores app versions,
nested dependency versions and other charts. An explicitly empty list yields
no versions. An absent chart, duplicate chart, duplicate release or malformed
record anywhere in the index rejects the response.

This is a restricted parser with two-space indentation. It accepts simple
scalar fields, annotations, maintainer and dependency records, keywords,
sources and an optional generated timestamp or server context. A dependency
may also contain a scalar `tags` list after its first field, as in the
[incubator archive](registry-scopes.md#helm-incubator-archive). Unsupported
features include aliases, YAML type tags, multiline block scalars, inline
comments, other nested dependency lists, flow collections other than empty
chart lists and multiple documents. Bounds are 16 MiB, 250,000 lines and
16 KiB per line.
The [index tests](../tests/helm_index.rs) exercise both list indentations,
cross-chart isolation and rejection of malformed trailing records.

To replay a prepared, trusted reference checkout on a credential-free runner,
use `python3 -B scripts/helm_oracle.py "$work" --binary "$binary"` with the
same checkout and executable as `scripts/verify_reference.sh`. The replay
checks the pinned archive, source files and three index digests before
comparing Renovate's YAML schema projection to `releases-for helm CHART`.
It compares each chart's exact version set, with seven chart cases and 91
versions across the indexes. The one known empty chart is omitted by
Renovate and represented by an empty list in Renovo. The report contains
only aggregate counts, revision and a digest bound to each index and chart.
This comparison excludes transport, URL selection and digest resolution.

When the expected identity is known, use `registry::releases_for`. It rejects conflicting package names in supported response fields, including npm package and version names, crate metadata, PyPI project names, Maven coordinates, Docker repositories, Conan recipes, Packagist package keys, CPAN distributions, Galaxy collection identities, Puppet module slugs and Linux package indexes. This is a consistency check. Pages without an identity, such as tag arrays, still require a trustworthy binding between the requested package and metadata endpoint. The raw `registry::releases` decoder has no expected identity.

The response contract in `tests/registry_matrix.rs` checks 88 datasource IDs against synthetic pages in `fixtures/registry-matrix.json`. Every datasource used by the manifest matrix has at least one response example. The manifest test assigns a synthetic response to each lookup and requires the parsed releases to produce exactly the same grouped plan as the literal release map. Some additional sources are available for custom managers. Coverage is limited to the documented page shapes.

- For Rust, CPython and Ruby supply a GitHub tags array for the corresponding runtime. Only stable numeric three-component tags are retained. Ruby underscores become dots.
- The rust-version alias accepts the same array as rust. Flutter platform release lists retain stable releases. A Dart archive VERSION response represents one release.
- For CDNJS or Anaconda supply a package document with a versions array. For GitLab packages supply an already filtered, single-package page. Non-default statuses are skipped.
- Elm release timestamps and stable Julia release maps require semantic version keys. The legacy Hackage names-only adapter accepts dotted numeric versions but cannot represent the actual current-dependent deprecation/PVP behavior; [reviewed exact PVP widening](pvp-cabal-reference.md) is a separate finite projection that preserves component width and unpreferred status. Swift registry releases with problem details are skipped.
- Deno module metadata requires a versions array. Repology package rows and Puppet Forge release pages must be scoped to a single package. Deleted Puppet releases are skipped.
- The legacy Julia General TOML reader requires a tree identifier and a SemVer key and skips yanked entries. It is not the fixed GeneralMetadata.jl `info.json` plus `versions.json` API. The [separate exact General review](julia-identity-reference.md) binds both responses and preserves current-dependent deprecation semantics.
- Supply only tags for Azure Repos, one addon for EKS or one database engine for RDS. These readers extract identifiers and do not evaluate platform compatibility.
- git-refs accepts both branch and tag rows. Supply a filtered list to avoid namespace collisions. No branch tip or commit digest updates are inferred.
- APKINDEX and Debian Packages text must be prefiltered to one package and architecture. RPM primary XML reads only the upstream version with zero or absent epoch. Distribution-specific ordering, release numbers and architecture constraints are not implemented.
- MetaCPAN releases, Typst package records, Jenkins plugin versions and Azure pipeline task versions must be prefiltered to one identity. Adoptium release entries use version_data.semver. UNPKG metadata describes one concrete package release. unity3d-packages is an alias for the Unity package reader.
- sbt-package and sbt-plugin accept Maven metadata for a caller-selected cross-build variant. A plugin may also be represented by one Ivy module revision. No Scala or sbt variant resolution is performed.
- Custom datasource inputs accept the normalized releases array only. No network fetch, template or transformation is performed. Deprecated entries are excluded. For a single Nextcloud app or Artifactory version search the reader skips nightly or integration releases respectively.
- CircleCI orb inputs are scoped GraphQL responses with data.orb.versions.edges. Buildpack registry pages require an ID and version objects. Bitrise inputs must be a step library fragment scoped to one step.
- GitHub release attachment pages return non-draft tags with at least one uploaded asset. Platform selection, file retrieval and checksum verification are outside this reader.
- [Repeated GitHub Actions references](../tests/github_actions.rs) to the same repository and literal tag share one dependency. A single edit rewrites those job and step references in source order. It keeps subdirectories, YAML quotes, comments and version precision. Git object IDs and nested script bodies stay untouched. Mixed release tags for one repository or duplicate uses keys in one recognized step reject the workflow.
- GitHub Actions accepts a single literal job-level `runs-on` label with Windows 20YY, two-digit macOS or Ubuntu YY.04 and YY.10 suffixes. The [runner contract](../tests/github_runners.rs) preserves quotes and comments. A [synthetic catalog](../fixtures/github-runners.json) uses family names with numeric version strings and optional Boolean `isDeprecated` and `isStable` flags. Deprecated and explicitly unstable entries are excluded. The supervisor must supply trusted availability information. Identical labels in distinct jobs produce one update that changes every matching job. Mixed numeric versions of the same family or duplicate job-level runner keys reject the workflow. The exact catalog names `ubuntu-arm`, `windows-arm`, `macos-intel`, `macos-large` and `macos-xlarge` select distinct variants. Supply numeric labels without suffixes in each catalog, such as `24.04` for `ubuntu-arm` or `11` for `windows-arm`. A release under `ubuntu` cannot authorize changing `ubuntu-22.04-arm`.
- A [project workflow](../.github/workflows/candidate.yml) exercises literal Ubuntu matrix includes with `runs-on: ${{ matrix.runner }}`. Each recognized row starts with `- arch: x86_64` or `- arch: aarch64` followed by a literal `runner` field two spaces deeper and the corresponding architecture. Renovo never evaluates the expression. Other matrix forms, arrays, latest aliases, custom sizes and live runner discovery are unsupported.
- **Metadata only** covers four inputs. AMI pages yield available IDs from a single owner and architecture. Azure resource records yield date-shaped API strings. GitHub commit metadata yields one object ID. Kubernetes APIGroup records yield qualified versions. There is no ordering, upgrade planning, manifest editing or lookup policy for these opaque IDs.
- Devbox pages carry the package name and releases. Hermit search arrays require an exact package selection or a single row. Channels are excluded. Hex Bob build lists yield stable three-component Elixir or Erlang releases only. Glasskube accepts a simple latestVersion header followed by a block list of versions with a matching latest entry.
- Git tags accept the text format of `git ls-remote --tags`. Peeled annotated tags collapse into a single name. The reader never invokes Git.
- Conan accepts a single-package recipe search list, without a channel or with the default `@_/_` suffix.
- Other inputs include Ansible Galaxy role versions and collection versions, Clojars recent versions, the Homebrew formula stable version and endoflife.date latest versions per cycle. These snapshots can be incomplete and do not imply lifecycle filtering.

The integration test in `tests/contracts.rs` groups five baseline updates. The fixtures in `tests/extended_providers.rs` cover additional readers and source-preserving edits. The baseline test checks job separation, exact edits, rejection of stale updates, re-extraction and a second plan with no changes. This is an offline contract test, not an upstream equivalence result.


## Local smoke snapshot

Run `renovo plan < fixtures/provider-matrix.json` to inspect the offline partitions for synthetic, single-version inputs. The matrix contract in `tests/provider_matrix.rs` expects 123 distinct Renovo manager IDs from 123 supplied files. Each contributes one update to a shared group. The test checks 123 planned job partitions, reconstructs exact file contents, rejects the now-stale plan and requires a second scan to produce no updates. A second test exercises CRLF preservation, replacement length changes, invalid replacements, identity mismatches, truncated inputs and Unicode insertions for every fixture. This counts recognized literal forms, not complete upstream compatibility. These versions are deliberately fictitious. No fixture asserts real registry availability, a resolver result or upstream parity.

## Manifest and artifact boundaries

The [boundary tests](../tests/provider_boundaries.rs) distinguish three cases.

- Without a sibling Bun lock, a Bun default catalog and npm dependencies in one package.json produce separate manager jobs. With a sibling lock, the supervisor binds ordinary declarations to Bun before grouping. Catalog references stay intact. Manifest-only proposals cannot add or replace lockfiles.
- The regex and JSONata custom managers can update literal versions together using supplied release snapshots. Their settings cannot grant access to a registry. See the [planner](planner.md) for the supported expression subset.
- Git submodules require changing a gitlink. Hermit requires managing package links. Homebrew and the Batect wrapper can require replacement checksums. Copier can regenerate a project. Renovo rejects direct manifest edits under these five manager IDs. [Separate adapters](compatibility.md#separately-scoped-adapters) handle reviewed inputs. A successful parse of metadata such as a Homebrew version does not authorize a mutation.

The last two cases sit outside the built-in matrix. The tests check the closed lookup policy even when a caller supplies a matching public grant. Custom text matching is still possible on files explicitly selected by a custom configuration. It cannot carry out artifact operations.

### NuGet version indexes

The proxy binds `api.nuget.org` to the `nuget` datasource for Cake,
.NET tools, NuGet projects and Paket. The
[flat-container version index](https://learn.microsoft.com/en-us/nuget/api/package-base-address-resource#enumerate-package-versions)
contains version strings without a package identity. For an approved
`Newtonsoft.Json` read, only the exact path
`/v3-flatcontainer/newtonsoft.json/index.json` is eligible on this host.
The check compares the lowercase ASCII spelling without folding periods,
underscores or hyphens. It preserves the package key in the plan.

The operator supplies the exact URL. Renovo does not fetch a service
index or discover new endpoints during admission. A changed public
base path would require review. A different feed host keeps its own
explicit route. A version-index approval cannot authorize downloading
a package or its manifest from `api.nuget.org`.

### Composer release metadata

A `packagist` grant for `example/demo` on `repo.packagist.org` can
select exactly one of the [Packagist P2 documents](https://packagist.org/apidoc).
The tagged releases are at `/p2/example/demo.json` and branch versions
at `/p2/example/demo~dev.json`. Selecting one URL does not issue a second
request. The route validator checks the
[Composer name syntax](https://getcomposer.org/doc/04-schema.md#name)
before matching both path segments. The project can include a double
hyphen between words. The vendor cannot. This prevents a package spelling
that includes `~dev` from designating the branch feed as a tagged page.
A known origin does not imply a complete response. The response parser
still requires the single matching package entry and checks supplied names.

### Offline registry routing coverage

The offline `every_metadata_pair_respects_known_registry_ownership` test
checks [reviewed registry routes](registry-scopes.md) against all 150
manager and datasource pairs in public and bearer modes. Valid grants
must preserve the original URL. Unsupported substitutions must report
an invalid endpoint. Other origins,
including private mirrors, still rely on separately reviewing the exact
grant. The test does not check server behavior or contact the registries.

### NuGet lock ownership

The comparison between Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
and [the candidate revision](https://github.com/renovatebot/renovate/blob/d20d23f28f297b4ff3308e6bb60e7effc05e2a58/lib/modules/manager/nuget/lock-file.ts)
changes the lock associated with a project. PackageReference syntax stays
the same. The candidate can resolve `NuGetLockFilePath` in a project or
inherited `Directory.Build.props` and collect the corresponding artifact.
The reference pin remains unchanged.

Renovo keeps extraction available. The [snapshot checks](../tests/nuget_locks.rs)
reject manifest-only dry runs and patch reconstruction for projects with
a sibling `packages.lock.json`, a project-specific lock or a lock setting in the project or an
ancestor's `Directory.Build.props`, `Directory.Build.targets` or
`Directory.Packages.props`. Shared props and targets are held if any
supported project in the snapshot has a lock setting or any default lock
or project-specific lock is present. Editing legacy `packages.config` does not trigger this check. A supplied
`packages.config` with a lock-setting token still holds a shared edit in
the snapshot. Git does not load this legacy file as settings evidence.

The [NuGet client](https://github.com/NuGet/NuGet.Client/blob/c818110d3e29217adde422e18795b09f7c8928f6/src/NuGet.Core/NuGet.ProjectModel/ProjectLockFile/PackagesLockFileUtilities.cs)
checks for `packages.<project>.lock.json` before the shared default.
It strips the final project extension and replaces spaces with underscores.
For example, `App Web.Core.csproj` can use `packages.App_Web.Core.lock.json`.
A lock for another stem in the same directory does not block a project-only
edit. A shared declaration must account for every such lock. Both the snapshot and Git inventory match lock filenames without
regard to ASCII case. Directory names retain their exact spelling. The
[regression cases](../tests/nuget_snapshot_consistency.rs) cover both
default and project-specific lock names. Each check indexes the proposed
manifests once per group and visits each inventory entry at most once.
A project scope spanning more than 4,096 distinct ancestor directories,
including the root, requires separate review.

For a snapshot-only plan or patch the caller must supply complete
project, ancestor and lock inputs. Local branch creation and the staged
publication reader independently inspect the approved Git tree. Omitting
a sibling lock or ancestor props file from the snapshot or deleting it
from the work tree cannot skip this second check. For a shared declaration,
all supported projects and shared files in that tree are relevant. For a
single project, unrelated sibling trees do not block publication. The
reader rejects relevant symbolic links, more than 256 evidence files or
more than 8 MiB of combined evidence. It checks both tracked originals
and proposed manifest contents for lock settings.

A case-insensitive text check for `NuGetLockFilePath`,
`RestorePackagesWithLockFile` and `RestoreLockedMode` also holds comments,
conditions, resets and missing custom locks. It does not evaluate MSBuild,
follow arbitrary imports, regenerate locks or inspect the host filesystem.
A single-file edit or a dependency-only plan cannot certify lock coverage.
The separate [NuGet leaf proposal](nuget.md) verifies a closed reviewed
project and its default, literal custom or restricted ancestor-defined lock without enabling publication.
The separate [graph-preserving proposal](nuget.md#explicit-graph-preserving-proposal) keeps a complete independent direct/transitive graph and all dependency constraints unchanged. Neither mode relaxes ordinary lock or publication holds.

The [XML comparison](../scripts/xml_types_oracle.py) stages twelve
[synthetic project inputs](../scripts/nuget_lock_oracle.py) for the
pinned extractor under a temporary local directory. It checks the exact
dependency and lock file list for each project. A separate read-only probe
against the reviewed [follow-up commit](https://github.com/renovatebot/renovate/commit/7415feefa29e4967ae73567ed702203db69d6aaf)
checks both the lock path selected by its resolver and the lock files
returned by extraction. That comparison does not alter the reference pin.

| Project | Pinned extractor | Follow-up extractor | Renovo patch |
| --- | --- | --- | --- |
| Plain project with an unrelated named lock | No lock | No lock | Edit and converge |
| Named lock for App Web.Core | No lock | No lock | Hold |
| Sibling lock | Sibling | Sibling | Hold |
| A and B sharing parent props | No locks | One central lock per project | Hold both |
| C importing its parent props | No lock | Central lock for C | Hold |
| D with lowercase project override | No lock | Project-local custom file | Hold |
| E with empty property reset | Sibling | Sibling | Hold |
| F with a nearer empty props and an existing default lock | Sibling | Sibling | Hold |
| G with a nearer empty props and no default lock | No lock | No lock | Hold |
| H defining a local path after importing parent props | Sibling | Local lock | Hold |
| I importing parent props after defining a local path | Sibling | Central lock | Hold |

The native replay isolates each project while retaining the lock and
props evidence. It requires the exact lock-verification diagnostic and
empty output from both `plan` and `patch` on all eleven held projects.
The plain project is tested alongside unrelated locks. The probe does
not run a restore or claim byte parity for lock generation.

A pinned XML capture and the separate follow-up capture completed on
Linux using Node.js 24.24.0 and pnpm 11.29.1. The pinned extraction
returned five locks; the follow-up returned nine, with six changed
discovery decisions. All twelve native snapshot checks passed against
the baseline Renovo build at `57176f60`. The near-empty props cases
remain conservatively held even when the follow-up resolver selects a
default lock absent from the inventory.

To reproduce the follow-up comparison, independently prepare a
disposable checkout of the follow-up archive with the process in
[the oracle guide](oracle.md), not the reference checkout. Its source
archive SHA-256 is
`d7bd13aeb2a20bcfbe7ed946fa81210f7714cf98f30cff081f69f9c6e8908247`.
Install its own frozen production dependencies without scripts. The
[comparison driver](../scripts/nuget_lock_candidate_oracle.py) verifies
the pinned archive and runtime TypeScript inputs before executing the
read-only probe. Neither project scripts, MSBuild nor registry lookups
run during the comparison.

```sh
python3 -B scripts/nuget_lock_candidate_oracle.py FOLLOW_UP --binary target/release/renovo
```

### Reproducing NuGet Git checks without a build

With a trusted local binary, run the standalone replay from the checkout.

```sh
python3 -B scripts/nuget_lock_oracle.py --binary target/debug/renovo
```

A successful run reports twelve snapshots, five SHA-1 and five SHA-256
Git cases. In each disposable repository the replay commits the test
files, then removes the companion files from the work tree and omits
them from the CLI input. A plain project can still create a local
branch and pass `stage-check`. A sibling or named lock, inherited props or a
parent import blocks creation. The replay also constructs a prior
candidate for each held case and requires `stage-check` to reject it.
The replay needs Git with SHA-256 repository support. It does not run
MSBuild, contact a registry, require credentials or publish a branch.

## Public metadata provenance

The four [registry projections](../fixtures/registry-projections/) were reduced
from HTTPS GET responses retrieved on 2026-12-29. These are historical
version windows selected to exercise specific decisions. They do not
represent complete registry histories or current recommendations.

- [npm is-odd](https://registry.npmjs.org/is-odd) supplies the package and version fields for 2.0.0, 3.0.0 and 3.0.1 in `npm.json`. The expected move is 3.0.0 to 3.0.1.
- [npm left-pad](https://registry.npmjs.org/left-pad) supplies 1.2.0 and 1.3.0 in `deprecated.json`. Both rows have a deprecation message. The fixture replaces each message with the literal string `redacted`. Raw inspection keeps both versions. The automatic public plan excludes both.
- [crates.io smallvec](https://crates.io/api/v1/crates/smallvec) supplies the crate identity, version numbers and yank flags in `crate.json`. Version 1.13.0 is yanked. The expected move in this window is 1.11.2 to 1.12.0.
- [RubyGems rake](https://rubygems.org/api/v1/versions/rake.json) supplies the version number, prerelease flag and platform in `rubygems.json`. The raw reader retains 13.0.0.pre.1. The default planner skips that non-SemVer string and selects 12.3.3 from 12.3.2. This example does not establish native RubyGems version ordering or platform resolution.

Package identities in the fixtures use example names. The RubyGems
response lacks an explicit gem name, so a trusted endpoint must bind it.
No source code, author information, release descriptions or distribution
URLs are needed. The tests in `tests/registry_projections.rs` use these
local files only and compare the grouped edits and clean second plan
against fixed expectations. Separate lookup tests exercise the automatic
npm policy, including a synthetic mixed-status response.

## Reviewed action commit substitution

`providers::digest::apply` is a library-only operation for an independently
approved commit change. Its [tests](../tests/github_digest.rs) cover repeated
references, exact subdirectories, nested shell literals and stale input.
The supervisor binds one direct workflow file and its SHA-256 source digest,
a full action reference without the revision, the old and new lowercase
40-digit Git object IDs and the expected count of matching references.
The input is bounded to 16 MiB and 1 to 1,024 occurrences. Every recognized
reference to that exact action must agree on the old commit.

The function returns a private candidate string only. It performs no
lookup, checkout, execution or publication. Pinned commits remain outside
ordinary extraction, automatic planning and lookup grants. The source
digest only checks byte identity. The supervisor must verify both Git
objects against the intended repository, approve the target revision,
check the complete diff and review any version annotations. Comments are
preserved exactly and may become stale. The reader covers the block forms
documented above, so independently review unsupported YAML forms as well.

When the reviewed change includes a tag, use
`providers::digest::apply_annotated` with both exact labels. Every targeted
reference must end with a standalone comment such as `# v4` or `# v4.2.1`.
The exact prefixes `# @`, `# pin @`, `# tag=` and `# renovate: tag=`
are also accepted before the approved tag. Extra prose, missing labels,
unrecognized prefixes and conflicting comments stop the edit. The new
numeric tag must advance with the same component count. Existing quote
style, spacing and line endings are preserved. The supervisor must verify
the correspondence of each tag to its approved commit before use.

The same annotation parser guards `review-digest`, which requires a
three-component tag and only returns a policy decision. The
[digest comparison](../scripts/digest_oracle.py) isolates eight action
lines from the hash-checked upstream `workflow_2.yml` and `workflow_4.yml`.
It checks the exact current commit and label with the reference manager
before evaluating synthetic metadata and release age. Each line has its
own approval. A workflow mixing tags for the same action would require
separate review and remains outside the single-approval path.

## Reviewed Batect wrapper pair

`providers::batect::apply` handles one narrow case outside the automatic
manager matrix. The [pinned upstream artifact handler](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/manager/batect-wrapper/artifacts.ts)
replaces both wrapper files from a release. Renovo accepts the pair only
when changing the version and JAR checksum literals reproduces both complete
reviewed release files. The declaration layout follows the official
[Batect Java sample](https://github.com/batect/batect-sample-java) at wrapper
version 0.85.0. The [test fixtures](../tests/batect.rs) contain synthetic
declarations and synthetic hashes, with no executable downloads.

The supervisor must independently verify the old and new stable versions
and SHA-256 hashes for each Unix wrapper, Windows wrapper and release JAR.
It must supply those approvals separately from the repository. The verifier
checks the approved relative path ending in `batect`, both original files
and the new JAR bytes. It requires an advancing version and matching new
hashes for both files, including their line endings. The maximum input sizes
are 512 KiB per wrapper and 256 MiB for the JAR. Different wrapper logic or
changed layout requires separate review. This library function returns
both strings together and performs no fetch, script evaluation, permission
change or filesystem write. Caller authentication, file modes, path
resolution and paired publication remain supervisor responsibilities.

## Hermit link inventory and approved transitions

The [upstream Hermit manager](https://github.com/renovatebot/renovate/tree/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/manager/hermit)
discovers hidden package markers beside each `bin/hermit` launcher. Upstream
invokes Hermit to install a release and collects the resulting directory
changes. The launcher itself is excluded from the generated commit.
[Hermit's environment implementation](https://github.com/cashapp/hermit/blob/master/env.go)
uses a command symlink targeting a hidden package marker, which in turn
links to `hermit`. Hermit may fetch and unpack a missing package on use.

Renovo's `providers::hermit::inventory` consumes a complete directory
snapshot from the trusted supervisor. It groups literal symlink targets
without opening them. Supply the launcher as a regular file and pass each
nested environment separately. Regular files have no target. The supported
snapshot contains at most 4,096 entries with ASCII basenames up to 255
bytes. Version and channel names are reported, including `@stable`.
Unresolved links, duplicate package names and conflicting case variants
are held.

The [transition tests](../tests/hermit.rs) cover exact old and new targets.
`providers::hermit::plan` accepts only an independently approved, advancing
stable SemVer pin for a single package with an unchanged sorted set of
command names. It proposes a new marker pointing to `hermit`, retargets
each command and removes the prior marker. It never runs a command, fetches
a release, reads credentials or changes the filesystem. This plan cannot
establish package availability or the safety of the launcher. The supervisor
must verify the release, launcher, package sources and exported commands,
check every precondition against a complete immutable tree and publish the
whole transition atomically as symbolic links. Channels, renames and
changes in the command set require separate handling.

## Independently reviewed Copier snapshots

The [pinned Copier manager](https://github.com/renovatebot/renovate/tree/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/manager/copier)
uses one answers file to select the template and revision. Upstream can
run Copier and collect additions, removals, renames and modifications.
Renovo provides a [bounded verifier](../tests/copier.rs) for previously
generated and independently reviewed outputs. It never invokes Copier,
loads templates, evaluates YAML or supplies credentials.

1. A trusted supervisor captures two complete file lists rooted at the
   directory containing a single `.copier-answers[.label].yml` or `.yaml`.
   Use repository-relative paths in strictly increasing byte order.
2. Independently review both snapshots and the exact template source,
   old tag and target tag. Compute `providers::copier::fingerprint` for
   each reviewed list and keep these approvals separate from the generator.
   SHA-256 covers a format identifier, the answers path and every file's
   path, mode and content. Strings use 64-bit big-endian byte lengths and
   modes use 32-bit big-endian Git values.
3. Pass the actual inputs and trusted approval to `providers::copier::verify`.
   Both digests must match. Only a forward stable SemVer tag change is
   permitted in the answers file. The `v` prefix must stay consistent.
   The exact GitHub HTTPS source, including an optional `git+` prefix,
   and every other answer byte must stay unchanged.

Each input is limited to 2,048 UTF-8 regular files with Git mode `100644`
and 16 MiB total content. The answers file is limited to 64 KiB, with
simple unquoted top-level fields. Nested YAML, links, executable files,
conflict markers, reject files and ambiguous path sets are held. This
checks supplied bytes only. The supervisor remains responsible for source
authenticity, snapshot completeness, isolation of any generator, conflict
review and atomic publication. No automatic lookup or edit route is added.


### Bundler requirements

The literal Gemfile reader accepts numeric pessimistic requirements with
one to three components and simple three-component lower bounds. It keeps
the existing operator, whitespace, quotes and trailing comment. It skips
declarations without a version, multiple constraints, option-bearing lines
and dynamic Ruby expressions. An empty warnings list does not mean the
reader covered every declaration. Compare the inventory with the manifest
before trusting a scan. These rules do not extend lockfile validation.

The default and `rangeStrategy: "replace"` preserve compatible ranges.
For example, `~> 3.11` can use `3.12.1` unchanged. Selecting `4.7.3`
changes it to `~> 4.0`. A plain `>= 1.2.3` already allows higher stable
versions. With `rangeStrategy: "bump"`, selecting `1.4.7` raises that
lower bound to `>= 1.4.7`. A short pessimistic bump that would require
adding a second comparator fails before editing. The provider matrix
opts into bump for Bundler to test exact three-component text replacement.

The [range tests](../tests/ruby_ranges.rs) use synthetic examples checked
against the [pinned Renovate Ruby implementation](https://github.com/renovatebot/renovate/blob/f9ee0f07010bbb1d12c10a3119d24c4d916ff114/lib/modules/versioning/ruby/index.ts).
The checked subset covers stable canonical numeric candidates, excluding
native RubyGems prerelease ordering, platforms and four-component releases.

## Four-platform Homebrew approvals

The opt-in `lockfile::homebrew::platforms` reader handles a restricted formula
with a GitHub homepage, stable numeric version and four literal GitHub release
archive URLs. Each URL must identify the same owner, repository, version and
formula name. The two operating-system blocks must appear in macOS then Linux
order, each with an ARM branch followed by an AMD64 alternative. The filename
format is `NAME_VERSION_OS_ARCH.tar.gz`. Arbitrary Ruby, computed URLs,
additional targets and unrecognized directives are unsupported. The grammar
allows a simple binary install and tightly restricted optional caveats and
version test. The reader never interprets or executes these sections.

Ordinary extraction and planning do not authorize this operation. The
[private transaction](lockfile.md#four-platform-homebrew-formula-transactions)
requires four independently approved old and new URL and SHA-256 pairs.
It checks the four ordered, distinct replacement digests against compressed
bytes, with a basic gzip header check. It does not unpack archives, validate
the contained binaries or verify publisher identity. Both the source and
result must fit within 16 KiB. The [synthetic tests](../tests/homebrew_platforms.rs)
cover swapped artifacts, stale revisions, source mismatches and local branch
replay. The separate historical replay compares manifest text only.

## Optional workflow annotations

A [custom regex manager](planner.md#custom-regex-managers) can declare optional
`packageName`, `versioning`, `extractVersion` and `registryUrl` captures in
one expression. When a group does not participate in a match, it contributes
no instruction. A captured package name must agree with the dependency name
if both exist. This also covers `lookupName` text mapped by the expression to
the `packageName` capture. The only supported captured versioning is `semver`.

A participating `registryUrl` or `extractVersion` group, even when empty, fails
the entire file during extraction and again on edit. No such value is used as
a request destination or evaluated as another regex. Only text matched by the
configured expression is inspected. Unmatched comments do not create dependencies.
[Tests](../tests/custom_manager.rs) cover partial matches across multiple
annotations, exact edits and replanning.

An offline check using just the staged pi-speed-mode custom manager and its
pinned CI workflow found zero matching annotations. Additional in-memory
annotations exercised three accepted forms and four rejections. This checks
the manager independently of the repository's broader policy and presets.

Run `python3 -B scripts/public_custom.py SNAPSHOTS --binary target/release/renovo`
with the [public replay layout](public-replay.md). The script verifies the
workflow and JSON5 SHA-256 values before using `migrate` to read the manager
array. It checks exact patches and empty follow-up plans with supplied
releases, then checks that each rejected match prevents partial extraction.
No public checkout, project code execution or registry access is required.

Run `python3 -B scripts/public_manager_oracle.py RENOVATE_ROOT SNAPSHOTS --binary target/release/renovo`
with the [pinned reference](planner.md) prepared locally to compare extraction
and edits. The probe parses the original JSON5 separately in each implementation.
It checks the unmodified workflow for matches, then applies Renovate's regex
extractor and `doAutoReplace` to six synthetic workflows in a disposable directory.
The comparison found eight dependency occurrences and six byte-identical patches,
including repeated references in separate jobs, quote variants, CRLF and unrelated
version comments. Each resulting Renovo plan was empty. The probe supplies the
target release and selects the file explicitly. It does not test registry lookup,
file discovery, preset resolution or project execution.

The same comparison separately checks four intentional differences. Pinned
Renovate extracts a registry URL as a normalized `registryUrls` array, keeps
`extractVersion=custom` and `versioning=pep440` as instructions, and preserves
a distinct lookup name for `packageName=different`. Renovo cannot represent
those instructions in its offline dependency identity. It holds the entire
input to avoid resolving a different package, origin or version. The probe
tests each field alone, before a valid annotation and after one. All 12
inputs must fail `extract`, `plan` and `patch` with a fixed diagnostic and
empty stdout. The reported `different` count covers the seven shared cases
only. `held_inputs` counts these separate refusal checks.

## Custom Docker tags

To capture complete Docker tags in text, set both templates explicitly.

```json
{
  "customManagers": [{
    "customType": "regex",
    "managerFilePatterns": ["*.env"],
    "datasourceTemplate": "docker",
    "versioningTemplate": "docker",
    "matchStrings": ["IMAGE=(?<depName>[a-z/]+):(?<currentValue>[a-zA-Z0-9._-]+)"]
  }]
}
```

For `IMAGE=org/base:v1.2-slim`, supply releases under `docker:org/base`.
The manager stays `custom.regex`. The template selects Docker ordering
before package rules. Exact spelling, precision and flavor checks also
apply when the publisher independently reconstructs the patch. The
[custom Docker tests](../tests/custom_docker.rs) exercise both planning
entry points, byte offsets, rejected partial captures and routing conflicts.
The Docker replay compares five inputs with each pinned custom manager
and the Docker versioning API. Two reverse the order of `1.3` and `v1.03`
through all three registry page shapes to check the observed winner.

Use lowercase repository paths up to 255 bytes. A leading hostname can
include a decimal port from 1 to 65535 without leading zeroes. Capture the
whole name, for example `registry.example:5000/team/base`, and use the
literal catalog key `docker:registry.example:5000/team/base`. Catalogs
without the port or with another port cannot supply its replacements.
A tag capture cannot stop before a digest or inside a larger tag. Captured
datasources and versioning are disabled for this template. The dependency
record contains no manager-instance ID, so other custom managers of the
same type must select either the same Docker templates or a fixed
non-Docker datasource. The template adds no network permissions.

The same two literal templates work with structural JSONata projections
and direct dependency records. For example, use
`images.{"depName":image,"currentValue":tag}` on
`{"images":[{"image":"org/base","tag":"v1.2-slim"}]}`. Only the selected
unescaped tag is editable. A second JSON key with the same text is
untouched. The manager stays `custom.jsonata`. Docker defaults for this
manager and `custom.regex` apply independently.

## Cross-manager grouping replay

Run `python3 -B scripts/public_grouping.py SNAPSHOTS --binary target/release/renovo`
using the same pinned snapshots. This experiment overlays the root manifests
from pi-speed-mode (npm), lunox (Cargo), gtok (Go) and sentry-ruby-issue-repro
(Bundler) into one synthetic repository in memory. It checks each file hash
and supplies synthetic releases. It does not merge live repositories, load
their policies, update locks or publish a branch.

Of 23 dependencies, 19 receive proposals. With a common group name, default
major separation keeps five Bundler changes apart from the other fourteen.
Explicit `separateMajorMinor: false` joins both sets without changing targets.
The joined group retains four jobs and four changed files. The script removes
one release page per manager in turn and requires every incomplete plan to
withhold the patch. With all pages present, re-extraction must match every
planned version and the second plan must be empty. The
[synthetic publisher test](../tests/public_grouping.rs) also rejects each
missing file, stale inputs and an npm edit missing one of two changes.

## Historical npm manifest groups

[PR 4](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/4) and
[PR 5](https://github.com/mkusaka/eslint-plugin-with-tsc-error/pull/5) provide
two consecutive `package.json` transitions. For each [pinned case](../fixtures/public-history-npm.json)
place the first parent's manifest at `CASE-before/package.json` and the merge
commit's manifest at `CASE-after/package.json` beneath the snapshot directory.
Use the case names `eslint-pr4` and `eslint-pr5`, preserving the original bytes.
Run `python3 -B scripts/public_history_npm.py SNAPSHOTS --binary target/release/renovo`.

The replay checks four SHA-256 values, including the shared intermediate state.
It reads the 14 direct and development caret declarations independently of
Renovo, supplies only the old and new version floors, and applies an explicit
`bump` strategy with one non-major group. Seven and five edits respectively
reproduce the two resulting manifests byte for byte. All three wildcard peers
stay untouched and replanning produces no changes. This experiment does not
recover the original policy or historical registry data. It excludes the Yarn
lockfile and the Node version change from PR 4.

## GitHub action manifests

Root `action.yml` and `action.yaml` files and those under `.github/actions/` accept a narrow block layout with two-space indentation. The [manifest reader](../src/providers/actions_manifest.rs) handles literal `runs.using: composite` with `runs.steps[].uses` and `runs.using: docker` with a literal `runs.image: docker://…`. A step may name a repository subpath or a Docker image. Repeated references at the same tag are edited together. The existing `github-actions` manager uses `github-tags` and `docker` catalogs. Repository subpaths stay in the output. No new lookup grant is created.

The [tests](../tests/actions_manifest.rs) cover grouped edits, scripts, nested inputs, local actions, stale versions and conflicting runtimes. Unknown top-level fields, multiple documents and unsupported layouts can reject the file. This reader does not interpret JavaScript actions, shell commands, local Dockerfiles, expressions or parallel substeps. SHA approvals remain limited to workflow files.

Run `python3 -B scripts/actions_manifest_oracle.py REFERENCE --binary BINARY` with the prepared pinned reference. Five synthetic cases compare extracted identities and exact replacement bytes against the upstream extractor and templates. One updates a reusable workflow alongside two annotated SHA references to subpaths of the same repository. The digest pair models the public CodeQL history. Both pins must stay byte-identical during the tag edit. All five cases re-extract and replan without contacting registries.

The same command compares [four complete upstream workflows](../scripts/actions_fixture_oracle.py).
It checks each fixture hash before probing. The reviewed inventory tracks
role, datasource, name, version, digest length and skip reason for each
occurrence. An upstream change to a skip reason or duplicate count requires
review even if the file still yields the same editable tags.

| Fixture | Upstream rows | Required Renovo result |
| --- | ---: | --- |
| workflow_1 | 14 | Three distinct image pins, including one repeated container |
| workflow_2 | 11 | Three numeric action tags alongside branches and commits |
| workflow_3 | 7 | Hold conflicting checkout tags. Removing either one must restore the three remaining dependencies |
| workflow_4 | 21 | No editable tags from annotated commits, short SHAs or malformed references |

The two supported full files use catalogs containing only the current
tags. The comparison requires an empty plan for them and the all-held
fourth file. The mixed third file must reject both extraction and planning
without emitting a partial result.

## Offline runtime inputs in setup actions

The [runtime reader](../src/providers/actions_inputs.rs) connects these exact workflow steps to independent release catalogs. The manager remains `github-actions`.

| Action | Direct input under `with` | Offline release key |
| --- | --- | --- |
| `actions/setup-node` | `node-version` | `github-releases:actions/node-versions` |
| `actions/setup-go` | `go-version` | `github-releases:actions/go-versions` |
| `actions/setup-python` | `python-version` | `github-releases:actions/python-versions` |

Workflow tags may also use the exact `https://github.com/` prefix.
The [URL tests](../tests/actions_url.rs) exercise an action and runtime
update together. The prefix stays in the source. Both catalog selection
and rule matching use the bare repository name, while Renovate retains
the URL in its display name. The reader accepts no alternate hosts, ports
or URL-based SHA bindings. No URL from the workflow becomes a request.

The same block structure and numeric input restrictions as the pnpm reader apply. A setup action may use a numeric tag or a full lowercase commit ID. A runtime release must be a decimal triple, optionally followed by a dash and a decimal build number. An approved `1.24.3-7` release changes `go-version: '1.23'` to `go-version: '1.24'`. Build numbers are omitted from the manifest. Minimum release age uses the exact original tag as its timestamp key. Two releases on the same requested line cannot cause a partial line to expand into a full version.

Supply preapproved release catalogs. Code names, version files, matrices, multiline lists and range expressions are outside this reader. Matching uses the complete catalog package name such as `actions/node-versions`. Live lookup grants for these manager and datasource pairs remain denied. To update only action tags without a runtime catalog, use a disabling rule with `matchManagers: ["github-actions"]`, `matchDatasources: ["github-releases"]` and `enabled: false`.

The [runtime tests](../tests/actions_runtime.rs) use synthetic releases against the repository's pinned reference workflow and confirm that only the numeric input changes. The [pinned comparison](../scripts/actions_runtime_oracle.py) checks extraction, build suffix removal and the upstream Node or npm replace strategy for six synthetic cases and the pinned setup-node URL example, with byte-exact edits and idempotent replans for the five advancing inputs.

### Node.js LTS selection with a supplied clock

For `github-releases:actions/node-versions`, a trusted snapshot `time.now` enables the pinned Node.js schedule when the effective `ignoreUnstable` policy is true (the default). A different major becomes eligible strictly after its scheduled LTS start at 00:00 UTC. At Unix second `1761609600`, Node 24 remains ineligible. At `1761609601`, a supplied Node 24 release can advance a Node 22 input. A trailing numeric build suffix is removed before comparison. The scheduler's configured display timezone has no effect on this UTC boundary.

The [bounded schedule](../src/providers/actions_inputs.rs) includes the 13 LTS starts from the pinned upstream data through major 27. Unknown majors and lines with no LTS date are ineligible for a cross-major change. A current non-LTS or unknown major can still receive updates within that line. The calculation does not infer end-of-life or a specific release's support status. Pre-filter the catalog for any stricter support requirements.

When `time.now` is absent the planner has no wall clock. It trusts the supplied catalog as already filtered. Explicit `ignoreUnstable: false` permits cross-major changes without the LTS check. Both cases retain the numeric runtime tag grammar and release-age checks. The action's Git tag, other setup actions and unrelated Node.js managers are unaffected.

The [schedule comparison](../scripts/actions_lts_oracle.py) checks the imported JSON against the verified pinned archive, freezes the upstream clock and compares Renovate's `filterVersions` with CLI planning. The 56 controls cover one second before, exactly at and one second after every LTS start, all non-LTS majors from 4 through 27, unknown lines and policy overrides. Re-run the comparison when refreshing the reference or changing the [runtime policy tests](../tests/actions_lts.rs).

## Offline pnpm action inputs

A direct `pnpm/action-setup` workflow step can have two dependencies. Its action tag uses `github-tags:pnpm/action-setup`. The literal `with.version` that follows uses `npm:pnpm`. Both belong to `github-actions`. Recognized numeric tags and lowercase full commit IDs identify this action. A SHA stays untouched. The scanner requires a block-style step with two additional spaces for the input keys. It accepts decimal majors, quoted major.minor labels and numeric triples. Unquoted two-part values can lose trailing digits in YAML and are excluded. It skips expressions, ranges, other repositories, subpaths and composite manifest inputs.

Supply stable three-component releases for the tool. A full release such as `10.2.7` advances `9` to `10` and `'9.1'` to `'10.2'`. A release already on the selected line cannot trigger a no-op update. The [pinned replay](../scripts/actions_pnpm_oracle.py) compares the upstream extractor and npm replace strategy on synthetic inputs. The generic workflow editor preserves the original quotes and comments.

The [grant tests](../tests/actions_pnpm.rs) keep the `github-actions` and `npm` lookup combination denied, even for public reads. This feature consumes only operator-supplied offline catalogs. To update the action tag without a tool catalog, disable that input explicitly. Unresolved enabled inputs retain the general incomplete-lookup hold.

```json
{
  "packageRules": [
    {"matchManagers": ["github-actions"], "matchDatasources": ["github-tags"], "versioning": "loose"},
    {"matchManagers": ["github-actions"], "matchDatasources": ["npm"], "enabled": false}
  ]
}
```

## Job containers and service images

Both `container: node:16-bullseye` and a nested container `image` are eligible. A service accepts an `image` mapping or a direct scalar such as `db: postgres:10`. The shorthand requires a plain ASCII service ID starting with a letter or underscore. The Docker catalog key comes from the image, independent of the service ID. The [service tests](../tests/actions_services.rs) exercise mixed shorthand and mapping references, repeated images across jobs and steps, rejected partial updates, and denied cross-manager grants. Duplicate plain service IDs within a job and conflicting eligible versions of one image reject the workflow. Block scalars cannot supply nested image properties.

Run `python3 -B scripts/actions_services_oracle.py REFERENCE --binary BINARY` to read the two container jobs from the verified upstream workflow fixture. Compare four Docker occurrences and their rendered replacements against pinned Renovate. Renovo must produce one group with three image updates, retain both `ubuntu-latest` runners and replan to zero updates. The release catalog is synthetic.

## Docker images in GitHub Actions steps

The block-style step reader accepts a literal such as `- uses: "docker://busybox:1.37.0-glibc"` or a separate `uses` field after a step name. Plain and single-quoted scalars also work. Use `versioning: "docker"` for short tags. A tag edit keeps the image path, precision, flavor, quoting, comments and line endings. Repeated matching tags in steps, job containers and services form one dependency. Mixed supported tags for the same image reject the workflow.

The manager stays `github-actions` and the datasource is `docker`. The [scope tests](../tests/actions_docker.rs) check that neither a Dockerfile grant nor a GitHub tag grant can be substituted, even when an action repository and image have identical names. The publisher holds a group containing two updates for the same manager, file and package name, even across datasources. Each update can be applied independently. Job-level reusable workflow references keep their own GitHub tag catalog. Expressions, untagged images, opaque labels, digest pins and multiline script content are outside this editor.

Run `python3 -B scripts/actions_docker_oracle.py REFERENCE --binary BINARY` with the prepared pinned Renovate source. Three isolated image references come from its verified workflow fixtures and two are synthetic. Compare three supported tag edits against the reference extractor and replacement template, then check re-extraction and replanning. The other two references have upstream metadata only. Renovo leaves the untagged and digest-pinned references untouched. The replay reads no registry and assumes no Actions lockfile.

## Literal Compose images

Use `compose` or `docker-compose` with a `.yml` or `.yaml` extension.
Optional alphanumeric labels may follow dots, underscores or dashes,
as in `docker-compose.override.yml` and `compose.prod.yaml`. GitHub
workflow paths retain their Actions manager. The separate digest review
command still uses its four canonical file names.

The reader recognizes block-style `services` with or without a version
field. For Compose V1 it requires a root of plain service mappings.
Reserved modern sections and extension keys suppress the V1 fallback.
Only a service's own `image:` field contributes a version. A `build`
property before or after it, a merge key or a repeated image field
excludes that service. Nonliteral property names also hold the service
because escaped and explicit YAML keys can hide a local build.
Duplicate service names, repeated service maps and multiple documents
hold the file.
The [Compose tests](../tests/docker_compose.rs) cover local builds,
script bodies, nested environment keys, digest pins, quotes and CRLF.

A whole-image default such as `${REDIS_IMAGE:-redis:5.0.0}` can be
unquoted or double-quoted. Only the tag inside the fallback changes.
Renovo reads no environment variables. Single-quoted expressions, nested
variables, partial tags, escaped dollars, invalid variable names and
digest-pinned fallbacks stay untouched. The pinned upstream
`docker-compose.3-default-val.yml` fixture supplies the digest control.
Two derived examples omit the digest and exercise both quoting forms.

One [strict fragment reader](../src/providers/text/compose_anchor.rs)
handles one top-level `x-` anchor with an image, one setting, or both.
Supported settings are a plain command with a restricted character set
or a restart policy of `always`, `unless-stopped` or `on-failure`.
At least one service must merge the anchor. When it contains only a
setting, services must specify their own images. The merge may appear
immediately before or after the image. When the anchor contains an
image, a service may merge it or declare a separate image. Only simple
environment lists may follow either declaration. The reader checks the
entire document before editing each physical declaration once. Another
alias, an override, a local build, a digest or an unrelated section holds
the file. This applies only to the block
layout with two-space indentation used by the pinned fragment example.

Run `python3 -B scripts/docker_compose_oracle.py REFERENCE --binary target/release/renovo`
against the prepared pinned source. Three hash-checked Renovate fixtures
cover V1, V3 and V3 without a version field. In each, the replay compares
the Node and PostgreSQL declarations, supplies two target tags, reconstructs
the whole file and requires an empty second plan. The other six reference
rows per file contain variables, opaque labels or untagged images. They
remain byte-identical. The replay compares all six upstream names, tags,
datasources and replacement strings including absent fields. Four controls
exercise local build order and escaped or explicit keys.
A variant of the versionless fixture repeats the Node tag in two registry
services and one local build. A single Node update edits both registry
services and leaves the build output name unchanged.
The hash-checked upstream extractor test provides two image-free extension
examples, a `!reset` example, a template and a fragment shared between
two services. The replay derives settings-only command and restart
anchors and a shared image with a restart policy. The original fragment
confirms one Debian declaration for two consumers. Two derived
cases add a direct service with a different image and then the same
image. The pinned extractor visits direct services before extensions.
The mixed case checks PostgreSQL then Debian upstream and Debian then
PostgreSQL in source order locally. A repeated tag edits both source declarations while preserving the
merge keys. This replay supplies a numeric target using explicit Docker
ordering, independent of the upstream Debian version selector.
This replay never starts Compose or connects to a registry.

## Dockerfile external image options

On the first line only, a frontend directive such as
`# syntax=docker/dockerfile:1.1.7` supplies an independent image with
dependency type `syntax`. It can be updated without a `FROM` instruction
and never changes the choice of final stage. A frontend and stage sharing
the same registry image are held to avoid combining two roles. Digest
pins, variables, trailing arguments and later comments stay untouched.

The Dockerfile reader accepts a literal numeric tag on a single leading
`COPY --from=IMAGE:TAG` or `RUN --mount=type=bind,from=IMAGE:TAG,target=...`
after the first stage. A registry port may be present. The editor changes
only the option's tag bytes, even when the same digits also occur in a
path, a shell command or another option. Identical image pins across
instructions share one edit. Conflicting tags for one image reject the
file.

A single leading `RUN --mount=type=cache,target=/root/.npm npm ci` has
no image source and does not affect stage roles. The cache-only form
requires a command, exactly these two fields in order and an absolute
target with literal ASCII path components. Additional flags, variables,
duplicate fields and dot segments remain outside this form.

Stage aliases and numeric copy indices are local. The reader ignores
command text after the leading options. Quoting, duplicate source flags,
digest combinations and variable substitution are outside this subset.
The [external image tests](../tests/dockerfile_external.rs) cover exact
reconstruction, isolated edits and an empty second plan. The pinned
Dockerfile comparison checks `syntax`, `stage` and `final` rules in
instruction order. Nine inputs come from the pinned Renovate Dockerfile
extractor tests and cover frontend placement, a Skaffold registry copy,
a named stage, a numeric stage, a UTF-8 byte order mark, a quoted argument
and a continued stage declaration. The full matrix has 20 supported
layouts and one ambiguous identity.

A backslash after `FROM` or the platform selector may precede a complete
image operand. A backslash after `ARG` may precede a literal assignment.
The operand or assignment must occur within the next eight physical lines.
Only comments and backslash-only lines may intervene. The reader preserves
the original offsets, comments, indentation, line endings and optional alias.
A leading escape directive may select a backslash or backtick, either
on the first line or immediately after a syntax directive. The reader
holds backtick continuations if another command would need unfolding.
It never unfolds shell commands or arbitrary instructions.

## Dockerfile tag arguments

Renovo can edit a literal default before the first stage when every use of
that argument supplies the complete tag of the same image. For example,

```dockerfile
ARG NODE_TAG=20-alpine
FROM --platform=$BUILDPLATFORM node:${NODE_TAG} AS build
FROM node:$NODE_TAG AS test
```

With explicit Docker versioning and a release of `22-alpine`, one update
changes only the `ARG` value. Renovo preserves the references and leaves
any build-time overrides to the caller. It never evaluates the Dockerfile.

The [reader](../src/providers/dockerfile.rs) considers up to 64 bare,
single-quoted or double-quoted defaults with ASCII identifier names of
at most 128 bytes. Recognized names are case-insensitive, but each use
must preserve the exact case of its declaration. Tag-only names are
`TAG`, `VERSION`, `VARIANT`, `*_TAG` and `*_VERSION`. The names `BASE`,
`IMAGE`, `*_IMAGE`, `VERSION` and `*_VERSION` may instead bind
a complete tagged image such as `ARG BASE_IMAGE=registry.example:5000/team/app:1.2`
followed by `FROM ${BASE_IMAGE}`. A default such as
`ARG BASE=${BASE:-nginx:1.19}` may use a bare or double-quoted complete
image when both identifiers match exactly. References to a different
argument and defaults for a partial tag are held. The repository and port stay fixed.
Only the tag can change. An untagged image, a partial tag like `${TAG}-slim`, and a
stage-local declaration alone produce no editable argument. For a recognized
binding, any additional matching identifier outside comments or a line
continuation outside a supported `FROM` or `ARG` prevents an edit. This conservative check
can hold an unrelated occurrence of the same word. Multiple images sharing
one argument and conflicting stage values are also held. The
[tests](../tests/dockerfile_args.rs) check source order, stale references,
duplicate declarations, bounds and exact reconstruction.

Run `python3 -B scripts/dockerfile_oracle.py REFERENCE --binary target/release/renovo`
against the pinned reference tree. The script compares the reference
Dockerfile extractor and rendered replacement templates with native
extraction, patching and replanning for twenty-four files with twenty-five image
references. In the bare `IMAGE_VERSION` fallback the pinned template
ends with three braces. The reference check requires its exact raw template
and Handlebars parse error. It verifies the native edit separately. Every
other template must render the expected replacement. The four hash-checked
upstream Dockerfile fixtures exercise
three edits, a Puppeteer tag, an Alpine tag in a multiline argument
and a frontend syntax tag. Five digest references stay unchanged. The fourth fixture retains its
Alpine argument because other commands also use backtick continuations. Untagged images and local stages are never edit targets. It checks two deliberate holds where the reference extractor
returns dependencies for a shared argument or an additional script use.
This comparison does not run a builder or test upstream publication.

## Calendar-tagged container images

Use an explicit package rule for an image whose unprefixed tags are calendar
months. `docker-calendar` is a Renovo extension. It requires a Docker datasource.

```json
{
  "packageRules": [{
    "matchDatasources": ["docker"],
    "matchPackageNames": ["cimg/base"],
    "versioning": "docker-calendar"
  }]
}
```

The planner selects observed `YYYY.MM` strings only, with a four-digit year
starting at 1000 and month 01 through 12. A year change is major and a month
change within a year is minor. Internally versions compare as year, month and
zero patch. Timestamps use the exact tag key. An observed `2025.2` cannot
supply `2025.02`. Suffixes, prefixes and digest combinations are outside this
mode. Extraction sees padded pins even without a rule. The default mode
reports unsupported short versions. Ordinary Docker versioning treats every
month as a number, so use the explicit calendar rule to enforce valid dates.

The pinned Renovate versioning API registers `docker` and has no
`docker-calendar` alias. Use `"versioning": "docker"` to reproduce its
numeric comparison on these inputs. To reproduce the raw ordering probe
including prereleases, also set `"ignoreUnstable": false`. The ordinary
prerelease filter remains enabled by default. One repository can use
Docker ordering globally and opt a single image into the strict rule
above. The [mixed policy test](../tests/docker_calendar.rs) updates both
images in one file and checks that the rewritten pins produce no work.

For a shared configuration, these two rules apply the same month restrictions
using standard Docker versioning. The first rule filters candidate tags. The
second leaves existing non-calendar pins alone, even when the registry offers
a newer valid month.

```json
{
  "packageRules": [
    {
      "matchDatasources": ["docker"],
      "matchPackageNames": ["cimg/base"],
      "versioning": "docker",
      "allowedVersions": "/^[1-9][0-9]{3}[.](0[1-9]|1[0-2])$/"
    },
    {
      "matchDatasources": ["docker"],
      "matchPackageNames": ["cimg/base"],
      "matchCurrentVersion": "!/^[1-9][0-9]{3}[.](0[1-9]|1[0-2])$/",
      "enabled": false
    }
  ]
}
```

The Docker replay checks candidate filtering on all eleven calendar pages
and the current-tag predicate on the valid pins and six excluded spellings.
These policy checks are separate from the raw versioning counts. They do not
remove the six differences against the unfiltered Docker comparator.

To reproduce [three historical Circli transitions](../fixtures/public-docker-history.json),
stage `.circleci/config.yml` from each listed revision of `mkusaka/circli`
under `CASE-after`, and the file from its first parent under `CASE-before`.
Use `python3 -B scripts/public_docker_history.py SNAPSHOTS --binary target/release/renovo`.
The script verifies hashes, supplies only the observed pair of tags, compares
the CLI with its provider subprocess, checks the entire resulting file and
expects no further updates in both `docker` and `docker-calendar` modes. PRs 75, 77 and 212 reproduce 2022.08 to 2022.09,
2022.09 to 2022.10 and 2023.03 to 2025.02. No image is pulled or run.

### Docker differential replay

For an offline migration review, `renovo inspect-docker-order` reads
a JSON list of pairs. Each pair contains a current tag and an ordered
array of registry tags. The result gives the zero-based position of
each winning candidate or `null` when there is no greater compatible
tag. For example, these requests exercise a rounded tie and a flavor
constraint.

```json
[
  ["9007199254740992", ["9007199254740993"]],
  ["1.0-alpine", ["1.1", "1.2-alpine", "1.3-ALPINE"]]
]
```

The result is `[null, 1]`. The inspector models the upstream numeric
comparator, including positive binary64 rounding, last equal candidate
and numeric month ordering. It returns indices only. Do not use it
to approve an image, grant a request or construct a patch. Default
planning keeps exact numeric comparison, tag length and calendar checks.

Send literal ASCII tags using letters, digits, periods, underscores and
hyphens. Each must fit in 512 bytes for this comparison. A current tag
must have a numeric release, optionally prefixed with v or V. Unranked
candidates such as commit IDs do not participate. The bounded input
accepts 1 to 4,096 pages, up to 16,384 candidates each and 1 MiB total.
Malformed pages or escaped JSON strings reject the batch. This model
does not evaluate package rules, release age or registry authentication.

The order-only gate in the replay below checks 691 historical and
boundary decisions, 15 additional downgrade controls and 9,000 seeded
marker pages against the pinned
comparator. These use the same input pairs on both sides. The separate
native planning assertions still check every intentional difference.

Run `python3 -B scripts/docker_calendar_oracle.py REFERENCE --binary target/release/renovo`
against a provisioned, pinned Renovate reference tree containing
`renovate.tgz`. The script verifies the source archive and selected files,
then uses the same Docker compatibility and ordering probe as the numeric
tag checks. It runs the Renovo CLI on synthetic Dockerfiles containing the
tag pairs. The separate history script above checks the actual workflow bytes.

The 631 comparisons at revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
include all 11 date-shaped inputs in both modes. Ordinary Docker agrees in
617 of 620 cases, including the three Circli tag pairs. Calendar mode agrees
in five of 11 cases. The script sets `ignoreUnstable: false` to compare
ordering with the raw upstream versioning API. It checks each side against
fixed expectations, applies every selected edit and requires an empty replan.

| Cases | Inputs | Expected differences |
|---|---|---|
| 11 calendar | Historical dates, rollover and malformed months | Six `docker-calendar` differences from stricter date selection |
| 31 ordinary | Same date inputs, prefixes, numeric ordering, revision precedence and exact suffixes | None |
| 448 marker | Four precisions, two flavors, seven starting markers and eight candidate lists | None |
| 96 precision | Same precisions and flavors against 12 single candidates, including omitted components | None |
| 4 ties | Two pairs of equivalent spellings in both orders | None |
| 10 case | Mixed-case markers, digit order, stability and suffixes | None |
| 10 word | Arbitrary attached words, underscores and commit exclusions | None |
| 7 bounds | Tag lengths 128 and 129 bytes, maximum and overflowing unsigned integers, and three marker forms | One `docker-bounds` difference from the registry tag length limit |
| 6 longer sequences | Five, six and 64 components, exact precision, markers and padding | None |
| 8 wide revisions | Padding, stable markers, tag length, precision and list order beyond 64 bits | Two `docker-precision` differences from JavaScript number rounding |

The tie cases start at `1.2`. With candidates `v1.3` then `1.03`, both
implementations select `1.03`. Reversing the list selects `v1.3`. This
also applies to padding differences between `1.3` and `01.03`. These
ties preserve upstream release list order, including when different
spellings refer to different image digests. Callers must supply the
ordered list from the reviewed snapshot.

The credential broker and `releases-for-plan docker PACKAGE` use
`registry::planning_releases_for`. They retain the last position of a
repeated exact tag from a single Docker Registry `tags`, Docker Hub
`results` or Quay v1 `tags` page. For multiple pages, concatenate their outputs in the
reviewed page order. The ordinary `releases` and `releases-for` inventory
commands continue to sort unique names and cannot preserve those ties.
A page combining response shapes is rejected. A package
name, when present, must agree with the requested repository. The
supervisor still has to bind the registry URL and pagination.

Quay object rows require a string `name` and an explicit Boolean
`has_additional` on the page. This is stricter than the pinned Quay schema,
which defaults a missing flag to false. A malformed row rejects the full
page. The differential replay checks two Bitnami Redis pages with the
pinned Quay schema and exercises all three page formats on each tie.
The parser neither follows links nor authorizes another request.

The remaining bound is a 129-byte tag. Renovo keeps the 128-byte
registry limit. All numeric components share a borrowed substring.
Comparing significant digit counts and then the digits gives exact
ordering without allocating a big integer. If any of the first three
fields exceeds `u64::MAX`, Docker planning still supports exact update
types and tag regexes. SemVer constraints and multiple-major or
multiple-minor series skip these oversized candidates. Applying a SemVer
constraint to an oversized current tag fails. Digest review still requires
the first three fields to fit in unsigned 64-bit integers.

For example, the pinned implementation
maps revisions `18446744073709551616` and `18446744073709551617` to the same
JavaScript number. It misses the increment and can select the smaller
revision when both are candidates in descending order. Renovo selects
the greater revision in both cases. Leading zeroes still produce a tie.

**Decision on compatible numeric inputs.** For portable ordering, keep the
entire tag within 128 ASCII bytes, including the prefix and suffix, and
each component within 0 through 9007199254740991 (the largest safe
JavaScript integer). This avoids the byte, integer and rounding differences.
The `docker` strategy keeps exact integer ordering above that threshold where supported.
Converting to floating point could suppress a real update or let the
order of the response select a smaller integer. An oversized candidate
is skipped without discarding a valid alternative.

Two independent boundary checks supplement the 631-case baseline. They
exercise positions one through five, covering both the SemVer fields and
the numeric tail.

| Additional controls | Expected differences |
|---|---|
| 35 near 2^53 | 15 rounding differences, including reversed release order and padded spellings |
| 25 at parser limits | 10 overlong tags, with all five unsigned overflow cases now matching |

These checks require the pinned comparator and the native planner to
produce their respective expected results. They do not change the baseline
counts above.

#### Opt-in Docker rounding for migrations

For a Docker package rule that needs the pinned upstream numeric tie
behavior, set `versioning: "docker-rounded"`. This Renovo extension
compares valid tag components as binary64 and preserves the final
candidate on a tie. From `1.2.3.1`, the list
`["1.2.3.18446744073709551617", "1.2.3.18446744073709551616"]` therefore
selects the second tag. A replan from that tag suppresses the single-unit
increment that exact `docker` ordering would find.

The current tag must still advance in exact order as well as rounded order.
For instance, going from `9007199254740993.1` to `9007199254740992.2`
would lower the major component, even though the rounded majors tie and
the second field increases. The planner rejects that downgrade. Version
constraints, update kinds, precision, flavor and parser limits retain
their ordinary Docker rules. The mode rejects other datasources.
The replay tests 35 precision controls, eight wide revisions and 15
within-limit parser controls in this mode against the pinned winners,
independently of the exact runs.

A separate grouped replay exercises all 680 ordinary Docker cases with
`docker-rounded`. The pinned reader selects the same winner with and
without the registry length limit in 669 cases. In the other 11 its
unfiltered winner is 129 bytes long. The replay passes the full release
pages to Renovo and compares the plan to the pinned reader's selection
among tags up to 128 bytes long. It verifies all 441 edits and checks
that a second plan is empty. These results do not change the default
Docker compatibility counts.

Dockerfile, Docker Compose and GitHub Actions use the pinned Docker
reader's display names. It strips a leading `amd64/`, `arm64/` or
`library/` once each in that order. A valid explicit port on `quay.io`
is omitted from the display name. For example, `amd64/library/node`
has `depName` equal to `node` and `packageName` equal to
`amd64/library/node`. Use the shorter name for `matchDepNames` and
`ignoreDeps`. The literal repository stays in `matchPackageNames`,
release keys, source metadata, job scopes and edits. Other registries
retain their ports. Custom Docker managers retain their captured names.

The same replay compares four numeric updates in both GitHub Actions
and Docker Compose. It checks the pinned reader before and after each edit,
including three workflow positions for the same registry image. The Rust
tests cover the 128-byte boundary and reject a 129-byte release during
extraction, selection and direct editing.

Fifteen further controls check the interaction between two numeric
components. Start at `9007199254740993.1`. The pinned comparator treats
`9007199254740992.3` as a newer release because the first components round
to the same number. Both native strategies must hold when this is the only
candidate. If the page also contains `9007199254740993.2`, both strategies
must select that compatible increase in either page order. Each accepted
edit must converge on replan. The same three inputs run with the first
differing component in positions one through five. The replay requires
five holds and ten fallbacks per strategy and checks the pinned winner
independently with the read-only inspector.

#### Offline verification record

The local replay used the pinned Docker module at
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. The preparation step
checked the source archive and the integrity of its selected dependencies.
The native debug executable had SHA-256 prefix `00dc5db9ab0b`. Each side
was compared with its own expected winner or absence of an update.

| Run | Observed result |
|---|---|
| Pinned Docker comparator | All 691 expectations passed in one probe |
| Native baseline | All 631 passed, including exact edits and empty replans for selected updates |
| Native limits | All 35 precision and 25 parser controls passed |
| Native month policy | All 11 candidate pages and 6 non-calendar current pins passed |

In that earlier run, 653 of 691 winners agreed. Its ten baseline and 28
supplemental differences included four unsigned overflow cases that are
now supported by the numeric reader. On the eleven month pages, applying the documented expression
before the pinned numeric comparator also reproduced all eleven strict
winners. The unfiltered count still includes the six calendar differences.

The native baseline ran in sequential batches. Under compiler contention,
the driver retried timed-out cases from the last successful checkpoint
and raised its external subprocess timeout from 30 to 100 seconds for the
final 63 cases. The checked-in timeout is unchanged. This verifies
functional results only. It provides no latency measurement, online
registry evidence or full upstream release-filter and Quay schema run.

| Input | Pinned Docker versioning | Renovo |
|---|---|---|
| 2022.08 with 2022.9, tested alone | 2022.9 | Calendar requires two month digits |
| 2022.08 with 2022.8, 2022.09 and 2022.010 | 2022.010 | Calendar selects 2022.09 |
| 2022.08 with 2022.13 or 2023.00, tested separately | Accepts either | Calendar limits months to 01 through 12 |
| 2022.08 with v2022.09 or 2022.09rc1, tested separately | Accepts either in the ordering probe | Calendar excludes prefixes and prereleases |
| 1.2.3.4 or 01.02.03 | Selects the incremented final component | Docker preserves the exact observed tag |
| 2.4 with 02.06 | 02.06 | Docker selects 02.06 |
| 1.2.3.9-prod with 1.2.3.010-prod | 1.2.3.010-prod | Docker preserves the fourth component and exact suffix |

The upstream comparison uses the versioning API alone. Full Renovate release
policies may filter candidates before selection. The six calendar differences
follow the explicit date contract. The ordinary Docker cases exercise
[extended numeric selection](../tests/docker_numeric.rs). Selecting
`versioning: "docker"` for Docker images allows unsigned decimal
components, including leading zeroes and additional fields beyond the
third, within the tag length limit.
Component count and the complete dash suffix must match. A leading `v`
or `V` can change or disappear. After the final component, an attached
word of ASCII letters, digits and underscores marks a prerelease. The
initial run of decimal digits always belongs to the last number. Whole
tags of 7 through 40 lowercase hexadecimal characters containing at least
one letter are excluded as possible commits. Attached markers compare
lexically with underscores before digits, then letters after ASCII
case folding (`rc2` follows `RC10`). On a case-only tie lowercase sorts
first, so `RC1` follows `rc1`.
A dash before a marker instead denotes a compatibility suffix.
Updates keep the exact registry tag. Numerically equal spellings of the
current pin do not trigger an update. Among equally ranked new candidates
the last eligible tag wins, matching the stable sort in the pinned probe.
All numeric components precede the marker in ordering. With
`ignoreUnstable: false`, `1.2.3.6alpha1` follows `1.2.3.5`. By default an
unstable tag may advance to another unstable tag sharing its major, minor
and patch numbers. Each additional component affects ordering and uses patch
policy. Five extra release-filter cases check this behavior. On the one
page missing the installed stable tag, the pinned filter allows a newer
unstable revision. Renovo still holds that upgrade because the manifest
identifies a stable pin. SemVer ranges require at most three components.
Only the planner enforces calendar and prefix selection rules. The generic
editor receives the complete approved replacement and checks advancement,
precision and flavor. It cannot infer a versioning policy from an update.
With explicit Docker versioning, `allowedVersions` regular expressions
match the entire observed tag before ranking. For example,
`/^v1[.]03$/` accepts `v1.03` and excludes `1.3`. Six additional cases
exercise the pinned release filter with prefixes, padding, suffixes,
negation, four components and case-insensitive underscore markers.
Four further predicates check that `matchCurrentVersion` regular expressions
use the original Docker tag as well. Markers containing underscores have no
SemVer spelling. A current marker of this kind rejects a SemVer range in
`matchCurrentVersion`, and candidates of this kind are skipped under
SemVer range constraints. Use the calendar rule for strict
YYYY.MM selection. Dotted markers and arbitrary nonnumeric tags are unsupported.

## Offline Docker image digest review

`renovo review-docker-digest < review.json` inspects one supervisor-prepared
snapshot. It returns only schema 1, `occurrences`, `tag_changed` and
`output_sha256` for the resulting manifest. The
[example requests in the tests](../tests/docker_digest.rs) use synthetic image
metadata. This command does not fetch manifests, run containers, edit files
or authorize a push. Normal tag editing still skips digest-pinned references.

The top-level request contains exactly these fields.

| Field | Meaning |
|---|---|
| `schema` | Integer 1 |
| `file`, `source` | Relative path ending in `Dockerfile`, `Containerfile` or a supported Compose name, and original UTF-8 text |
| `approval` | Reviewed `file`, `source_sha256`, `image`, `current_tag`, `next_tag`, `current_digest`, `next_digest` and `occurrences` |
| `evidence` | Independently observed `image`, `tag`, `content_digest` and `manifest` |

Compute the bare lowercase `source_sha256` over the exact source bytes.
Image digests include the `sha256:` prefix. Obtain evidence independently
of repository input from an authenticated registry response for the exact
target image and tag. Preserve the response body as a UTF-8 string, including
all whitespace. The response digest and SHA-256 of that body must both match
the approved next digest. The command checks selected descriptor fields
on schema 2 OCI and Docker image manifests or indexes. The request, approval,
evidence, manifest and each descriptor must be JSON objects with named
fields. Additional OCI metadata such as annotations and platform
information is accepted but not used for authorization. The command does not verify
platform availability, pull layers, authenticate registry provenance or
prove that a tag still resolves to a given digest. Keep the approval and
registry observation under trusted supervisor control.

The restricted editor requires a new digest. It permits the same literal
tag or a higher numeric tag with matching prefix, precision and flavor.
Digest review and Compose history compare every revision component
numerically, using the same ordering as the Docker planner. For example,
`1.2.3.9` can advance to `1.2.3.010`. A change from `1.2.3.09` to
`1.2.3.9` changes spelling only and cannot authorize an update. An
identical literal tag still permits a digest-only change.
In a Dockerfile, each occurrence must be a simple single-line `FROM image:tag@sha256:...`
with an optional stage alias. Other stages may use `scratch` or a previous
alias. Registry ports, other external images, directives, comments with
an equals sign, continuations, heredocs, platform flags and dynamic image
references are outside the subset. The envelope is limited to 16 MiB, the
registry body to 1 MiB and the approval to 1,024 occurrences. Only the
[library](../src/providers/docker_digest.rs) returns the full in-memory
preview to the caller.

### Compose digest review

The same command and evidence checks support `compose.yml`, `compose.yaml`,
`docker-compose.yml` and `docker-compose.yaml`. The
[restricted reader](../src/providers/docker_digest/compose.rs) accepts a
single service in two-space block syntax and exactly one literal `image`
field. It preserves optional surrounding quotes. Supported ancillary keys
are `container_name`, a flat environment mapping, simple port and volume
lists and top-level volume names. Multiple services, duplicate keys,
anchors, aliases, interpolation, inline maps, scripts and additional
documents are outside this subset.

[Bookmark-agent PR 65](https://github.com/mkusaka/bookmark-agent/pull/65)
is a historical comparison only. Stage `docker-compose.yml` from commit
`56446965d085c9e83e45e38c79e0cf472d9fb86a` in `bookmark-agent-pr65-after`
and its first parent in `bookmark-agent-pr65-before`. Run
`cargo run --locked --example provider_compose_history -- SNAPSHOTS`.
The [example](../examples/provider_compose_history.rs) verifies both SHA-256
values and checks that exactly one compatible image reference changed.
The original registry bytes were unavailable. This result establishes no
registry approval. The [positive review tests](../tests/docker_digest.rs)
use a separate synthetic response and verify rejection of missing evidence.

### npm package manager declarations

A top-level `"packageManager": "pnpm@9.1.2"` and a single
`"devEngines": {"packageManager": {"name": "pnpm", "version": "9.1.2", "onFail": "warn"}}`
are separate supported forms. The rule selector `matchDepTypes` uses
`packageManager` or `devEngines.packageManager`, respectively. An update
changes only the version bytes and preserves unrelated runtime declarations,
line endings and any `onFail` setting. A manifest containing both forms or
duplicate manager fields is rejected to avoid partially updating a pair.

The [reader](../src/providers/package_manager.rs) supports npm, pnpm, Bun
and Yarn. The local Yarn name remains `yarn` for `matchDepNames` and group
interpolation. The package for release lookup and `matchPackageNames` is
`yarn` for majors zero and one, and `@yarnpkg/cli-dist` from major two.
Source-aware plans select only observed, stable three-component versions
and never switch between these registry identities. The low-level editor
retains support for an explicitly supplied top-level Yarn replacement across
that boundary. Such a replacement needs separate operator review. A plain
dependency on the npm package `yarn` does not inherit tool policy.

Use the CLI or pass the exact manifests to `plan_with_files`. The lower-level
planner cannot infer tool identity from an ordinary dependency record alone.
The nested form accepts an exact stable version in one object. Arrays,
ranges, escaped version strings and Corepack hashes are outside this path.
No tool runs and no integrity field is stripped or synthesized. The pinned
upstream artifact step needs additional integrity evidence, including the
Yarn executable for modern Yarn. This replay covers manifest edits only.

Run `python3 -B scripts/package_manager_oracle.py REFERENCE --binary target/release/renovo`
to compare extraction, selector matching, version projection, full manifest
edits and empty replans with the pinned npm implementation. The 12 synthetic
cases pair each declaration form with npm, pnpm, Bun and three Yarn major
lines. The [regression tests](../tests/npm_package_manager.rs) cover
competing declarations, unsupported integrity metadata and large catalogs.

### npm alias rules and manifest edits

Given the entry `"web-ui": "npm:@example/ui@^1.2.3"`, source-aware planning
uses the manifest key `web-ui` for `matchDepNames`. The corresponding
`matchPackageNames` value remains `@example/ui`. The extractor, registry
lookup and resulting update use the resolved identity `npm:@example/ui`.
A release list or registry approval for `web-ui` cannot substitute for that
identity. A bump to `^1.3.4` changes only the range in the original string.
This also applies to ordinary Bun dependency sections selected by a sibling
lock marker. Bun retains its own manager identity.

Group names and slugs interpolate the local key for `{{depName}}`, its
sanitized form for `{{depNameSanitized}}`, and the registry name for
`{{packageName}}`. For the example above, `{{depName}} {{packageName}}`
renders `web-ui @example/ui`. With `groupSingleUpdates: false`, two different
local aliases in separate manifests can qualify for a group label even if
the registry name and new value coincide. This affects display and grouping
only. The update still carries the registry identity.

Use the CLI or `plan_with_files` with the exact original manifests for
alias-aware matching. The lower-level planner without files sees only the
resolved package name. It cannot infer local aliases and still rejects a
matching `matchDepTypes` rule without the required source. The source index
uses the resolved name and original range within each file. Duplicate
declarations with that same identity block indexed planning. Catalog entries
are outside the section index. These checks cover manifest edits only and
do not authorize lockfile regeneration.

Run `python3 -B scripts/npm_alias_oracle.py REFERENCE --binary target/release/renovo`
to compare alias extraction, rule selection, npm range bumps and resulting
manifest bytes with pinned Renovate. The three synthetic cases exercise
scoped and unscoped aliases in four sections, LF and CRLF line endings,
and unrelated release entries for the alias names. Each of the twelve
updates must appear in the expected group and leave no further edits.
A fourth manifest with a duplicate identity must fail planning and patching.
The [Rust tests](../tests/npm_alias.rs) also check missing registry releases,
per-file selectors and rejection of a changed alias key in a proposed patch.

### Bun and npm snapshot identity

The [snapshot tests](../tests/bun_manager.rs) cover same-directory selection.
A sibling bun.lock or bun.lockb selects manager `bun` with datasource `npm`.
Without one, ordinary package.json dependencies use manager `npm`. A lock in
another directory has no effect. Parent workspace membership is not inferred.
The binary lock may be represented by an empty marker for selection. Its
contents cannot be updated. Competing locks do not authorize publication.

Use `matchManagers` or `enabledManagers` to target Bun independently. The
`bun.rangeStrategy` option applies independently of `npm.rangeStrategy`.
Ordinary Bun sections support `matchDepTypes`. Public lookup requires explicit
Bun approval, even for a package already approved for npm. Credentials and
job permissions never transfer between those managers. Protocol v1 still
operates on one file. The supervisor restores the original per-file identity
for the provider comparison after applying the snapshot policy.

Run `python3 -B scripts/bun_oracle.py --binary target/debug/renovo` for three
disposable branch comparisons. Add `--root PINNED_SOURCE` to check the
captured reference against the pinned Renovate checkout. All four updates
agree on manager, datasource and membership. The [display label](planner.md#optional-singleton-display-labels)
matches Renovate in six cases per manager with `groupSingleUpdates` set
to false or true. The stable proposal name remains unchanged.
Renovate delegates lock generation to Bun. The [transaction](lockfile.md#bun-text-lock-leaf-transactions)
checks lock bytes against synthetic archive receipts independently.

### Dockerfile ARG replacement compatibility

The reference comparison separates extraction from template compilation.
In the pinned Renovate build, the unquoted declaration
`ARG IMAGE_VERSION=${IMAGE_VERSION:-node:20}` yields the expected Node
tag, but its replacement template ends with a Handlebars block immediately
next to the literal closing brace. The pinned compiler reports a parse
error. The comparison requires that exact template and failure category
on this one input. Every other compilation error fails the run. If
upstream begins compiling it, review the difference before updating
the expectation.

Renovo uses the source span to replace only `20` with `22` and requires
the second plan to be empty. This case contributes to the native checks
and the separate template difference count. It does not contribute to
the count of matching upstream replacements.

### Offline Quay page catalogs

The one-shot [public Quay lookup](security.md) continues to permit only its
independently approved first-page operation and reject a continuation.
A trusted operator with separately acquired, reviewed public or private
metadata can assemble a complete Quay catalog offline:

~~~sh
renovo releases-quay-catalog quay.io/team/fixture <<'JSON'
{"schema":1,"package":"quay.io/team/fixture","pages":[
 {"request_page":1,"package":"quay.io/team/fixture","response":{"tags":[{"name":"1.3"}],"has_additional":true}},
 {"request_page":2,"package":"quay.io/team/fixture","response":{"tags":[],"has_additional":false}}
]}
JSON
~~~

Supply all pages in request order, no more than 128 pages or 100 tag records
per page, and bind every page independently to the exact package. An optional
response page number must agree with the explicit request number. An empty
intermediate page is invalid; the final empty page is permitted, matching
the pinned Redis example. Early termination, inconsistent scope, reordered
or repeated requests, duplicate keys, malformed tags and unsupported
response fields fail without publishing a partial inventory. Exact duplicate
tags retain their last observed position, including across page boundaries,
so equal-ranked spellings keep the Docker planner's ordering.

The result is a list of raw releases, not authorization or proof that a
service supplied the pages. The command performs no network I/O and accepts
no registry credentials, continuation endpoints or permission changes.
The supervisor must verify acquisition scope, response provenance and
the enclosing complete plan before using a catalog for lifecycle decisions.
