# Offline provider contracts

The extraction API accepts a repository-relative path and UTF-8 text. The caller supplies a release map keyed by datasource and package name. No provider invokes an interpreter, contacts a registry, reads credentials, resolves a workspace, or generates a lockfile. The current implementation supports the following literal forms.

| Manager | Manifest | Example lookup key | Coverage |
| --- | --- | --- | --- |
| npm | package.json | `npm:@org/widget` | Top-level dependencies, devDependencies, optionalDependencies, peerDependencies. Literal npm aliases and unhashed npm, pnpm, Yarn and Bun packageManager pins are also recognized. JSON is validated and byte offsets preserve surrounding formatting. |
| bundler | Gemfile | `rubygems:rack` | A single quoted gem name and one quoted version on a line, including a pessimistic operator. No Ruby evaluation. |
| dockerfile | Dockerfile or Containerfile | `docker:example/app` | Literal FROM image tags, optional registry port and stage alias. |
| cargo | Cargo.toml | `crate:widget` | Normal, dev and build dependency tables at the top level or under workspace. Renamed packages use the package field. |
| github-actions | .github/workflows/*.yml or *.yaml | `github-tags:org/tool` | Block-style job or step uses entries pointing to a remote repository. The repository key excludes the action subdirectory. |
| composer | composer.json | `packagist:org/widget` | Top-level require and require-dev entries for vendor/package names. |
| gomod | go.mod | `go:example.org/widget` | Direct and block require entries including indirect modules. Retains the v prefix. |
| pip_requirements | requirements*.txt, constraints*.txt, requirements/*.txt | `pypi:foo` | Literal three-part equality pins. Preserves extras and inline environment markers. |
| pipenv | Pipfile | `pypi:foo` | Equality pins under packages and dev-packages. |
| pep621 | pyproject.toml | `pypi:foo` | Literal equality pins in project.dependencies, optional-dependencies and dependency-groups arrays. |
| poetry | pyproject.toml | `pypi:foo` | Main, development and group dependency tables, string or inline version. |
| gradle | *.versions.toml | `maven:org.example:foo` | Literal library versions using shorthand coordinates, module or group/name. |
| nuget | *.csproj, *.fsproj, *.vbproj, Directory.Packages.props, Directory.Build.props/targets, packages.config | `nuget:Example` | PackageReference and PackageVersion attributes or nested Version, plus legacy package entries. |
| maven | pom.xml | `maven:org.example:foo` | Explicit groupId, artifactId and version for dependencies, plugins, extensions and parents. |
| terraform | *.tf, *.tofu | `terraform-provider:hashicorp/aws`, `terraform-module:example/vpc/aws` | Public-style source paths in required_providers and registry modules. Preserves a literal = or ~> operator. |
| helmv3 | Chart.yaml or Chart.yml | `helm:foo` | Block-form dependency lists with literal chart names and versions. |
| docker-compose | compose.yml, compose.yaml, docker-compose.yml, docker-compose.yaml | `docker:org/widget` | Literal image tags on direct children of a service. |
| nvm, nodenv | .nvmrc, .node-version | `node-version:node` | Three-part version with an optional v prefix. |
| pyenv, ruby-version, go-version | .python-version, .ruby-version, .go-version | `python-version:python`, `ruby-version:ruby`, `golang-version:go` | Literal tool versions. |
| asdf | .tool-versions | `node-version:node` | A single version per line for Node, Ruby, Python, Rust, or Go. |
| rust-toolchain | rust-toolchain, rust-toolchain.toml | `rust:rust` | Literal toolchain version in a raw file or toolchain.channel field. |
| dotnet-sdk | global.json | `dotnet-version:dotnet-sdk` | Exact SDK version, preserving roll-forward policy. |
| dotnet-tools | dotnet-tools.json | `nuget:dotnet-ef` | Version fields scoped to the tools object. |
| gradle-wrapper | gradle-wrapper.properties | `gradle-version:gradle` | Official HTTPS distributions with three numeric version components. Checksum-bearing files are skipped. |
| pub | pubspec.yaml | `dart:widget` | Literal pins or caret versions in dependency, dev dependency and override maps. |
| pre-commit | .pre-commit-config.yaml or .yml | `github-tags:org/hook` | A GitHub HTTPS repo entry followed by a three-component revision, optionally v-prefixed. |
| gradle | build.gradle, build.gradle.kts | `maven:org.example:widget` | Literal Maven coordinates in common classpath, API, implementation and test dependency declarations. |
| gitlabci | .gitlab-ci.yml or .yaml | `docker:org/widget` | Job, default and top-level image tags. |
| circleci | .circleci/config.yml or .yaml | `docker:org/widget` | Block-style jobs and executors Docker image tags. |
| kubernetes | *.yaml or *.yml | `docker:org/widget` | Explicit workload kind followed by spec. Recognizes common pod, deployment and cron job container paths. |
| kustomize | Kustomization, kustomization.yaml or .yml | `docker:org/widget` | Block-form images lists with a newTag. Respects newName and skips digest entries. |
| droneci, woodpecker | .drone.yml and .woodpecker.yml, or .yaml | `docker:org/widget` | Literal Docker tags in block-form steps, services and pipeline entries. |
| npm | pnpm-workspace.yaml or .yml | `npm:@org/widget` | Literal named and default catalog entries. |
| mise | mise.toml or .mise.toml | `node-version:node` | Single-string pins for supported runtime tools under tools. |
| bazelversion | .bazelversion | `github-releases:bazelbuild/bazel` | Three-component literal version. |
| terraform-version, terragrunt-version, opentofu-version | .terraform-version, .terragrunt-version, .opentofu-version | `github-releases:hashicorp/terraform` (Terraform) | A literal semantic version. A v prefix is retained when present. |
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

All providers require a full three-component SemVer literal after removing supported prefixes. The editor matches the original dependency identity, preserves its operator or tag prefix, and rejects stale or ambiguous locations. A job partition only describes intended work. It does not create an isolated operating system environment.

## Known limitations

- Unsupported paths, expressions and constraints can yield no matches. An empty result does not establish a complete scan. Never prune existing branches based on this output.
- Workspace references, URLs, overrides and compound ranges are unsupported. JSON escape sequences in a version are not decoded for editing.
- Gemfile, Dockerfile, Gradle, Bazel, Swift, Podfile, Mix, gemspec, sbt and YAML readers are line-oriented and may miss declarations or match text in embedded literals. They are not complete parsers. Review changes before use.
- Docker digests, platform flags, variables and distribution suffixes do not have native version semantics.
- Cargo target-specific dependencies, alternate registries, Git, local paths and workspace inheritance at the consumer site are skipped.
- Actions commit SHAs, major-only tags, local actions and expressions are skipped. A release list must use the same tag naming convention as the existing reference.
- Multiple identical references within one file cannot be edited independently. Manifest edits do not guarantee a resolver can install the new version.

- Python readers do not process include directives, hashes, links or compound ranges. Pipfile and Poetry skip explicit source overrides. No PEP 440 ordering is implemented.
- Go replacements, excludes and import migrations are outside the reader. The planner filters cross-major changes to v2 or later.
- The .NET JSON readers require strict JSON without comments. XML readers do not expand properties or imports. Gradle catalog references to shared versions are not edited.
- Terraform support uses a limited token reader. Heredocs cause a parse error. Provider and module versions must be explicit literals with a supported operator.
- Helm does not resolve repository identity. Supply release data only when chart names are unambiguous. Local and OCI dependencies are skipped.

## Registry response readers

`registry::releases` accepts a single supplied response body. It extracts version names from npm and Unity package documents, JSR package metadata excluding yanked versions, GitHub tag and non-draft release lists, non-retracted Dart package versions, Docker tag pages, RubyGems version lists, crates.io version lists, .NET per-channel SDK release metadata, NuGet flat-container indexes, PyPI release documents, Terraform registry provider/module version lists, Packagist P2 responses, Go module lists, Gradle/Node/Go version arrays and Maven metadata XML. No network requests or pagination are performed. Merge all pages before planning. Explicitly yanked releases are excluded where supported. PyPI requires at least one file that is not marked yanked. Additional readers cover Bazel Central Registry metadata excluding yanked versions, Hex packages excluding retired releases, CocoaPods trunk pod details, Artifact Hub chart details, Docker Hub tag pages, GitLab/Gitea/Forgejo tag and non-draft release arrays, and Bitbucket Cloud/Server tag lists. Generic Helm YAML indexes require caller-supplied release lists.

The response contract in `tests/registry_matrix.rs` checks 42 datasource IDs against synthetic pages in `fixtures/registry-matrix.json`. Every datasource used by the manifest matrix has at least one response example. Some additional sources are available for custom managers. Coverage is limited to the documented page shapes.

- For Rust, CPython and Ruby supply a GitHub tags array for the corresponding runtime. Only stable numeric three-component tags are retained. Ruby underscores become dots.
- Git tags accept the text format of `git ls-remote --tags`. Peeled annotated tags collapse into a single name. The reader never invokes Git.
- Conan accepts a single-package recipe search list, without a channel or with the default `@_/_` suffix.
- Other inputs include Ansible Galaxy role versions and collection versions, Clojars recent versions, the Homebrew formula stable version and endoflife.date latest versions per cycle. These snapshots can be incomplete and do not imply lifecycle filtering.

The integration test in `tests/contracts.rs` groups five baseline updates. The fixtures in `tests/extended_providers.rs` cover additional readers and source-preserving edits. The baseline test checks job separation, exact edits, rejection of stale updates, re-extraction and a second plan with no changes. This is an offline contract test, not an upstream equivalence result.


## Local smoke snapshot

Run `renovo plan < fixtures/provider-matrix.json` to inspect the offline partitions for synthetic, single-version inputs. The matrix contract in `tests/provider_matrix.rs` expects 50 distinct Renovo manager IDs from 50 supplied files. Each contributes one update to a shared group. The test checks 50 planned job partitions, reconstructs exact file contents, rejects the now-stale plan and requires a second scan to produce no updates. This counts recognized literal forms, not complete upstream compatibility. These versions are deliberately fictitious. No fixture asserts real registry availability, a resolver result or upstream parity.
