//! Audit the closed lookup policy against real extraction without network access.
#[path = "support/clean_exec.rs"]
mod clean_exec;
use renovo::{
    Dependency,
    isolation::{Denied, lookup},
    providers,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn dependencies() -> Vec<Dependency> {
    let matrix: Value =
        serde_json::from_str(include_str!("../fixtures/provider-matrix.json")).unwrap();
    let mut dependencies = Vec::new();
    let mut read = |file: &str, text: &str| {
        let mut extracted = providers::extract(file, text).unwrap();
        assert_eq!(extracted.len(), 1, "expected one pin in {file}");
        dependencies.append(&mut extracted);
    };
    for (file, content) in matrix["files"].as_object().unwrap() {
        read(file, content.as_str().unwrap());
    }
    read(
        "requirements.yml",
        "roles:\n  - name: org.role\n    version: 1.2.3\n",
    );
    read(
        ".github/workflows/build.yml",
        "jobs:\n  build:\n    container: org/image:1.2.3\n",
    );
    read(
        ".github/workflows/test.yml",
        "jobs:\n  test:\n    runs-on: ubuntu-22.04\n",
    );
    read("deno.json", r#"{"imports":{"widget":"npm:widget@1.2.3"}}"#);
    read(
        "example.tf",
        r#"terraform {
  required_providers {
    aws = {
      source = "hashicorp/aws"
      version = "1.2.3"
    }
  }
}
"#,
    );
    read(".circleci/config.yml", "orbs:\n  demo: example/orb@1.2.3\n");
    read(
        "project.toml",
        "[[io.buildpacks.group]]\nid='example/pack'\nversion='1.2.3'\n",
    );
    read("Project.toml", "[compat]\njulia='1.2.3'\n");
    read("go.mod", "go 1.24\ntoolchain go1.25.1\n");
    for tool in ["node", "python", "ruby", "bun", "terraform", "rust", "go"] {
        read(".tool-versions", &format!("{tool} 1.2.3\n"));
        read(".prototools", &format!("{tool} = '1.2.3'\n"));
        read(".mise.toml", &format!("[tools]\n{tool} = '1.2.3'\n"));
    }
    // A schema-valid Elm application also has its separate compiler lookup.
    dependencies.extend(providers::extract("elm.json", r#"{"type":"application","elm-version":"0.19.1","dependencies":{"direct":{"elm/core":"1.0.5"}}}"#).unwrap().into_iter().filter(|dep| dep.datasource == "elm-package"));
    dependencies
}

fn request(dep: &Dependency) -> Value {
    let workspace = dep.file.rsplit_once('/').map_or(".", |(dir, _)| dir);
    let scope = json!({
        "repository":"example/sample",
        "workspace":workspace,
        "manager":dep.manager,
        "datasource":dep.datasource,
        "package":dep.name
    });
    json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/releases","mode":"public","ttl_seconds":30}})
}

fn check(message: &Value) -> Result<(), Denied> {
    lookup::check(serde_json::to_vec(message).unwrap().as_slice())
}

#[test]
fn compiled_routes_equal_the_extracted_matrix_and_secondary_routes() {
    let deps = dependencies();
    let expected: BTreeSet<_> = deps
        .iter()
        .map(|dep| (dep.manager.as_str(), dep.datasource.as_str()))
        .collect();
    assert_eq!(lookup::PAIRS, expected.into_iter().collect::<Vec<_>>());
}

#[test]
fn every_lookup_checks_all_five_scope_fields_even_for_public_reads() {
    for dep in dependencies() {
        let mut message = request(&dep);
        let route = |m: &Value| lookup::check_route(m.to_string().as_bytes());
        assert_eq!(route(&message), Ok(()));
        assert_eq!(
            check(&message),
            Ok(()),
            "{} {}",
            dep.manager,
            dep.datasource
        );
        for field in [
            "repository",
            "workspace",
            "manager",
            "datasource",
            "package",
        ] {
            let old = message["job"][field].take();
            message["job"][field] = "different-scope".into();
            assert_eq!(check(&message), Err(Denied::OutsideJob));
            assert_eq!(route(&message), Err(Denied::OutsideJob));
            message["job"][field] = old;
        }
        message["grant"]["mode"] = "bearer".into();
        assert_eq!(route(&message), Ok(()));
        assert_eq!(check(&message), Err(Denied::InvalidCredential));
        message["bearer"] = "synthetic-local-value".into();
        assert_eq!(check(&message), Ok(()));
        assert!(route(&message).is_err());
        message["grant"]["scope"]["package"] = "different-package".into();
        assert_eq!(check(&message), Err(Denied::OutsideJob));
    }
}

#[test]
fn runtime_and_package_catalogs_preserve_real_extraction_keys() {
    let mut seen = BTreeSet::new();
    for dep in dependencies() {
        let (endpoint, wrong) = match dep.datasource.as_str() {
            "python-version" => (
                "https://api.github.com/repos/python/cpython/tags".to_owned(),
                "https://api.github.com/repos/ruby/ruby/tags",
            ),
            "ruby-version" => (
                "https://api.github.com/repos/ruby/ruby/tags".to_owned(),
                "https://api.github.com/repos/rust-lang/rust/tags",
            ),
            "rust" => (
                "https://api.github.com/repos/rust-lang/rust/tags".to_owned(),
                "https://api.github.com/repos/python/cpython/tags",
            ),
            "gradle-version" => (
                "https://services.gradle.org/versions/all".to_owned(),
                "https://services.gradle.org/distributions/gradle-1.2.3-bin.zip",
            ),
            "bazel" => (
                format!("https://bcr.bazel.build/modules/{}/metadata.json", dep.name),
                "https://bcr.bazel.build/modules/widget/1.2.3/source.json",
            ),
            "node-version" => {
                assert_eq!(dep.name, "node");
                (
                    "https://nodejs.org/dist/index.json".to_owned(),
                    "https://nodejs.org/download/nightly/index.json",
                )
            }
            "jsr" => (
                format!("https://jsr.io/{}/meta.json", dep.name),
                "https://jsr.io/@example/foo/1.2.3_meta.json",
            ),
            "elm-package" => (
                format!(
                    "https://package.elm-lang.org/packages/{}/releases.json",
                    dep.name
                ),
                "https://package.elm-lang.org/all-packages",
            ),
            "hackage" => (
                format!("https://hackage.haskell.org/package/{}.json", dep.name),
                "https://hackage.haskell.org/package/widget/revisions.json",
            ),
            "conda" => (
                format!("https://api.anaconda.org/package/conda-forge/{}", dep.name),
                "https://api.anaconda.org/release/conda-forge/widget/1.2.3",
            ),
            "hex" => (
                format!("https://hex.pm/api/packages/{}", dep.name),
                "https://hex.pm/api/packages/widget/releases/1.2.3",
            ),
            "clojure" => (
                format!("https://clojars.org/api/artifacts/{}", dep.name),
                "https://clojars.org/api/groups/example",
            ),
            "dart" => (
                format!("https://pub.dev/api/packages/{}", dep.name),
                "https://pub.dev/api/packages/foo/versions/1.2.3",
            ),
            _ => continue,
        };
        let mut input = request(&dep);
        for mode in ["public", "bearer"] {
            input["grant"]["mode"] = json!(mode);
            input["grant"]["endpoint"] = json!(endpoint);
            assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
            input["grant"]["endpoint"] = json!(wrong);
            assert_eq!(
                lookup::check_route(input.to_string().as_bytes()),
                Err(Denied::InvalidEndpoint)
            );
        }
        seen.insert((dep.manager, dep.datasource));
    }
    let expected: BTreeSet<_> = lookup::PAIRS
        .iter()
        .filter(|(_, source)| {
            matches!(
                *source,
                "node-version"
                    | "jsr"
                    | "dart"
                    | "elm-package"
                    | "hackage"
                    | "conda"
                    | "hex"
                    | "clojure"
                    | "python-version"
                    | "ruby-version"
                    | "rust"
                    | "gradle-version"
                    | "bazel"
            )
        })
        .map(|(manager, source)| (manager.to_string(), source.to_string()))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(seen, expected);
}

#[test]
fn julia_runtime_grants_exclude_general_packages_and_binaries() {
    let deps = dependencies();
    let runtime = deps.iter().find(|d| d.datasource == "julia").unwrap();
    let package = deps
        .iter()
        .find(|d| d.datasource == "julia-general-metadata")
        .unwrap();
    assert_eq!(runtime.name, "julia");
    for host in ["julialang-s3.julialang.org", "julialang2.s3.amazonaws.com"] {
        let endpoint = format!("https://{host}/bin/versions.json");
        let mut input = request(runtime);
        input["grant"]["endpoint"] = json!(endpoint);
        assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
        input["grant"]["mode"] = json!("bearer");
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
        input["grant"]["mode"] = json!("public");
        for invalid in [
            "bin/versions-schema.json",
            "bin/versions.json?all=1",
            "bin/linux/release.tar.gz",
        ] {
            input["grant"]["endpoint"] = json!(format!("https://{host}/{invalid}"));
            assert_eq!(
                lookup::check_route(input.to_string().as_bytes()),
                Err(Denied::InvalidEndpoint)
            );
        }
        let mut general = request(package);
        general["grant"]["endpoint"] = json!(endpoint);
        assert_eq!(
            lookup::check_route(general.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
}

#[test]
fn pod_subspec_grant_selects_the_public_root_overview_only() {
    let deps = dependencies();
    let dep = deps.iter().find(|d| d.datasource == "pod").unwrap();
    assert_eq!(dep.name, "Widget");
    let endpoint = "https://trunk.cocoapods.org/api/v1/pods/Widget";
    let mut input = request(dep);
    input["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for invalid in [
        "trunk.cocoapods.org/api/v1/pods/Widget/Core",
        "trunk.cocoapods.org/api/v1/pods/widget",
        "trunk.cocoapods.org/api/v1/pods/Widget/specs/latest",
        "trunk.cocoapods.org/api/v1/pods/Widget/owners",
        "trunk.cocoapods.org/api/v1/pods/Widget?name=Other",
        "cdn.cocoapods.org/api/v1/pods/Widget",
    ] {
        input["grant"]["endpoint"] = json!(format!("https://{invalid}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    input["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
}

#[test]
fn circleci_orb_grant_accepts_only_the_encoded_v3_filter() {
    let deps = dependencies();
    let dep = deps.iter().find(|d| d.datasource == "orb").unwrap();
    assert_eq!(dep.name, "example/orb");
    let endpoint = "https://circleci.com/api/v3/orb/packages?filter%5Bname%5D=example%2Forb";
    let mut input = request(dep);
    input["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for invalid in [
        "filter[name]=example/orb",
        "filter%5Bname%5D=example%2forb",
        "filter%5Bname%5D=other%2Forb",
        "filter%5Bname%5D=example%252Forb",
        "filter%5Bname%5D=example%2Forb&page=2",
        "filter%5Bname%5D=example%2Forb&filter%5Bname%5D=other%2Forb",
    ] {
        input["grant"]["endpoint"] = json!(format!(
            "https://circleci.com/api/v3/orb/packages?{invalid}"
        ));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    input["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
}

#[test]
fn devbox_grant_accepts_only_the_v2_name_query() {
    let deps = dependencies();
    let dep = deps.iter().find(|d| d.datasource == "devbox").unwrap();
    assert_eq!(dep.name, "widget");
    let endpoint = "https://www.nixsearch.com/v2/pkg?name=widget";
    let mut input = request(dep);
    input["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for invalid in [
        "www.nixsearch.com/pkg?name=widget",
        "www.nixsearch.com/v2/pkg?name=other",
        "www.nixsearch.com/v2/pkg?name=widget&name=other",
        "www.nixsearch.com/v2/pkg?name=%77idget",
        "www.nixsearch.com/v2/pkg",
        "www.nixsearch.com:8443/v2/pkg?name=widget",
        "www.nixsearch.com./v2/pkg?name=widget",
    ] {
        input["grant"]["endpoint"] = json!(format!("https://{invalid}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    input["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
}

#[test]
fn buildpack_and_glasskube_catalogs_exclude_artifact_and_manifest_urls() {
    let deps = dependencies();
    for (source, base, path, wrong) in [
        (
            "buildpacks-registry",
            "https://registry.buildpacks.io/api/v1/buildpacks/",
            "example/pack",
            ["other/pack", "example%2Fpack", "example/pack/1.2.3"],
        ),
        (
            "glasskube-packages",
            "https://packages.dl.glasskube.dev/packages/",
            "widget/versions.yaml",
            [
                "other/versions.yaml",
                "widget/versions.json",
                "widget/v1.2.3/package.yaml",
            ],
        ),
    ] {
        let mut input = request(deps.iter().find(|d| d.datasource == source).unwrap());
        input["grant"]["endpoint"] = json!(format!("{base}{path}"));
        assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
        for invalid in wrong {
            input["grant"]["endpoint"] = json!(format!("{base}{invalid}"));
            assert_eq!(
                lookup::check_route(input.to_string().as_bytes()),
                Err(Denied::InvalidEndpoint)
            );
        }
        input["grant"]["mode"] = json!("bearer");
        input["grant"]["endpoint"] = json!(format!("{base}{path}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
}

#[test]
fn galaxy_role_grants_keep_case_and_exclude_collection_routes() {
    let deps = dependencies();
    let dep = deps.iter().find(|d| d.datasource == "galaxy").unwrap();
    assert_eq!(dep.name, "org.role");
    let base = "https://galaxy.ansible.com/api/v1/roles/";
    let query = "owner__username=org&name=role";
    let mut input = request(dep);
    input["grant"]["endpoint"] = json!(format!("{base}?{query}"));
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for invalid in [
        "owner__username=Org&name=role",
        "owner__username=org&name=other",
        "owner__username=%6Frg&name=role",
        "owner__username=org&name=role&page=2",
        "owner__username=org&name=role&name=other",
        "name=role&owner__username=org",
    ] {
        input["grant"]["endpoint"] = json!(format!("{base}?{invalid}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    input["grant"]["endpoint"] = json!(format!("{base}?{query}"));
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
    let mut collection = request(
        deps.iter()
            .find(|d| d.datasource == "galaxy-collection")
            .unwrap(),
    );
    collection["grant"]["endpoint"] = json!(
        "https://galaxy.ansible.com/api/v3/plugin/ansible/content/published/collections/index/example/widget/versions/"
    );
    assert_eq!(
        lookup::check_route(collection.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
}

#[test]
fn puppetfile_module_grant_requires_exact_owner_and_projection() {
    let dep = dependencies()
        .into_iter()
        .find(|d| d.datasource == "puppet-forge")
        .unwrap();
    assert_eq!(dep.name, "org-widget");
    let mut input = request(&dep);
    let path = "v3/modules/org-widget?exclude_fields=current_release";
    let base = "https://forgeapi.puppet.com";
    input["grant"]["mode"] = json!("public");
    input["grant"]["endpoint"] = json!(format!("{base}/{path}"));
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for invalid in [
        "v3/modules/other-widget?exclude_fields=current_release",
        "v3/modules/org%2Dwidget?exclude_fields=current_release",
        "v3/modules/org-widget",
        "v3/modules/org-widget?exclude_fields=owner",
        "v3/modules/org-widget?exclude_fields=current_release&page=2",
        "v3/releases/org-widget-1.2.3?exclude_fields=current_release",
    ] {
        input["grant"]["endpoint"] = json!(format!("{base}/{invalid}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    input["grant"]["endpoint"] = json!(format!("{base}/{path}"));
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
    input["grant"]["endpoint"] = json!("https://mirror.example/modules/org-widget");
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
}

#[test]
fn fvm_selects_only_the_public_linux_release_catalog() {
    let dep = dependencies()
        .into_iter()
        .find(|d| d.datasource == "flutter-version")
        .unwrap();
    assert_eq!(dep.name, "flutter");
    let mut input = request(&dep);
    let catalog = "storage.googleapis.com/flutter_infra_release/releases/releases_linux.json";
    input["grant"]["mode"] = json!("public");
    input["grant"]["endpoint"] = json!(format!("https://{catalog}"));
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for invalid in [
        "storage.googleapis.com/flutter_infra_release/releases/releases_macos.json",
        "storage.googleapis.com/flutter_infra_release/releases/stable/archive.tar.xz",
        "storage.googleapis.com/other/releases/releases_linux.json",
        "storage.googleapis.com/%66lutter_infra_release/releases/releases_linux.json",
        "flutter_infra_release.storage.googleapis.com/releases/releases_linux.json",
        "storage.googleapis.com:8443/flutter_infra_release/releases/releases_linux.json",
    ] {
        input["grant"]["endpoint"] = json!(format!("https://{invalid}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    input["grant"]["endpoint"] = json!(format!("https://{catalog}"));
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
    let mut npm = request(
        &dependencies()
            .into_iter()
            .find(|d| d.datasource == "npm")
            .unwrap(),
    );
    npm["grant"]["mode"] = json!("bearer");
    npm["grant"]["endpoint"] =
        json!("https://storage.googleapis.com/flutter_infra_release/other.json");
    assert_eq!(
        lookup::check_route(npm.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
    npm["grant"]["endpoint"] = json!("https://storage.googleapis.com/example-mirror/other.json");
    assert_eq!(lookup::check_route(npm.to_string().as_bytes()), Ok(()));
}

#[test]
fn dotnet_sdk_requests_one_public_channel_document_only() {
    let dep = dependencies()
        .into_iter()
        .find(|d| d.datasource == "dotnet-version")
        .unwrap();
    assert_eq!(dep.name, "dotnet-sdk");
    let mut input = request(&dep);
    let base = "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata";
    input["grant"]["mode"] = json!("public");
    for channel in ["3.1", "6.0", "10.0"] {
        input["grant"]["endpoint"] = json!(format!("{base}/{channel}/releases.json"));
        assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    }
    for invalid in [
        "releases-index.json",
        "6.0/sdk.json",
        "6.0/releases.json?all=1",
        "06.0/releases.json",
        "0.0/releases.json",
        "6.0.0/releases.json",
        "6%2E0/releases.json",
        "6.0/other/releases.json",
        "latest/releases.json",
    ] {
        input["grant"]["endpoint"] = json!(format!("{base}/{invalid}"));
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["endpoint"] = json!(format!("{base}/6.0/releases.json"));
    input["grant"]["mode"] = json!("bearer");
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
}

#[test]
fn helm_archive_uses_each_extracted_chart_under_a_public_grant_only() {
    let mut seen = BTreeSet::new();
    for dep in dependencies()
        .into_iter()
        .filter(|d| d.datasource == "helm")
    {
        let mut input = request(&dep);
        input["grant"]["endpoint"] = json!("https://charts.helm.sh/incubator/index.yaml");
        input["grant"]["mode"] = json!("public");
        assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
        input["grant"]["mode"] = json!("bearer");
        assert_eq!(
            lookup::check_route(input.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
        seen.insert(dep.manager);
    }
    let expected: BTreeSet<_> = lookup::PAIRS
        .iter()
        .filter(|(_, source)| *source == "helm")
        .map(|(manager, _)| manager.to_string())
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(seen, expected);
}

#[test]
fn typst_preview_index_keeps_the_extracted_key_and_public_mode() {
    let dep = dependencies()
        .into_iter()
        .find(|d| d.datasource == "typst")
        .unwrap();
    assert_eq!(dep.name, "widget");
    let mut input = request(&dep);
    input["grant"]["endpoint"] = json!("https://packages.typst.org/preview/index.json");
    input["grant"]["mode"] = json!("public");
    assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
    for key in ["preview/widget", "@preview/widget", "Widget", "widget.json"] {
        let mut invalid = input.clone();
        invalid["job"]["package"] = json!(key);
        invalid["grant"]["scope"]["package"] = json!(key);
        assert_eq!(
            lookup::check_route(invalid.to_string().as_bytes()),
            Err(Denied::InvalidEndpoint)
        );
    }
    input["grant"]["mode"] = json!("bearer");
    assert_eq!(
        lookup::check_route(input.to_string().as_bytes()),
        Err(Denied::InvalidEndpoint)
    );
}

#[test]
fn raw_runtime_tags_are_normalized_using_their_own_catalog() {
    for (source, package, tag, expected) in [
        ("python-version", "python", "v3.12.1", "3.12.1"),
        ("ruby-version", "ruby", "v3_3_1", "3.3.1"),
        ("rust", "rust", "1.83.0", "1.83.0"),
    ] {
        let page = json!([
            {"name":tag,"commit":{"sha":"a".repeat(40)}},
            {"name":"nightly"},{"name":"v1.0.0-rc.1"}
        ]);
        let raw = serde_json::to_vec(&page).unwrap();
        let versions = renovo::registry::planning_releases_for(source, package, &raw).unwrap();
        assert_eq!(versions, [expected]);
    }
}

#[test]
fn github_list_grants_preserve_extracted_repositories_and_operation() {
    let mut seen = BTreeSet::new();
    for dep in dependencies() {
        let (list, other) = match dep.datasource.as_str() {
            "github-tags" => ("tags", "releases"),
            "github-releases" => ("releases", "tags"),
            _ => continue,
        };
        let mut input = request(&dep);
        for mode in ["public", "bearer"] {
            input["grant"]["mode"] = json!(mode);
            let root = format!("https://api.github.com/repos/{}", dep.name);
            input["grant"]["endpoint"] = json!(format!("{root}/{list}"));
            assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
            for suffix in [other, "pulls"] {
                input["grant"]["endpoint"] = json!(format!("{root}/{suffix}"));
                assert_eq!(
                    lookup::check_route(input.to_string().as_bytes()),
                    Err(Denied::InvalidEndpoint)
                );
            }
        }
        seen.insert((dep.manager, dep.datasource));
    }
    let expected: BTreeSet<_> = lookup::PAIRS
        .iter()
        .filter(|(_, source)| matches!(*source, "github-tags" | "github-releases"))
        .map(|(manager, source)| (manager.to_string(), source.to_string()))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(seen, expected);
}

#[test]
fn maven_coordinates_from_all_managers_select_only_artifact_metadata() {
    let mut managers = BTreeSet::new();
    for dep in dependencies()
        .into_iter()
        .filter(|dep| dep.datasource == "maven")
    {
        let (group, artifact) = dep.name.split_once(':').unwrap();
        let directory = group.replace('.', "/");
        let mut input = request(&dep);
        for repository in [
            "https://repo.maven.apache.org/maven2",
            "https://repo1.maven.org/maven2",
            "https://repo.clojars.org",
            "https://maven.pkg.github.com/publisher/Tools",
        ] {
            let root = format!("{repository}/{directory}/{artifact}");
            for mode in ["public", "bearer"] {
                input["grant"]["mode"] = json!(mode);
                input["grant"]["endpoint"] = json!(format!("{root}/maven-metadata.xml"));
                assert_eq!(lookup::check_route(input.to_string().as_bytes()), Ok(()));
                input["grant"]["endpoint"] = json!(format!("{root}/1.2.3/maven-metadata.xml"));
                assert_eq!(
                    lookup::check_route(input.to_string().as_bytes()),
                    Err(Denied::InvalidEndpoint)
                );
            }
        }
        managers.insert(dep.manager);
    }
    let expected: BTreeSet<_> = lookup::PAIRS
        .iter()
        .filter(|(_, source)| *source == "maven")
        .map(|(manager, _)| manager.to_string())
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(managers, expected);
}

#[test]
fn terraform_job_cannot_resolve_a_credential_for_its_sibling_route() {
    use renovo::{
        Group, Update,
        isolation::{RegistryGateway, RegistryGrant, jobs},
    };
    use std::time::{Duration, Instant};

    let updates = dependencies()
        .into_iter()
        .filter(|dep| dep.manager == "terraform")
        .map(|dep| Update {
            dep,
            next: "1.3.0".into(),
        })
        .collect();
    let planned = jobs(&Group {
        name: "infra".into(),
        updates,
    })
    .unwrap();
    let job = planned.iter().find(|job| job.workspace == ".").unwrap();
    let provider = "https://registry.terraform.io/v1/providers/hashicorp/aws/versions";
    let module = "https://registry.terraform.io/v1/modules/example/vpc/aws/versions";
    for (datasource, package, correct, sibling) in [
        ("terraform-provider", "hashicorp/aws", provider, module),
        ("terraform-module", "example/vpc/aws", module, provider),
    ] {
        for endpoint in [correct, sibling] {
            let grant = RegistryGrant {
                repository: "example/sample",
                workspace: ".",
                manager: "terraform",
                datasource,
                package,
                endpoint,
                expires: Instant::now() + Duration::from_secs(30),
            };
            let mut calls = 0;
            let result = RegistryGateway::issue_with("example/sample", job, grant, |_| {
                calls += 1;
                // Stop at the store boundary without issuing any credential.
                Err(Denied::InvalidCredential)
            });
            if endpoint == correct {
                assert_eq!(calls, 1);
                assert!(matches!(result, Err(Denied::InvalidCredential)));
            } else {
                assert_eq!(calls, 0);
                assert!(matches!(result, Err(Denied::InvalidEndpoint)));
            }
        }
    }
}

#[test]
fn matching_unapproved_combinations_remain_denied() {
    let mut message = request(&dependencies()[0]);
    for (manager, source) in [
        ("npm", "docker"),
        ("bundler", "npm"),
        ("github-actions", "npm"),
        ("custom", "npm"),
        ("cargo", "unknown"),
        ("", ""),
    ] {
        for key in ["manager", "datasource"] {
            let value = if key == "manager" { manager } else { source };
            message["job"][key] = value.into();
            message["grant"]["scope"][key] = value.into();
        }
        assert_eq!(check(&message), Err(Denied::OutsideJob));
    }
}

#[test]
fn offline_route_requires_one_unambiguous_envelope() {
    let scope = json!({
        "repository":"example/sample","workspace":".","manager":"dockerfile",
        "datasource":"docker","package":"images.example.invalid/team/base"
    });
    let grant = json!({"scope":scope,"mode":"bearer","ttl_seconds":30,
                       "endpoint":"https://images.example.invalid/v2/team/base/tags/list"});
    let route = json!({"job":scope,"grant":grant});
    let text = route.to_string();
    let check = |value: &str| lookup::check_route(value.as_bytes());
    let mut exact = text.as_bytes().to_vec();
    exact.resize(1 << 16, b' ');
    assert!(lookup::check_route(exact.as_slice()).is_ok());
    exact.push(b' ');
    assert!(lookup::check_route(exact.as_slice()).is_err());
    for invalid in [
        format!("{text}{{}}"),
        format!("[{scope},{grant}]"),
        format!(r#"{{"job":{scope},"j\u006fb":{scope},"grant":{grant}}}"#),
        text.replace(r#""mode":"#, r#""m\u006fde":"bearer","mode":"#),
        text.replace(r#""manager":"#, r#""manager":"dockerfile","manager":"#),
        text.replace(r#""mode":"#, r#""extra":null,"mode":"#),
        text.replace(r#""manager":"#, r#""extra":null,"manager":"#),
        text.replace("/team/base/tags/", "/team/other/tags/"),
        text.replace("https://", "http://"),
    ] {
        assert!(check(&invalid).is_err());
    }
    let array = json!([
        "example/sample",
        ".",
        "dockerfile",
        "docker",
        "images.example.invalid/team/base"
    ]);
    for (path, value) in [
        ("/job", array.clone()),
        ("/grant/scope", array),
        ("/grant", json!([scope, grant["endpoint"], 30, "bearer"])),
        ("/grant/ttl_seconds", json!(0)),
        ("/grant/ttl_seconds", json!(31)),
        ("/grant/mode", json!({"bearer":null})),
        ("/grant/mode", json!("other")),
    ] {
        let mut invalid = route.clone();
        *invalid.pointer_mut(path).unwrap() = value;
        assert!(check(&invalid.to_string()).is_err());
    }
}

#[test]
fn route_cli_is_count_only_and_rejects_credential_fields() {
    use std::{io::Write, process::Stdio};
    let mut input = request(&dependencies()[0]);
    let invoke = |route: &Value| {
        let mut child = clean_exec::command()
            .env_clear()
            .args(["lookup", "--check-route"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(route.to_string().as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    // Compare exact bytes without printing untrusted output on failure.
    // A parsed Value would silently accept duplicate count fields.
    let expected = serde_json::to_vec_pretty(&json!({"routes_checked":1})).unwrap();
    for mode in ["public", "bearer"] {
        input["grant"]["mode"] = json!(mode);
        let result = invoke(&input);
        assert!(result.status.success() && result.stderr.is_empty());
        assert!(result.stdout == expected);
        for (field, value) in [
            ("bearer", json!(null)),
            ("bearer", json!("synthetic-marker")),
            ("token", json!("synthetic-marker")),
        ] {
            let mut invalid = input.clone();
            invalid[field] = value;
            let result = invoke(&invalid);
            assert!(!result.status.success() && result.stdout.is_empty());
            assert!(result.stderr == b"renovo: metadata route check failed\n");
        }
    }
}

#[test]
#[ignore = "requires direct public HTTPS access to registry.npmjs.org"]
fn live_public_picocolors_metadata() {
    use std::{io::Write, process::Stdio};
    let scope = json!({
        "repository":"example/sample","workspace":".","manager":"npm",
        "datasource":"npm","package":"picocolors"
    });
    let message = json!({"job":scope,"grant":{
        "scope":scope,"mode":"public","ttl_seconds":30,
        "endpoint":"https://registry.npmjs.org/picocolors"
    }});
    let mut child = clean_exec::command()
        .env_clear()
        .arg("lookup")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("lookup CLI unavailable");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&message).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "public package metadata lookup failed"
    );
    let result: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result.len(), 1);
    let releases = &result["npm:picocolors"];
    assert!(releases.iter().any(|version| version == "1.1.1"));
    assert!(releases.windows(2).all(|pair| pair[0] < pair[1]));
}

#[cfg(unix)]
#[test]
#[ignore = "public npm read through a one-shot supervisor channel"]
fn live_public_picocolors_metadata_separate_worker() {
    use std::{
        io::Write,
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::Stdio,
    };
    let scope = json!({"repository":"example/sample","workspace":".","manager":"npm","datasource":"npm","package":"picocolors"});
    let grant = json!({"job":scope,"grant":{"scope":scope,"mode":"public","ttl_seconds":30,
        "endpoint":"https://registry.npmjs.org/picocolors"}});
    let (broker, reader) = UnixStream::pair().unwrap();
    let mut gateway = clean_exec::command()
        .env_clear()
        .arg("lookup-channel")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(OwnedFd::from(broker)))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let worker = clean_exec::command()
        .env_clear()
        .arg("read-channel")
        .stdin(Stdio::from(OwnedFd::from(reader)))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    gateway
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&grant).unwrap())
        .unwrap();
    let status = gateway.wait().unwrap();
    let output = worker.wait_with_output().unwrap();
    assert!(status.success() && output.status.success());
    let versions: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
    assert!(versions.iter().any(|version| version == "1.1.1"));
}

#[cfg(unix)]
#[test]
#[ignore = "public npm read with trusted process supervision"]
fn live_public_picocolors_metadata_supervised_pair() {
    use std::{io::Write, process::Stdio};
    let scope = json!({"repository":"example/sample","workspace":".","manager":"npm",
                       "datasource":"npm","package":"picocolors"});
    let grant = json!({"job":scope,"grant":{"scope":scope,"mode":"public","ttl_seconds":30,
                       "endpoint":"https://registry.npmjs.org/picocolors"}});
    let mut child = clean_exec::command()
        .env_clear()
        .arg("lookup-paired")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&grant).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    let versions: Vec<String> = serde_json::from_slice(&out.stdout).unwrap();
    assert!(versions.iter().any(|version| version == "1.1.1"));
    assert!(versions.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn public_quay_lookup_requires_the_exact_image_and_first_active_page() {
    let url =
        "https://quay.io/api/v1/repository/team/base/tag/?limit=100&page=1&onlyActiveTags=true";
    let dep = providers::extract("Dockerfile", "FROM quay.io/team/base:1.2\n").unwrap();
    let mut message = request(&dep[0]);
    message["grant"]["endpoint"] = url.into();
    let route = |m: &Value| lookup::check_route(m.to_string().as_bytes());
    assert_eq!(route(&message), Ok(()));
    assert_eq!(check(&message), Ok(()));
    for endpoint in [
        url.replace("quay.io", "quay.io.invalid"),
        url.replace("quay.io", "quay.io:5443"),
        url.replace("team/base", "other/base"),
        url.replace("team/base", "team/other"),
        url.replace("team/base", "team%2Fbase"),
        url.replace("tag/", "tag"),
        url.replace("page=1", "page=2"),
        url.replace("limit=100", "limit=101"),
        url.replace("true", "false"),
        url.replace("limit=100&page=1", "page=1&limit=100"),
        format!("{url}&page=1"),
        format!("{url}#extra"),
        url.split_once('?').unwrap().0.to_owned(),
    ] {
        let mut invalid = message.clone();
        invalid["grant"]["endpoint"] = endpoint.into();
        assert_eq!(route(&invalid), Err(Denied::InvalidEndpoint));
        assert_eq!(check(&invalid), Err(Denied::InvalidEndpoint));
    }
    for package in ["team/base", "docker.io/team/base", "quay.io/other/base"] {
        let mut wrong = message.clone();
        wrong["job"]["package"] = package.into();
        wrong["grant"]["scope"]["package"] = package.into();
        assert_eq!(check(&wrong), Err(Denied::InvalidEndpoint));
    }
    let mut npm = message.clone();
    for key in ["manager", "datasource"] {
        npm["job"][key] = "npm".into();
        npm["grant"]["scope"][key] = "npm".into();
    }
    assert_eq!(check(&npm), Err(Denied::InvalidEndpoint));
    message["grant"]["mode"] = "bearer".into();
    assert_eq!(route(&message), Err(Denied::InvalidEndpoint));
    message["bearer"] = "synthetic-local-value".into();
    assert_eq!(check(&message), Err(Denied::InvalidEndpoint));
}

#[test]
fn go_downloads_accepts_only_the_anonymous_runtime_list() {
    let dep = providers::extract("go.mod", "go 1.25\ntoolchain go1.25.3\n").unwrap();
    let mut msg = request(&dep[0]);
    let endpoint = "https://go.dev/dl/?mode=json";
    msg["grant"]["endpoint"] = json!(endpoint);
    assert_eq!(check(&msg), Ok(()));
    for other in [
        "https://go.dev/dl/",
        "https://go.dev/dl/?mode=json&include=all",
        "https://go.dev/dl/?mode=json&mode=json",
        "https://go.dev:8443/dl/?mode=json",
        "https://go.dev./dl/?mode=json",
        "https://go.dev/download/?mode=json",
    ] {
        msg["grant"]["endpoint"] = json!(other);
        assert!(check(&msg).is_err());
    }
    msg["grant"]["endpoint"] = json!(endpoint);
    msg["grant"]["mode"] = json!("bearer");
    assert!(check(&msg).is_err());
    msg["grant"]["mode"] = json!("public");
    msg["job"]["package"] = json!("other");
    msg["grant"]["scope"] = msg["job"].clone();
    assert!(check(&msg).is_err());
}
