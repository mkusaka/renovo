# Renovate source inventory

Reference commit [f9ee0f07010bbb1d12c10a3119d24c4d916ff114](https://github.com/renovatebot/renovate/commit/f9ee0f07010bbb1d12c10a3119d24c4d916ff114).

Reviewed recursive inventory of 4,865 paths. SHA-256 `3f57b86cf2ef2f3318dde5520f48fbbdeada790800f7c4d0de921f2d35d6cddc`.

These are upstream source modules, not Renovo support claims. Count one direct
`index.ts` per module directory, expand custom managers, and exclude platform
utilities. Names reflect directory names and may differ from public aliases.

Run `python3 scripts/upstream.py` to verify this report. Run
`python3 scripts/upstream.py --compare COMMIT_SHA` to list changed module trees.
A changed shared tree can affect every provider. Changes include tests and docs.
Exit codes are 0 for no differences, 1 for changes and 2 for errors.
After review, update the script pin and run `python3 scripts/upstream.py --write`.

## Manager (124)

`ansible`, `ansible-galaxy`, `ant`, `apm`, `argocd`, `asdf`, `azure-pipelines`, `batect`, `batect-wrapper`, `bazel`, `bazel-module`, `bazelisk`, `bicep`, `bitbucket-pipelines`, `bitrise`, `buildkite`, `buildpacks`, `bun`, `bun-version`, `bundler`, `cake`, `cargo`, `cdnurl`, `circleci`, `cloudbuild`, `cocoapods`, `composer`, `conan`, `copier`, `cpanfile`, `crossplane`, `crow`, `custom.jsonata`, `custom.regex`, `deno`, `deps-edn`, `devbox`, `devcontainer`, `docker-compose`, `dockerfile`, `droneci`, `elm`, `fleet`, `flux`, `fvm`, `gemspec`, `git-submodules`, `github-actions`, `gitlabci`, `gitlabci-include`, `glasskube`, `gleam`, `gomod`, `gradle`, `gradle-wrapper`, `haskell-cabal`, `helm-requirements`, `helm-values`, `helmfile`, `helmsman`, `helmv3`, `hermit`, `homeassistant-manifest`, `homebrew`, `html`, `jenkins`, `jsonnet-bundler`, `julia`, `kotlin-script`, `kubernetes`, `kustomize`, `leiningen`, `maven`, `maven-wrapper`, `meteor`, `mint`, `mise`, `mix`, `nix`, `nodenv`, `npm`, `nuget`, `nvm`, `ocb`, `osgi`, `paket`, `pep621`, `pep723`, `pip-compile`, `pip_requirements`, `pip_setup`, `pipenv`, `pixi`, `poetry`, `pre-commit`, `proto`, `pub`, `puppet`, `pyenv`, `quadlet`, `rebar`, `renovate-config`, `ruby-version`, `runtime-version`, `rust-toolchain`, `sbt`, `scalafmt`, `setup-cfg`, `smithy`, `sveltos`, `swift`, `tekton`, `terraform`, `terraform-version`, `terragrunt`, `terragrunt-version`, `tflint-plugin`, `travis`, `typst`, `unity3d`, `velaci`, `vendir`, `woodpecker`, `xcodegen`

## Datasource (86)

`apk`, `artifactory`, `aws-eks-addon`, `aws-machine-image`, `aws-rds`, `azure-bicep-resource`, `azure-pipelines-tasks`, `azure-tags`, `bazel`, `bitbucket-server-tags`, `bitbucket-tags`, `bitrise`, `buildpacks-registry`, `cdnjs`, `clojure`, `conan`, `conda`, `cpan`, `crate`, `custom`, `dart`, `dart-version`, `deb`, `deno`, `devbox`, `docker`, `dotnet-version`, `elm-package`, `endoflife-date`, `flutter-version`, `forgejo-releases`, `forgejo-tags`, `galaxy`, `galaxy-collection`, `git-refs`, `git-tags`, `gitea-releases`, `gitea-tags`, `github-digest`, `github-release-attachments`, `github-releases`, `github-runners`, `github-tags`, `gitlab-packages`, `gitlab-releases`, `gitlab-tags`, `glasskube-packages`, `go`, `golang-version`, `gradle-version`, `hackage`, `helm`, `hermit`, `hex`, `hexpm-bob`, `java-version`, `jenkins-plugins`, `jsr`, `julia`, `julia-general-metadata`, `kubernetes-api`, `maven`, `nextcloud`, `node-version`, `npm`, `nuget`, `orb`, `packagist`, `pod`, `puppet-forge`, `pypi`, `python-version`, `repology`, `rpm`, `ruby-version`, `rubygems`, `rust-version`, `sbt-package`, `sbt-plugin`, `swift-package-registry`, `terraform-module`, `terraform-provider`, `typst`, `unity3d`, `unity3d-packages`, `unpkg`

## Versioning (58)

`apk`, `aws-eks-addon`, `aws-machine-image`, `azure-rest-api`, `bazel-module`, `cargo`, `composer`, `conan`, `conda`, `deb`, `debian`, `deno`, `devbox`, `docker`, `elm`, `exact`, `git`, `github-actions`, `glasskube`, `go-mod-directive`, `gomod`, `gradle`, `hashicorp`, `helm`, `hermit`, `hex`, `ivy`, `julia`, `kubernetes-api`, `lambda-node`, `loose`, `maven`, `nixpkgs`, `node`, `npm`, `nuget`, `paket`, `pep440`, `perl`, `poetry`, `pvp`, `python`, `redhat`, `regex`, `rez`, `rpm`, `ruby`, `rust-release-channel`, `same-major`, `semver`, `semver-coerced`, `semver-extended`, `semver-partial`, `swift`, `ubuntu`, `unity3d`, `unity3d-packages`, `vcpkg`

## Platform (11)

`azure`, `bitbucket`, `bitbucket-server`, `codecommit`, `forgejo`, `gerrit`, `gitea`, `github`, `gitlab`, `local`, `scm-manager`
