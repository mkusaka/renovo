//! Static manager categories from Renovate at the revision in docs/upstream.md.
//! Refresh from lib/modules/manager/*/index.ts when advancing the inventory pin.
pub(super) fn categories(manager: &str) -> &'static [&'static str] {
    match manager {
        "ansible-galaxy" | "ansible" => &["ansible", "iac"],
        "batect-wrapper" | "batect" => &["batect"],
        "bazel-module" | "bazel" | "bazelisk" => &["bazel"],
        "conan" => &["c"],
        "cdnurl" | "html" => &["cd"],
        "helmfile" | "helmsman" => &["cd", "helm", "kubernetes"],
        "fleet" | "flux" => &["cd", "kubernetes"],
        "azure-pipelines"
        | "bitbucket-pipelines"
        | "bitrise"
        | "buildkite"
        | "circleci"
        | "cloudbuild"
        | "crow"
        | "droneci"
        | "github-actions"
        | "gitlabci-include"
        | "gitlabci"
        | "jenkins"
        | "travis"
        | "velaci"
        | "woodpecker" => &["ci"],
        "tekton" => &["ci", "cd"],
        "fvm" | "pub" => &["dart"],
        "devcontainer" | "docker-compose" | "dockerfile" | "quadlet" => &["docker"],
        "buildpacks" => &["docker", "ci", "cd"],
        "cake" | "nuget" | "paket" | "unity3d" => &["dotnet"],
        "gleam" | "mix" => &["elixir"],
        "elm" => &["elm"],
        "rebar" => &["erlang"],
        "gomod" | "ocb" => &["golang"],
        "haskell-cabal" => &["haskell"],
        "helm-requirements" | "helm-values" | "helmv3" | "vendir" => &["helm", "kubernetes"],
        "bicep" => &["iac"],
        "puppet" => &["iac", "ruby"],
        "terraform" | "terragrunt" => &["iac", "terraform"],
        "ant" | "deps-edn" | "gradle-wrapper" | "gradle" | "kotlin-script" | "leiningen"
        | "maven-wrapper" | "maven" | "osgi" | "sbt" | "scalafmt" | "smithy" => &["java"],
        "bun-version" | "bun" | "deno" | "meteor" | "npm" => &["js"],
        "nodenv" | "nvm" => &["js", "node"],
        "julia" => &["julia"],
        "jsonnet-bundler" | "kubernetes" | "kustomize" => &["kubernetes"],
        "argocd" | "glasskube" | "sveltos" => &["kubernetes", "cd"],
        "crossplane" => &["kubernetes", "iac"],
        "cpanfile" => &["perl"],
        "composer" => &["php"],
        "copier"
        | "homeassistant-manifest"
        | "pep621"
        | "pep723"
        | "pip-compile"
        | "pip_requirements"
        | "pip_setup"
        | "pipenv"
        | "pixi"
        | "poetry"
        | "pyenv"
        | "runtime-version"
        | "setup-cfg" => &["python"],
        "bundler" | "gemspec" | "ruby-version" => &["ruby"],
        "cargo" | "rust-toolchain" => &["rust"],
        "cocoapods" | "mint" | "swift" | "xcodegen" => &["swift"],
        "terraform-version" | "terragrunt-version" | "tflint-plugin" => &["terraform"],
        _ => &[],
    }
}
