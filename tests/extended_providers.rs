use renovo::Update;
use renovo::providers::{edit, extract};

fn roundtrip(file: &str, source: &str, expected: &str, key: &str) -> Result<(), String> {
    let deps = extract(file, source)?;
    assert_eq!(deps.len(), 1, "{file}");
    let dep = &deps[0];
    assert_eq!(dep.manager, expected);
    assert_eq!(format!("{}:{}", dep.datasource, dep.name), key);
    let update = Update {
        dep: dep.clone(),
        // A Docker update carries the complete observed tag, including its prefix.
        next: if dep.datasource == "docker" {
            dep.current.replace("1.2.3", "1.4.5")
        } else {
            "1.4.5".into()
        },
    };
    let out = edit(source, &update)?;
    assert_eq!(out, source.replace("1.2.3", "1.4.5"));
    let after = extract(file, &out)?;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].current, dep.current.replace("1.2.3", "1.4.5"));
    assert!(edit(&out, &update).is_err());
    Ok(())
}

#[test]
fn line_managers_preserve_comments_and_layout() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "requirements/dev.txt",
            "# ü\r\nfoo[bar] == 1.2.3 ; os_name == 'posix' # optional\r\n",
            "pip_requirements",
            "pypi:foo",
        ),
        (
            "go.mod",
            "require (\n  example.org/mod v1.2.3 // indirect\n)\n",
            "gomod",
            "go:example.org/mod",
        ),
        (
            "api/go.mod",
            "  require  example.org/mod v1.2.3\n",
            "gomod",
            "go:example.org/mod",
        ),
        (
            "Chart.yaml",
            "name: root\nversion: 0.0.1\ndependencies:\n  - name: foo\n    version: '1.2.3' # note\n    repository: https://example.invalid\n",
            "helmv3",
            "helm:foo",
        ),
        (
            "composer.json",
            r#"{"require":{"php":"8.1.0","example/lib":"^1.2.3"}}"#,
            "composer",
            "packagist:example/lib",
        ),
        (
            "main.tf",
            "terraform {\n  required_providers {\n    aws = {\n      version = \"~> 1.2.3\"\n      source = \"hashicorp/aws\"\n    }\n  }\n}\n",
            "terraform",
            "terraform-provider:hashicorp/aws",
        ),
        (
            "module.tf",
            "module \"vpc\" {\n  source = \"example/vpc/aws\"\n  version = \"1.2.3\" # pin\n}\n",
            "terraform",
            "terraform-module:example/vpc/aws",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    Ok(())
}

#[test]
fn xml_readers_are_structural() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "Directory.Packages.props",
            r#"<Project><ItemGroup><PackageVersion Include="Example" Version="1.2.3" /></ItemGroup></Project>"#,
            "nuget",
            "nuget:Example",
        ),
        (
            "app.csproj",
            r#"<Project><ItemGroup><PackageReference Include="Example"><Version> 1.2.3 </Version></PackageReference></ItemGroup></Project>"#,
            "nuget",
            "nuget:Example",
        ),
        (
            "packages.config",
            r#"<packages><package version='1.2.3' id='Example' /></packages>"#,
            "nuget",
            "nuget:Example",
        ),
        (
            "pom.xml",
            r#"<project xmlns="urn:test"><version>0.1.0</version><dependencies><dependency><groupId>org.example</groupId><artifactId>foo</artifactId><version>1.2.3</version></dependency></dependencies></project>"#,
            "maven",
            "maven:org.example:foo",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    Ok(())
}

#[test]
fn unsupported_references_are_never_rewritten() -> Result<(), String> {
    for (file, content) in [
        (
            "go.mod",
            "exclude bad.example v1.0.0\nreplace host/sub v1.0.0 => local\n",
        ),
        (
            "app.fsproj",
            r#"<Project><!-- <PackageReference Include="A" Version="1.0.0" /> --><ItemGroup><PackageReference Include="A" Version="$(PackageVersion)"/></ItemGroup></Project>"#,
        ),
        (
            "main.tf",
            r#"/* module "example" { source = "foo/bar/baz" version = "1.0.0" } */"#,
        ),
        (
            "requirements.txt",
            "-r more.txt\n# hi==1.0.0\na==1.0.0 --hash=sha256:abcdef\n",
        ),
        (
            "Chart.yaml",
            "dependencies:\n- name: local\n  repository: file://local\n  version: 1.0.0\n",
        ),
    ] {
        assert!(extract(file, content)?.is_empty(), "{file}");
    }
    assert!(extract("pom.xml", "<project>").is_err());
    assert!(extract("go.mod", "require (").is_err());
    Ok(())
}

#[test]
fn toml_catalogs_preserve_other_fields() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "pyproject.toml",
            "[project]\ndependencies = ['foo[extra]==1.2.3; python_version > \"3.0\"']\n",
            "pep621",
            "pypi:foo",
        ),
        (
            "pyproject.toml",
            "[tool.poetry.group.dev.dependencies]\nfoo = {version='^1.2.3',optional=true}\n",
            "poetry",
            "pypi:foo",
        ),
        (
            "Pipfile",
            "[dev-packages]\nfoo='==1.2.3'\n",
            "pipenv",
            "pypi:foo",
        ),
        (
            "gradle/libs.versions.toml",
            "[libraries]\nfoo='org.example:widget:1.2.3'\n",
            "gradle",
            "maven:org.example:widget",
        ),
        (
            "libs.versions.toml",
            "[libraries]\nfoo={module='org.example:widget', version='1.2.3'}\n",
            "gradle",
            "maven:org.example:widget",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    Ok(())
}

#[test]
fn toolchains_and_container_services() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "compose.yml",
            "services:\n  api:\n    image: 'org/foo:v1.2.3' # stable\n    environment:\n      image: org/bar:v3.0.0\n",
            "docker-compose",
            "docker:org/foo",
        ),
        (
            "rust-toolchain.toml",
            "[toolchain]\nchannel = '1.2.3'\n",
            "rust-toolchain",
            "rust:rust",
        ),
        (
            ".tool-versions",
            "ruby system\nnodejs 1.2.3 # stable\n",
            "asdf",
            "node-version:node",
        ),
        (
            ".python-version",
            "1.2.3\n",
            "pyenv",
            "python-version:python",
        ),
        (".nvmrc", "v1.2.3\n", "nvm", "node-version:node"),
        (".node-version", "1.2.3\n", "nodenv", "node-version:node"),
        (
            ".ruby-version",
            "1.2.3\n",
            "ruby-version",
            "ruby-version:ruby",
        ),
        (".go-version", "1.2.3\n", "go-version", "golang-version:go"),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    assert_eq!(
        renovo::registry::releases("golang-version", br#"[{"version":"go1.23.1"}]"#)?,
        ["1.23.1"]
    );
    assert_eq!(
        renovo::registry::releases("node-version", br#"[{"version":"v22.0.1"}]"#)?,
        ["v22.0.1"]
    );
    Ok(())
}

#[test]
fn net_sdk_and_tools_only_edit_version_fields() -> Result<(), String> {
    roundtrip(
        "global.json",
        r#"{"sdk":{"version":"1.2.3","rollForward":"minor"},"version":"0.0.1"}"#,
        "dotnet-sdk",
        "dotnet-version:dotnet-sdk",
    )?;
    roundtrip(
        ".config/dotnet-tools.json",
        r#"{"version":1,"tools":{"dotnet-ef":{"version":"1.2.3","commands":["dotnet-ef"]}}}"#,
        "dotnet-tools",
        "nuget:dotnet-ef",
    )?;
    assert!(
        extract(
            "global.json",
            r#"{"sdk":{"version":"1.2.3","version":"1.2.4"}}"#
        )
        .is_err()
    );
    assert!(extract("global.json", r#"{"sdk":[{"version":"1.2.3"}]}"#)?.is_empty());
    assert_eq!(
        renovo::registry::releases(
            "dotnet-version",
            br#"{"releases":[{"sdks":[{"version":"10.0.100"}]}]}"#
        )?,
        ["10.0.100"]
    );
    Ok(())
}

#[test]
fn wrappers_require_a_consistent_checksum_policy() -> Result<(), String> {
    let file = "gradle/wrapper/gradle-wrapper.properties";
    let wrapper =
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-1.2.3-bin.zip\r\n";
    roundtrip(file, wrapper, "gradle-wrapper", "gradle-version:gradle")?;
    assert!(
        extract(
            file,
            &format!("{wrapper}distributionSha256Sum=placeholder\n")
        )?
        .is_empty()
    );
    assert!(
        extract(
            file,
            &wrapper.replace("services.gradle.org", "example.invalid")
        )?
        .is_empty()
    );
    assert!(extract(file, &wrapper.repeat(2)).is_err());
    assert_eq!(
        renovo::registry::releases("gradle-version", br#"[{"version":"9.0.0"}]"#)?,
        ["9.0.0"]
    );
    Ok(())
}

#[test]
fn tool_pins_and_alternate_package_sources() -> Result<(), String> {
    roundtrip(
        "package.json",
        r#"{"packageManager":"pnpm@1.2.3"}"#,
        "npm",
        "npm:pnpm",
    )?;
    assert!(
        extract(
            "package.json",
            r#"{"packageManager":"pnpm@1.2.3+sha512.example"}"#
        )?
        .is_empty()
    );
    roundtrip(
        "pubspec.yaml",
        "dependencies:\n  example: '^1.2.3'\n  local:\n    path: ../local\n",
        "pub",
        "dart:example",
    )?;
    roundtrip(
        ".pre-commit-config.yaml",
        "repos:\n- repo: https://github.com/org/hook.git\n  rev: v1.2.3 # pinned\n  hooks:\n  - id: example\n",
        "pre-commit",
        "github-tags:org/hook",
    )?;
    roundtrip(
        "pyproject.toml",
        "[dependency-groups]\ntest=['widget==1.2.3']\n",
        "pep621",
        "pypi:widget",
    )?;
    assert_eq!(
        renovo::registry::releases(
            "dart",
            br#"{"versions":[{"version":"1.0.0"},{"version":"2.0.0","retracted":true}]}"#
        )?,
        ["1.0.0"]
    );
    assert_eq!(
        renovo::registry::releases(
            "github-releases",
            br#"[{"tag_name":"v1.0.0"},{"tag_name":"v2.0.0","draft":true}]"#
        )?,
        ["v1.0.0"]
    );
    Ok(())
}

#[test]
fn literal_image_and_build_pins_respect_structure() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "build.gradle.kts",
            "dependencies {\n  implementation(\"org:widget:1.2.3\")\n}\n",
            "gradle",
            "maven:org:widget",
        ),
        (
            "build.gradle",
            "dependencies {\n  api 'org:widget:1.2.3' // keep\n}\n",
            "gradle",
            "maven:org:widget",
        ),
        (
            ".gitlab-ci.yml",
            "build:\n  image: org/widget:1.2.3\n",
            "gitlabci",
            "docker:org/widget",
        ),
        (
            ".circleci/config.yml",
            "jobs:\n  build:\n    docker:\n      - image: org/widget:1.2.3\n",
            "circleci",
            "docker:org/widget",
        ),
        (
            "deploy.yaml",
            "kind: Deployment\nspec:\n  template:\n    spec:\n      containers:\n      - name: example\n        image: org/widget:1.2.3\n",
            "kubernetes",
            "docker:org/widget",
        ),
        (
            "example.yaml",
            "kind: Pod\nspec:\n  initContainers:\n    - image: org/widget:1.2.3\n",
            "kubernetes",
            "docker:org/widget",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    for (file, content) in [
        (
            "example.yaml",
            "kind: ConfigMap\nspec:\n  containers:\n    - image: org/widget:1.2.3\n",
        ),
        (
            ".gitlab-ci.yml",
            "build:\n  script: |\n    image: org/widget:1.2.3\n",
        ),
        (
            "build.gradle",
            "dependencies {\n  /*\n  api 'org:widget:1.2.3'\n  */\n}\n",
        ),
    ] {
        assert!(extract(file, content)?.is_empty());
    }
    Ok(())
}

#[test]
fn deployment_tags_respect_registry_rewrites_and_digests() -> Result<(), String> {
    roundtrip(
        "kustomization.yaml",
        "images:\n- name: foo\n  newName: registry.example/org/widget\n  newTag: 'v1.2.3'\n",
        "kustomize",
        "docker:registry.example/org/widget",
    )?;
    assert!(
        extract(
            "Kustomization",
            "images:\n- name: foo\n  newTag: 1.2.3\n  digest: sha256:demo\n"
        )?
        .is_empty()
    );
    roundtrip(
        ".drone.yml",
        "steps:\n- name: build\n  image: org/widget:1.2.3\n",
        "droneci",
        "docker:org/widget",
    )?;
    roundtrip(
        ".woodpecker.yml",
        "steps:\n  build:\n    image: org/widget:1.2.3\n",
        "woodpecker",
        "docker:org/widget",
    )?;
    Ok(())
}

#[test]
fn catalog_and_alias_support() -> Result<(), String> {
    roundtrip(
        "package.json",
        r#"{"dependencies":{"widget-alias":"npm:@org/widget@^1.2.3"}}"#,
        "npm",
        "npm:@org/widget",
    )?;
    roundtrip(
        "pnpm-workspace.yaml",
        "catalog:\n  '@org/widget': '^1.2.3' # pinned\n",
        "npm",
        "npm:@org/widget",
    )?;
    roundtrip(
        "pnpm-workspace.yaml",
        "catalogs:\n  stable:\n    widget: '~1.2.3'\n",
        "npm",
        "npm:widget",
    )?;
    assert!(
        extract(
            "pnpm-workspace.yaml",
            "catalog:\n  foo: workspace:*\npackages:\n  - foo\n"
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn managed_tools_under_mise_and_bazel() -> Result<(), String> {
    roundtrip(
        ".mise.toml",
        "[tools]\nnode='1.2.3'\nrust='stable'\n",
        "mise",
        "node-version:node",
    )?;
    roundtrip(
        ".bazelversion",
        "1.2.3\n",
        "bazelversion",
        "github-releases:bazelbuild/bazel",
    )?;
    Ok(())
}

#[test]
fn script_managers_reject_dynamic_or_alternate_sources() -> Result<(), String> {
    for (file, source) in [
        (
            "build.sbt",
            r#"libraryDependencies += "org" %% "name" % "1.2.3""#,
        ),
        ("sample.gemspec", "spec.add_dependency 'widget', VERSION"),
        (
            "Podfile",
            "pod 'App', :git => 'https://example.org', :tag => '1.2.3'",
        ),
        ("mix.exs", r#"{:widget, "1.2.3", git: "local"}"#),
        (
            "Package.swift",
            r#".package(url: "https://example.org/owner/pkg", exact: "1.2.3")"#,
        ),
        (
            "MODULE.bazel",
            r#"# bazel_dep(name = "x", version = "1.2.3")"#,
        ),
    ] {
        assert!(extract(file, source)?.is_empty(), "{file}");
    }
    Ok(())
}

#[test]
fn bazel_pod_and_hex_versions_filter_unavailable_releases() -> Result<(), String> {
    use renovo::registry::releases;
    for (name, body) in [
        (
            "bazel",
            r#"{"versions":["1.2.3","1.2.4"],"yanked_versions":{"1.2.4":"withdrawn"}}"#,
        ),
        (
            "hex",
            r#"{"releases":[{"version":"1.2.3","retirement":null},{"version":"1.2.4","retirement":{"reason":"other"}}]}"#,
        ),
        ("pod", r#"{"versions":[{"name":"1.2.3"}]}"#),
    ] {
        assert_eq!(releases(name, body.as_bytes())?, ["1.2.3"]);
        assert!(releases(name, br#"{"versions":[{}],"releases":[{}]}"#).is_err());
    }
    Ok(())
}

#[test]
fn package_imports_and_strict_conan_sections() -> Result<(), String> {
    roundtrip(
        "deno.json",
        r#"{"imports":{"widget":"npm:@org/widget@^1.2.3","file":"./local.ts","url":"https://example.org","bare":"2.3.4"}}"#,
        "deno",
        "npm:@org/widget",
    )?;
    roundtrip(
        "conanfile.txt",
        "[tool_requires]\r\nwidget/1.2.3\r\nx/1.0.0@org/testing\r\n[options]\r\na/2.3.4\r\n",
        "conan",
        "conan:widget",
    )?;
    assert!(extract("other/manifest.json", r#"{"dependencies":{"foo":"1.2.3"}}"#)?.is_empty());
    assert!(
        extract(
            "project/build.properties",
            "sbt.version=1.2.3\nsbt.version=3.2.1"
        )?
        .is_empty()
    );
    assert_eq!(
        renovo::registry::releases(
            "jsr",
            br#"{"versions":{"1.2.3":{},"2.4.5":{"yanked":true}}}"#
        )?,
        ["1.2.3"]
    );
    assert_eq!(
        renovo::registry::releases("unity3d", br#"{"versions":{"1.2.3":{"version":"1.2.3"}}}"#)?,
        ["1.2.3"]
    );
    Ok(())
}

#[test]
fn chart_releases_and_galaxy_lists_are_scoped() -> Result<(), String> {
    roundtrip(
        "helmfile.yaml",
        "releases:\n  - name: my-alias\n    chart: repo/chart\n    version: 1.2.3\n    values:\n      - version: 2.0.0\n  - chart: ./local\n    version: 2.0.0\n",
        "helmfile",
        "helm:chart",
    )?;
    roundtrip(
        "requirements.yml",
        "collections:\n  - name: org.sample\n    version: '1.2.3'\n  - name: org.local\n    version: '2.0.0'\n    source: file\n",
        "ansible-galaxy",
        "galaxy-collection:org.sample",
    )?;
    roundtrip(
        "roles/requirements.yml",
        "roles:\n- name: org.sample\n  version: 1.2.3\n",
        "ansible-galaxy",
        "galaxy:org.sample",
    )?;
    assert!(
        extract(
            "requirements.yml",
            "collections:\n- name: a.b\n  version: 1.2.3\n  version: 1.2.4\n"
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn ci_image_scope_and_clojure_dynamic_versions() -> Result<(), String> {
    roundtrip(
        ".github/workflows/ci.yml",
        "jobs:\n  test:\n    services:\n      db:\n        image: org/db:1.2.3\n    steps:\n      - run: |\n          image: org/test:2.0.0\n",
        "github-actions",
        "docker:org/db",
    )?;
    roundtrip(
        "bitbucket-pipelines.yml",
        "definitions:\n  services:\n    db:\n      image: org/db:1.2.3\n",
        "bitbucket-pipelines",
        "docker:org/db",
    )?;
    assert!(extract("deps.edn", r#"widget/tool {:git/tag "1.2.3"}"#)?.is_empty());
    assert!(extract("project.clj", r#"[widget/tool ~version]"#)?.is_empty());
    Ok(())
}

#[test]
fn skip_ambiguous_configuration_or_interpolated_pins() -> Result<(), String> {
    for (path, text) in [
        (
            ".scalafmt.conf",
            "version = \"1.2.3\"\nversion = \"1.4.0\"\n",
        ),
        ("paket.dependencies", "nuget Widget >= 1.2.3"),
        (".fvmrc", r#"{"flutter":"1.2.3","flavors":{"dev":"1.4.5"}}"#),
        (".bun-version", "latest"),
        (
            "script.main.kts",
            r#"@file:DependsOn("org.example:widget:$version")"#,
        ),
    ] {
        assert!(extract(path, text)?.is_empty(), "{path}");
    }
    Ok(())
}

#[test]
fn explicit_package_tables_and_quadlet_images() -> Result<(), String> {
    roundtrip(
        "gleam.toml",
        "[dependencies]\nfoo={path='../foo'}\n[dev-dependencies]\nwidget='1.2.3'\n",
        "gleam",
        "hex:widget",
    )?;
    roundtrip(
        "pixi.toml",
        "[host-dependencies]\nfoo='==1.2.3'\n[pypi-dependencies]\nfoo='==2.0.0'\n",
        "pixi",
        "conda:foo",
    )?;
    roundtrip(
        "sample.container",
        "[Container]\nImage=example.org:5000/org/app:v1.2.3\n[Service]\nImage=org/old:2.0.0\n",
        "quadlet",
        "docker:example.org:5000/org/app",
    )?;
    assert!(
        extract(
            "sample.container",
            "[Container]\nImage=x:1.0.0\nImage=x:2.0.0\n"
        )?
        .is_empty()
    );
    assert!(
        extract(
            ".tflint.hcl",
            r#"plugin "app" {source="example.org/org/app" version="1.2.3"}"#
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn ignore_derived_or_alternate_sources() -> Result<(), String> {
    // The pinned source requires the compiler version; an incomplete
    // application document cannot be counted as a real Elm manifest.
    assert!(
        extract(
            "elm.json",
            r#"{"type":"application","test-dependencies":{"direct":{"org/widget":"1.2.3"}}}"#
        )?
        .is_empty()
    );
    let elm = r#"{"type":"application","elm-version":"0.19.1","test-dependencies":{"direct":{"org/widget":"1.2.3"},"indirect":{"other/lib":"2.0.0"}}}"#;
    let rows = extract("elm.json", elm)?;
    assert_eq!(rows.len(), 3);
    let dep = rows
        .iter()
        .find(|dep| dep.name == "org/widget")
        .unwrap()
        .clone();
    let update = Update {
        dep,
        next: "1.4.5".into(),
    };
    assert_eq!(edit(elm, &update)?, elm.replace("1.2.3", "1.4.5"));
    roundtrip(
        "Project.toml",
        "[deps]\nWidget='00000000-0000-4000-8000-000000000001'\n[sources]\nWidget={path='widget'}\n[compat]\nWidget='2.0.0'\njulia='1.2.3'\n",
        "julia",
        "julia:julia",
    )?;
    assert!(extract("Puppetfile", "mod 'foo-bar', :git => 'local'")?.is_empty());
    assert!(extract("Mintfile", "owner/tool@main")?.is_empty());
    assert!(extract(".prototools", "node='latest'")?.is_empty());
    Ok(())
}

#[test]
fn scope_ci_image_references_to_supported_paths() -> Result<(), String> {
    roundtrip(
        "devcontainer.json",
        r#"{"image":"org/app:1.2.3","other":{"image":"org/app:2.0.0"}}"#,
        "devcontainer",
        "docker:org/app",
    )?;
    roundtrip(
        "cloudbuild.yml",
        "steps:\n- name: org/tool:1.2.3\n  args:\n    - name: org/other:2.0.0\n",
        "cloudbuild",
        "docker:org/tool",
    )?;
    roundtrip(
        "azure-pipelines.yml",
        "jobs:\n- job: Build\n  container: org/tool:1.2.3\n",
        "azure-pipelines",
        "docker:org/tool",
    )?;
    roundtrip(
        "task.yml",
        "kind: Task\nspec:\n  steps:\n    - name: build\n      image: org/tool:1.2.3\n---\nkind: Other\nspec:\n  steps:\n    - image: org/other:2.0.0\n",
        "tekton",
        "docker:org/tool",
    )?;
    Ok(())
}

#[test]
fn narrow_source_grammars_leave_dynamic_values_untouched() -> Result<(), String> {
    roundtrip(
        "setup.cfg",
        "[options.extras_require]\ntest =\n   foo==1.2.3\n[metadata]\nother =\n   bar==2.0.0\n",
        "setup-cfg",
        "pypi:foo",
    )?;
    roundtrip(
        "requirements/test.in",
        "-r requirements.in\nfoo[bar]==1.2.3\n",
        "pip-compile",
        "pypi:foo",
    )?;
    assert!(extract("cpanfile", "requires 'Example', $version;")?.is_empty());
    assert!(extract("doc.typ", r#"#import "@local/widget:1.2.3": *"#)?.is_empty());
    assert!(extract("rebar.config", r#"{foo, {git, "url", {tag,"1.2.3"}}}"#)?.is_empty());
    Ok(())
}

#[test]
fn embedded_dependencies_and_project_includes() -> Result<(), String> {
    roundtrip(
        "app.py",
        "#!/usr/bin/env python3\n# /// script\n# dependencies = [\n#   'tool==1.2.3',\n# ]\n# ///\nprint('hello')\n",
        "pep723",
        "pypi:tool",
    )?;
    assert!(extract("script.py", "# /// script\n# dependencies=[]").is_err());
    assert!(extract("test.py", "dependencies=['tool==1.2.3']")?.is_empty());
    roundtrip(
        ".gitlab-ci.yml",
        "include:\n - project: org/group/pipeline\n   ref: v1.2.3\n   file: test.yml\n",
        "gitlabci-include",
        "gitlab-tags:org/group/pipeline",
    )?;
    roundtrip(
        ".travis.yml",
        "node_js: '1.2.3'\nscript:\n  - '2.3.4'\n",
        "travis",
        "node-version:node",
    )?;
    assert!(
        extract(
            "provider.yaml",
            "kind: Provider\nspec:\n  package: org/provider:1.2.3\n"
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn short_tags_require_matching_precision_and_an_actual_release() -> Result<(), String> {
    use renovo::planner;
    for (file, body, current, next, wrong) in [
        ("Dockerfile", "FROM node:20 AS build\n", "20", "22", "22.1"),
        (
            "compose.yaml",
            "services:\n  web:\n    image: org/image:v3.2\n",
            "v3.2",
            "v3.3",
            "3.3.0",
        ),
        (
            ".github/workflows/test.yml",
            "jobs:\n  test:\n    steps:\n      - uses: org/action@v4\n",
            "v4",
            "v5",
            "v5.0",
        ),
        (".nvmrc", "v20\n", "v20", "v22", "22"),
        (".python-version", "3.12\n", "3.12", "3.13", "3"),
        (".tool-versions", "node 20\n", "20", "22", "v22"),
        (
            ".mise.toml",
            "[tools]\npython='3.12'\n",
            "3.12",
            "3.13",
            "3.13.1",
        ),
        (
            "devcontainer.json",
            r#"{"image":"org/db:15"}"#,
            "15",
            "16",
            "17.2",
        ),
    ] {
        let deps = extract(file, body)?;
        assert_eq!(deps.len(), 1, "{file}");
        let dep = &deps[0];
        assert_eq!(dep.current, current);
        let key = format!("{}:{}", dep.datasource, dep.name);
        let releases = std::collections::BTreeMap::from([(
            key,
            vec![
                next.to_owned(),
                wrong.to_owned(),
                "99.99.99".into(),
                "3.9".into(),
            ],
        )]);
        let groups = planner::plan("{versioning:'loose'}", &deps, &releases)?;
        assert_eq!(groups.len(), 1, "{file}");
        let update = &groups[0].updates[0];
        assert_eq!(update.next, next, "{file}");
        assert_eq!(edit(body, update)?, body.replace(current, next));
        for bad in [wrong, "01", "1.02", "1.2.3", "latest"] {
            assert!(
                edit(
                    body,
                    &Update {
                        dep: dep.clone(),
                        next: bad.into()
                    }
                )
                .is_err(),
                "{file}: {bad}"
            );
        }
    }
    // Docker treats e3 as an attached prerelease marker, never an exponent.
    let deps = extract("Dockerfile", "FROM node:1e3\n")?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].current, "1e3");
    let releases = std::collections::BTreeMap::from([("docker:node".into(), vec!["1".into()])]);
    assert!(planner::plan("{versioning:'loose'}", &deps, &releases)?.is_empty());
    let groups = planner::plan("{versioning:'docker'}", &deps, &releases)?;
    assert_eq!(groups[0].updates[0].next, "1");
    let extended = extract("Dockerfile", "FROM node:1.2.3.4.5\n")?;
    assert_eq!(extended.len(), 1);
    assert_eq!(extended[0].current, "1.2.3.4.5");
    for tag in ["1..2", "latest", "v2-", "1e+3"] {
        assert!(
            extract("Dockerfile", &format!("FROM node:{tag}\n"))?.is_empty(),
            "{tag}"
        );
    }
    assert!(extract("package.json", r#"{"dependencies":{"foo":"2"}}"#)?.is_empty());
    Ok(())
}

#[test]
fn maven_wrapper_requires_matching_unhashed_official_archive() -> Result<(), String> {
    let file = ".mvn/wrapper/maven-wrapper.properties";
    let value = "distributionUrl=https://repo.maven.apache.org/maven2/org/apache/maven/apache-maven/1.2.3/apache-maven-1.2.3-bin.zip\n";
    roundtrip(
        file,
        value,
        "maven-wrapper",
        "maven:org.apache.maven:apache-maven",
    )?;
    for malformed in [
        value.replacen("1.2.3", "1.2.4", 1),
        value.replace("repo.maven.apache.org", "mirror.example"),
        format!("{value}distributionSha256Sum=placeholder\n"),
    ] {
        assert!(extract(file, &malformed)?.is_empty());
    }
    assert!(extract(file, &value.repeat(2)).is_err());
    Ok(())
}

#[test]
fn alternatives_to_fixed_dependency_versions_are_ignored() -> Result<(), String> {
    for (path, text) in [
        (
            "ivy.xml",
            r#"<ivy-module><dependencies><dependency org="org" name="foo" rev="1.2.3" revConstraint="latest"/></dependencies></ivy-module>"#,
        ),
        ("sample.cabal", "  build-depends: base >= 1.2.3"),
        (
            "build.cake",
            "#addin nuget:?package=Example&version=1.2.3&prerelease",
        ),
        ("plugins.txt", "foo:1.2.3"),
    ] {
        assert!(extract(path, text)?.is_empty(), "{path}");
    }
    Ok(())
}

#[test]
fn deployments_reject_ambiguous_yaml_and_unrelated_resources() -> Result<(), String> {
    roundtrip(
        "values.yml",
        "image:\n  repository: org/tool\n  tag: '1.2.3'\n  pullPolicy: Always\n",
        "helm-values",
        "docker:org/tool",
    )?;
    for (path, content) in [
        (
            "values.yaml",
            "image:\n  repository: org/widget\n  tag: 1.2.3\n  digest: sha256:abc\n",
        ),
        (
            "values.yaml",
            "image:\n  repository: org/widget\nimage:\n  tag: 1.2.3\n",
        ),
        (
            "values.yaml",
            "image:\n  repository: org/widget\n---\nimage:\n  tag: 1.2.3\n",
        ),
        (
            "app.yaml",
            "apiVersion: other/v1\nkind: Application\nspec:\n  source:\n    chart: widget\n    targetRevision: 1.2.3\n",
        ),
        ("fleet.yaml", "helm:\n  chart: ./local\n  version: 1.2.3\n"),
        (
            ".bazeliskrc",
            "USE_BAZEL_VERSION=1.2.3\nBAZELISK_VERIFY_SHA256=placeholder\n",
        ),
    ] {
        assert!(extract(path, content)?.is_empty(), "{path}");
    }
    Ok(())
}

#[test]
fn hosted_source_references_do_not_cross_entries() -> Result<(), String> {
    roundtrip(
        "renovate.json",
        r#"{"extends":["config:recommended","github>org/presets#v1.2.3"],"packageRules":[{"extends":["github>org/other#v1.0.0"]}]}"#,
        "renovate-config",
        "github-tags:org/presets",
    )?;
    roundtrip(
        "jsonnetfile.json",
        r#"{"dependencies":[{"source":{"local":{"directory":"foo"}},"version":"2.0.0"},{"source":{"git":{"remote":"https://github.com/org/lib.git"}},"version":"v1.2.3"}]}"#,
        "jsonnet-bundler",
        "github-tags:org/lib",
    )?;
    assert!(
        extract(
            "project.yml",
            "packages:\n  One:\n    url: https://github.com/org/foo\n  Two:\n    from: 1.2.3\n"
        )?
        .is_empty()
    );
    assert!(
        extract(
            "project.toml",
            "[[io.buildpacks.group]]\nuri='docker://org/widget:1.2.3@sha256:abc'\n"
        )?
        .is_empty()
    );
    assert!(
        extract(
            ".buildkite/pipeline.yml",
            "steps:\n  - command: |\n      - docker#v1.2.3:\n"
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn repository_sources_skip_checksums_and_expressions() -> Result<(), String> {
    for (file, text) in [
        (
            "index.html",
            r#"<script src="https://unpkg.com/widget@1.2.3/app.js" integrity="synthetic"></script>"#,
        ),
        (
            "setup.py",
            "install_requires = [\n  'widget==1.2.3',\n  *other,\n]\n",
        ),
        (
            "WORKSPACE",
            r#"git_repository(name = "widget", remote = "https://github.com/org/lib.git", commit = "1.2.3")"#,
        ),
        (
            "terragrunt.hcl",
            r#"terraform {source = "git::https://github.com/org/lib.git?ref=${local.version}"}"#,
        ),
        (
            "main.bicep",
            "module app 'br:example.org/org/widget:latest' = {\n}\n",
        ),
    ] {
        assert!(extract(file, text)?.is_empty(), "{file}");
    }
    Ok(())
}

#[test]
fn nested_manifest_sources_are_not_confused_with_matching_literals() -> Result<(), String> {
    roundtrip(
        "smithy-build.json",
        r#"{"other":{"dependencies":["org:foo:2.0.0"]},"maven":{"dependencies":["org:foo:1.2.3","org:bar:latest"]}}"#,
        "smithy",
        "maven:org:foo",
    )?;
    roundtrip(
        "roles/app/tasks/main.yml",
        "- name: Test\n  community.docker.docker_container:\n    name: app\n    image: org/app:1.2.3\n",
        "ansible",
        "docker:org/app",
    )?;
    assert!(extract("tasks/main.yml", "- debug:\n    image: org/tool:1.2.3\n")?.is_empty());
    assert!(extract("runtime.txt", "python-stable\n")?.is_empty());
    assert!(
        extract(
            "lib.ts",
            r#"import widget from "https://example.org/npm/widget@1.2.3/app.js";"#
        )?
        .is_empty()
    );
    Ok(())
}

#[test]
fn step_and_pack_registry_contracts() -> Result<(), String> {
    roundtrip(
        ".circleci/config.yml",
        "orbs:\n  app: example/orb@1.2.3\njobs:\n  app: example/test@1.0.0\n",
        "circleci",
        "orb:example/orb",
    )?;
    roundtrip(
        "project.toml",
        "[[io.buildpacks.group]]\nid='example/pack'\nversion='1.2.3'\n",
        "buildpacks",
        "buildpacks-registry:example/pack",
    )?;
    let pages: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/registry-matrix.json"))
            .map_err(|e| e.to_string())?;
    for (source, package) in [
        ("orb", "example/orb"),
        ("buildpacks-registry", "example/pack"),
        ("bitrise", "widget"),
    ] {
        let page = pages[source].to_string();
        assert_eq!(
            renovo::registry::releases_for(source, package, page.as_bytes())?,
            ["1.4.5"]
        );
        assert!(renovo::registry::releases_for(source, "other", page.as_bytes()).is_err());
    }
    Ok(())
}

#[test]
fn preserve_target_selectors_and_reject_docker_flavor_switches() -> Result<(), String> {
    roundtrip(
        "Dockerfile.build",
        "FROM --platform=$BUILDPLATFORM registry.example:5000/org/app:1.2.3 AS build\n",
        "dockerfile",
        "docker:registry.example:5000/org/app",
    )?;
    roundtrip(
        "test.Containerfile",
        "FROM --platform=linux/arm64 org/tool:1.2.3\n",
        "dockerfile",
        "docker:org/tool",
    )?;
    roundtrip(
        "Cargo.toml",
        "[target.'cfg(windows)'.dependencies]\nalias={package='widget',version='^1.2.3'}\nlocal={version='2.0.0',path='../foo'}\n",
        "cargo",
        "crate:widget",
    )?;
    for path in ["Dockerfile", "Dockerfile.dev"] {
        for tag in [
            "1.2.3-",
            "v1.2.3-slim/other",
            "1.2.3+meta",
            "1.2.3@sha256:abc",
        ] {
            assert!(
                extract(path, &format!("FROM org/example:{tag}\n"))?.is_empty(),
                "{path}: {tag}"
            );
        }
    }
    let source = "services:\n  app:\n    image: org/app:1.2.3\n";
    let dep = extract("compose.yaml", source)?
        .pop()
        .ok_or("missing image")?;
    assert!(
        edit(
            source,
            &Update {
                dep,
                next: "1.3.0-alpine".into()
            }
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn preserve_exact_docker_suffix_in_all_edits() -> Result<(), String> {
    use renovo::planner;
    for (file, source, current, next) in [
        (
            "Dockerfile",
            "FROM org/widget:1.2.3-alpine3.20\n",
            "1.2.3-alpine3.20",
            "1.3.0-alpine3.20",
        ),
        (
            "compose.yaml",
            "services:\n  app:\n    image: org/widget:v2.1-slim\n",
            "v2.1-slim",
            "v2.2-slim",
        ),
        (
            "values.yaml",
            "image:\n  repository: org/widget\n  tag: '18-bookworm_slim'\n",
            "18-bookworm_slim",
            "19-bookworm_slim",
        ),
    ] {
        let deps = extract(file, source)?;
        assert_eq!(deps.len(), 1, "{file}");
        let releases = std::collections::BTreeMap::from([(
            "docker:org/widget".to_string(),
            vec![
                next.to_owned(),
                "99.0.0".into(),
                "v99.0-stretch".into(),
                "99-bookworm".into(),
            ],
        )]);
        let groups = planner::plan("{versioning:'docker'}", &deps, &releases)?;
        assert_eq!(groups.len(), 1, "{file}");
        let update = &groups[0].updates[0];
        assert_eq!(update.next, next);
        assert_eq!(edit(source, update)?, source.replace(current, next));
        for bad in [
            "99.0.0",
            "v99.0-stretch",
            "99-bookworm",
            "1.3.0-alpine3.21",
            "v2.3-slim@sha256:abc",
            "99-slim",
        ] {
            assert!(
                edit(
                    source,
                    &Update {
                        dep: deps[0].clone(),
                        next: bad.into()
                    }
                )
                .is_err(),
                "{file} {bad}"
            );
        }
    }
    Ok(())
}

#[test]
fn deployment_entries_preserve_boundaries_and_lock_metadata() -> Result<(), String> {
    roundtrip(
        "desired-state.yaml",
        "apps:\n  one:\n    version: 1.2.3\n    chart: org/widget\n  two:\n    chart: org/other\n    version: 2.0.0\n    enabled: false\n",
        "helmsman",
        "helm:widget",
    )?;
    assert!(
        extract(
            "desired-state.yml",
            "apps:\n  one:\n    chart: org/widget\n  two:\n    version: 1.2.3\n"
        )?
        .is_empty()
    );
    assert!(
        extract(
            "flake.nix",
            r#"inputs.widget.url = "github:org/widget/main";"#
        )?
        .is_empty()
    );
    assert!(extract("vendir.yml","kind: Config\ndirectories:\n- path: lib\n  contents:\n  - path: app\n    image:\n      url: org/app:1.2.3\n")?.is_empty());
    Ok(())
}

#[test]
fn qualified_package_references_are_scoped() -> Result<(), String> {
    roundtrip(
        "devbox.json",
        r#"{"packages":["widget@1.2.3","other@latest","github:org/widget"]}"#,
        "devbox",
        "devbox:widget",
    )?;
    roundtrip(
        "apm.yml",
        "devDependencies:\n  apm:\n    - org/tool#v1.2.3 # pin\n    - org/widget#main\n",
        "apm",
        "github-tags:org/tool",
    )?;
    roundtrip(
        ".vela.yml",
        "stages:\n  ci:\n    steps:\n      - name: Build\n        image: org/app:1.2.3\n",
        "velaci",
        "docker:org/app",
    )?;
    assert!(
        extract(
            "package.js",
            "Npm.depends({\n 'foo': '1.2.3',\n ...other\n});\n"
        )?
        .is_empty()
    );
    assert!(extract("pkg.yml","apiVersion: packages.glasskube.dev/v1alpha1\nkind: Other\nspec:\n  packageInfo:\n    name: widget\n    version: v1.2.3\n")?.is_empty());
    Ok(())
}

#[test]
fn exact_bundle_catalog_and_component_guards() -> Result<(), String> {
    roundtrip(
        "src/main/features/demo.json",
        r#"{"bundles":["org:widget:1.2.3",{"id":"org:other:latest"}]}"#,
        "osgi",
        "maven:org:widget",
    )?;
    assert!(
        extract(
            "src/main/features/demo.json",
            r#"{"feature-resource-version":"2.0","bundles":["org:widget:1.2.3"]}"#
        )?
        .is_empty()
    );
    let mixed = extract(
        "package.json",
        r#"{"catalog":{"widget":"^1.2.3"},"dependencies":{"other":"1.2.3","widget":"catalog:"}}"#,
    )?;
    assert_eq!(
        mixed.iter().map(|d| d.manager.as_str()).collect::<Vec<_>>(),
        ["bun", "npm"]
    );
    let body = "receivers:\n  - gomod: example.org/tool v1.2.3\n";
    let dep = extract("builder.yml", body)?
        .pop()
        .ok_or("missing collector component")?;
    assert!(
        edit(
            body,
            &Update {
                dep: dep.clone(),
                next: "v2.0.0".into()
            }
        )
        .is_err()
    );
    let releases = std::collections::BTreeMap::from([(
        "go:example.org/tool".to_owned(),
        vec!["v2.0.0".into()],
    )]);
    assert!(renovo::planner::plan("{}", &[dep], &releases)?.is_empty());
    Ok(())
}
