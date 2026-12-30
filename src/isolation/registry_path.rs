//! Match package identities at known metadata origins without rewriting
//! URLs or guessing the layout of an operator's private mirror.

pub(super) const JULIA_DOWNLOADS: &str = "julialang-s3.julialang.org";
pub(super) const JULIAUP_DOWNLOADS: &str = "julialang2.s3.amazonaws.com";
pub(super) const TRUNK: &str = "trunk.cocoapods.org";
pub(super) const BUILDPACKS: &str = "registry.buildpacks.io";
pub(super) const GLASSKUBE: &str = "packages.dl.glasskube.dev";
pub(super) const DOTNET: &str = "dotnetcli.blob.core.windows.net";
pub(super) const CLOJARS: &str = "clojars.org";
pub(super) const HEX_PM: &str = "hex.pm";
pub(super) const HELM_ARCHIVE: &str = "charts.helm.sh";
pub(super) const GHCR: &str = "ghcr.io";
pub(super) const GEMS: &str = "rubygems.org";
pub(super) const GEMS_API: &str = "api.rubygems.org";
pub(super) const UNITY: &str = "packages.unity.com";
pub(super) const NPM: &str = "registry.npmjs.org";
pub(super) const GITHUB_NPM: &str = "npm.pkg.github.com";
pub(super) const ANACONDA: &str = "api.anaconda.org";

pub(super) fn matches(
    source: &str,
    package: &str,
    host: &str,
    port: Option<u16>,
    path: &str,
) -> bool {
    let origin = host.trim_end_matches('.');
    let valid = match origin {
        // The public Quay query is checked separately before this guard.
        // For plain URLs, only Docker metadata can use these hosts.
        "hub.docker.com" | "quay.io" | "registry-1.docker.io" => {
            source == "docker" && path.starts_with("/v2/")
        }
        GHCR => {
            source == "docker"
                && path
                    .strip_prefix("/v2/")
                    .and_then(|p| p.strip_suffix("/tags/list"))
                    .and_then(|repo| repo.split_once('/'))
                    .is_some_and(|(owner, image)| !image.is_empty() && github_owner(owner))
        }
        "services.gradle.org" => {
            source == "gradle-version" && package == "gradle" && path == "/versions/all"
        }
        "bcr.bazel.build" => {
            source == "bazel"
                && package
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_lowercase)
                && package
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
                && path
                    .strip_prefix("/modules/")
                    .and_then(|p| p.strip_suffix("/metadata.json"))
                    == Some(package)
        }
        "nodejs.org" => {
            source == "node-version"
                && package == "node"
                && matches!(path, "/dist/index.json" | "/download/release/index.json")
        }
        "jsr.io" => {
            source == "jsr"
                && package
                    .strip_prefix('@')
                    .and_then(|id| id.split_once('/'))
                    .is_some_and(|(scope, name)| component(scope) && component(name))
                && path
                    .strip_prefix('/')
                    .and_then(|p| p.strip_suffix("/meta.json"))
                    == Some(package)
        }
        JULIA_DOWNLOADS | JULIAUP_DOWNLOADS => {
            source == "julia" && package == "julia" && path == "/bin/versions.json"
        }
        TRUNK => {
            source == "pod"
                && component(package)
                && path.strip_prefix("/api/v1/pods/") == Some(package)
        }
        // Trunk overview JSON and the CDN's shard files are different protocols.
        "cdn.cocoapods.org" => false,
        BUILDPACKS => {
            source == "buildpacks-registry"
                && package
                    .split_once('/')
                    .is_some_and(|(namespace, name)| component(namespace) && component(name))
                && path.strip_prefix("/api/v1/buildpacks/") == Some(package)
        }
        GLASSKUBE => {
            source == "glasskube-packages"
                && component(package)
                && path
                    .strip_prefix("/packages/")
                    .and_then(|tail| tail.strip_suffix("/versions.yaml"))
                    == Some(package)
        }
        HELM_ARCHIVE => source == "helm" && path == "/incubator/index.yaml" && component(package),
        // metadata_route retains the URL's approved channel for response validation.
        DOTNET => source == "dotnet-version" && package == "dotnet-sdk",
        ANACONDA => {
            source == "conda"
                && path
                    .strip_prefix("/package/")
                    .and_then(|p| p.split_once('/'))
                    .is_some_and(|(owner, name)| {
                        component(owner) && component(name) && package == name
                    })
        }
        super::typst::HOST => {
            source == "typst"
                && path == "/preview/index.json"
                && !package.is_empty()
                && package
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }
        "package.elm-lang.org" => {
            source == "elm-package"
                && package.split_once('/').is_some_and(|(author, project)| {
                    hyphenated_name(author) && hyphenated_name(project)
                })
                && path
                    .strip_prefix("/packages/")
                    .and_then(|p| p.strip_suffix("/releases.json"))
                    == Some(package)
        }
        "hackage.haskell.org" => {
            source == "hackage"
                && hyphenated_name(package)
                // A numeric component can be mistaken for a release suffix.
                && package.split('-').all(|part| part.bytes().any(|b| b.is_ascii_alphabetic()))
                && path.strip_prefix("/package/").and_then(|p| p.strip_suffix(".json")) == Some(package)
        }
        HEX_PM => {
            source == "hex"
                && component(package)
                && path.strip_prefix("/api/packages/") == Some(package)
        }
        CLOJARS => {
            source == "clojure"
                && (component(package)
                    || package
                        .split_once('/')
                        .is_some_and(|(group, artifact)| component(group) && component(artifact)))
                && path.strip_prefix("/api/artifacts/") == Some(package)
        }
        "repo.clojars.org" => {
            source == "maven"
                && path
                    .strip_prefix('/')
                    .is_some_and(|p| maven_metadata(package, p))
        }
        "pub.dev" => {
            source == "dart"
                && !package.is_empty()
                && package
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && path.strip_prefix("/api/packages/") == Some(package)
        }
        UNITY => {
            source == "unity3d"
                && package.len() <= 214
                && package.contains('.')
                && !package.bytes().any(|b| b.is_ascii_uppercase())
                && package.split('.').all(component)
                && path.strip_prefix('/') == Some(package)
        }
        NPM => source == "npm" && npm(package, path),
        GITHUB_NPM => {
            source == "npm"
                && package.starts_with('@')
                && !package.bytes().any(|b| b.is_ascii_uppercase())
                && npm(package, path)
        }
        GEMS | GEMS_API => {
            source == "rubygems"
                && component(package)
                && path
                    .strip_prefix("/api/v1/versions/")
                    .and_then(|file| file.strip_suffix(".json"))
                    == Some(package)
        }
        "maven.pkg.github.com" => source == "maven" && github_maven(package, path),
        "repo.maven.apache.org" | "repo1.maven.org" => source == "maven" && maven(package, path),
        "gitlab.com" => gitlab(source, package, path),
        "api.github.com" => github(source, package, path),
        "registry.terraform.io" => terraform(source, package, path),
        "proxy.golang.org" => source == "go" && go_list(package, path),
        "repo.packagist.org" => source == "packagist" && packagist(package, path),
        "api.nuget.org" => {
            // The flat-container versions response carries no package ID.
            // Compare the lowercase wire spelling without changing the grant.
            source == "nuget"
                && component(package)
                && path
                    .strip_prefix("/v3-flatcontainer/")
                    .and_then(|suffix| suffix.strip_suffix("/index.json"))
                    .is_some_and(|id| {
                        id.bytes()
                            .eq(package.bytes().map(|b| b.to_ascii_lowercase()))
                    })
        }
        "pypi.org" => {
            source == "pypi"
                && path
                    .strip_prefix("/pypi/")
                    .and_then(|suffix| suffix.strip_suffix("/json"))
                    .is_some_and(|project| {
                        crate::registry::matches_python_project(project, package)
                    })
        }
        "crates.io" => {
            source == "crate"
                && component(package)
                && !package.contains('.')
                && path.strip_prefix("/api/v1/crates/").is_some_and(|suffix| {
                    suffix == package || suffix.strip_suffix("/versions") == Some(package)
                })
        }
        _ => return true,
    };
    valid && origin == host && port.is_none()
}

pub(super) fn dotnet_channel(path: &str) -> Option<&str> {
    let value = path
        .strip_prefix("/dotnet/release-metadata/")?
        .strip_suffix("/releases.json")?;
    let (major, minor) = value.split_once('.')?;
    let canonical = |part: &str| {
        !part.is_empty()
            && (part.len() == 1 || !part.starts_with('0'))
            && part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u16>().is_ok()
    };
    (major != "0" && canonical(major) && canonical(minor)).then_some(value)
}

// Keep legacy mixed-case package identities case-sensitive. Do not decode
// arbitrary escapes into path components or accept extra path segments.
fn hyphenated_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(super) fn component(name: &str) -> bool {
    !name.is_empty()
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

// The trusted endpoint selects the package registry installation. The
// package ID independently selects one index there. Never let a package
// prefix match a repository operation or a qualified tag request.
fn gitlab(source: &str, package: &str, path: &str) -> bool {
    let Some(route) = path.strip_prefix("/api/v4/") else {
        return false;
    };
    if source == "gitlab-tags" {
        return route
            .strip_prefix("projects/")
            .and_then(|p| p.strip_suffix("/repository/tags"))
            .is_some_and(|id| gitlab_project(package, id));
    }
    let feed = if let Some(feed) = route.strip_prefix("packages/") {
        feed
    } else {
        let (prefix, delimiter) = if let Some(project) = route.strip_prefix("projects/") {
            (project, "/packages/")
        } else if let Some(group) = route.strip_prefix("groups/") {
            (group, "/-/packages/")
        } else {
            return false;
        };
        let Some((id, feed)) = prefix.split_once(delimiter) else {
            return false;
        };
        if id.starts_with('0')
            || !id.bytes().all(|b| b.is_ascii_digit())
            || id.parse::<u64>().is_err()
        {
            return false;
        }
        feed
    };
    match source {
        "npm" => feed.strip_prefix("npm").is_some_and(|p| npm(package, p)),
        "maven" => feed
            .strip_prefix("maven/")
            .is_some_and(|p| maven_metadata(package, p)),
        _ => false,
    }
}

// A tag grant uses the literal path from the include. Only the slash
// separator has two wire spellings. Do not decode arbitrary URL escapes.
fn gitlab_project(package: &str, encoded: &str) -> bool {
    if !package.contains('/') {
        return false;
    }
    let mut remaining = encoded;
    for (index, part) in package.split('/').enumerate() {
        if index != 0 {
            let Some(rest) = remaining
                .strip_prefix("%2F")
                .or_else(|| remaining.strip_prefix("%2f"))
            else {
                return false;
            };
            remaining = rest;
        }
        if !component(part)
            || !part
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || part.ends_with(".git")
            || part.ends_with(".atom")
        {
            return false;
        }
        let Some(rest) = remaining.strip_prefix(part) else {
            return false;
        };
        remaining = rest;
    }
    remaining.is_empty()
}

// Metadata grants do not inherit SCM or publication authority.
fn github(source: &str, package: &str, path: &str) -> bool {
    let suffix = match source {
        // Runtime keys are not repository names. Bind their documented
        // tag formats to one fixed repository each, never a caller's choice.
        "python-version" => return package == "python" && path == "/repos/python/cpython/tags",
        "ruby-version" => return package == "ruby" && path == "/repos/ruby/ruby/tags",
        "rust" => return package == "rust" && path == "/repos/rust-lang/rust/tags",
        "github-tags" => "/tags",
        "github-releases" => "/releases",
        _ => return false,
    };
    let Some((owner, repo)) = package.split_once('/') else {
        return false;
    };
    component(owner)
        && github_repo(repo)
        && path
            .strip_prefix("/repos/")
            .and_then(|p| p.strip_suffix(suffix))
            .is_some_and(|name| name.eq_ignore_ascii_case(package))
}

fn github_owner(owner: &str) -> bool {
    owner
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && owner
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        && owner
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

fn github_repo(repo: &str) -> bool {
    component(repo)
        && !repo
            .as_bytes()
            .last_chunk::<4>()
            .is_some_and(|tail| tail.eq_ignore_ascii_case(b".git"))
}

// The operator selects a literal registry repository in the exact grant
// URL. Neither the consumer repository nor groupId determines that owner.
fn github_maven(package: &str, path: &str) -> bool {
    let Some((owner, rest)) = path.strip_prefix('/').and_then(|p| p.split_once('/')) else {
        return false;
    };
    let Some((repo, metadata)) = rest.split_once('/') else {
        return false;
    };
    github_owner(owner) && github_repo(repo) && maven_metadata(package, metadata)
}

// Group dots delimit directories. Dots in the artifact ID are literal.
// Compare segments without allocating a rewritten repository path.
fn maven(package: &str, path: &str) -> bool {
    path.strip_prefix("/maven2/")
        .is_some_and(|p| maven_metadata(package, p))
}

fn maven_metadata(package: &str, path: &str) -> bool {
    let Some((group, artifact)) = package.split_once(':') else {
        return false;
    };
    let Some((directory, name)) = path
        .strip_suffix("/maven-metadata.xml")
        .and_then(|p| p.rsplit_once('/'))
    else {
        return false;
    };
    artifact == name
        && component(artifact)
        && group.split('.').all(component)
        && group.split('.').eq(directory.split('/'))
}

// Each protocol identifies a different object on the same registry.
// The unqualified address is the normal Terraform extraction key.
fn terraform(source: &str, package: &str, path: &str) -> bool {
    let (prefix, fields) = match source {
        "terraform-provider" => ("/v1/providers/", 2),
        "terraform-module" => ("/v1/modules/", 3),
        _ => return false,
    };
    let address = package
        .strip_prefix("registry.terraform.io/")
        .unwrap_or(package);
    path.strip_prefix(prefix)
        .and_then(|route| route.strip_suffix("/versions"))
        == Some(address)
        && address.split('/').count() == fields
        && address.split('/').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
}

// Check the identity and wire spelling, not the selected major version.
// The Go proxy returns bare version lines without a module identity.
fn go_list(module: &str, path: &str) -> bool {
    let Some(encoded) = path
        .strip_prefix('/')
        .and_then(|p| p.strip_suffix("/@v/list"))
    else {
        return false;
    };
    let domain = module.split('/').next().unwrap_or_default();
    if !domain.contains('.')
        || domain.starts_with('-')
        || !domain
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-".contains(&b))
        || module
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.') || part.ends_with('.'))
    {
        return false;
    }
    // Escape uppercase letters in a single pass. A literal exclamation
    // mark in a grant must never masquerade as an already escaped letter.
    let mut wire = encoded.bytes();
    for byte in module.bytes() {
        if !(byte.is_ascii_alphanumeric() || b"/._-~".contains(&byte))
            || (byte.is_ascii_uppercase() && wire.next() != Some(b'!'))
            || wire.next() != Some(byte.to_ascii_lowercase())
        {
            return false;
        }
    }
    wire.next().is_none()
}

fn packagist(package: &str, path: &str) -> bool {
    // Composer permits double hyphens only between project words.
    fn valid_part(name: &str, project: bool) -> bool {
        let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        let mut bytes = name.bytes().peekable();
        if !bytes.next().is_some_and(word) {
            return false;
        }
        while let Some(b) = bytes.next() {
            if word(b) {
                continue;
            }
            if project && b == b'-' {
                bytes.next_if_eq(&b'-');
            }
            if !matches!(b, b'.' | b'_' | b'-') || !bytes.next().is_some_and(word) {
                return false;
            }
        }
        true
    }
    let Some((vendor, project)) = package.split_once('/') else {
        return false;
    };
    valid_part(vendor, false)
        && valid_part(project, true)
        && path
            .strip_prefix("/p2/")
            .and_then(|file| file.strip_prefix(package))
            .is_some_and(|suffix| matches!(suffix, ".json" | "~dev.json"))
}

fn npm(package: &str, path: &str) -> bool {
    let Some(path) = path.strip_prefix('/') else {
        return false;
    };
    let path = path.strip_suffix('/').unwrap_or(path);
    let Some(scoped) = package.strip_prefix('@') else {
        return component(package) && package == path;
    };
    let Some((scope, name)) = scoped.split_once('/') else {
        return false;
    };
    component(scope)
        && component(name)
        && path
            .strip_prefix('@')
            .or_else(|| path.strip_prefix("%40"))
            .and_then(|tail| tail.strip_prefix(scope))
            .is_some_and(|tail| {
                ["/", "%2F", "%2f"]
                    .iter()
                    .any(|separator| tail.strip_prefix(separator) == Some(name))
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_default_registry_only_selects_literal_reverse_domain_names() {
        let route =
            |package: &str| matches("unity3d", package, UNITY, None, &format!("/{package}"));
        for key in ["com.example.widget", "org.1game.xr_test-beta"] {
            assert!(route(key));
        }
        for key in [
            "widget",
            "com.Unity.demo",
            "com..widget",
            "com.example/tool",
            "com.example.",
            "com.example%2ftool",
            "@com.example/tool",
        ] {
            assert!(!route(key));
        }
        assert!(route(&format!("com.{}", "x".repeat(210))));
        assert!(!route(&format!("com.{}", "x".repeat(211))));
        let package = "com.example.widget";
        let path = "/com.example.widget";
        assert!(!matches("unity3d", package, UNITY, Some(444), path));
        assert!(!matches(
            "unity3d",
            package,
            "packages.unity.com.",
            None,
            path
        ));
        assert!(!matches(
            "unity3d",
            package,
            UNITY,
            None,
            "/com.example.widget/"
        ));
        assert!(!matches("npm", package, UNITY, None, path));
    }

    #[test]
    fn github_packages_binds_scoped_npm_names_only() {
        let key = "@example/tool-kit";
        for path in [
            "/@example/tool-kit",
            "/@example%2ftool-kit",
            "/%40example%2Ftool-kit/",
        ] {
            assert!(matches("npm", key, GITHUB_NPM, None, path));
            assert!(!matches("npm", key, GITHUB_NPM, Some(8443), path));
            assert!(!matches("npm", key, "npm.pkg.github.com.", None, path));
            assert!(!matches("rubygems", key, GITHUB_NPM, None, path));
        }
        for (name, path) in [
            (key, "/@other%2ftool-kit"),
            (key, "/@example%252ftool-kit"),
            (key, "/@example/tool-kit/-/tool-kit-1.0.0.tgz"),
            (key, "/@example/tool-kit/latest"),
            ("tool-kit", "/tool-kit"),
            ("@Example/demo", "/@Example%2fdemo"),
            ("@example/Demo", "/@example%2fDemo"),
        ] {
            assert!(!matches("npm", name, GITHUB_NPM, None, path));
        }
    }

    #[test]
    fn packument_names_are_exact_in_both_scoped_spellings() {
        for name in ["picocolors", "is-odd", "pnpm", "JSONStream"] {
            assert!(matches("npm", name, NPM, None, &format!("/{name}")));
        }
        for path in [
            "/@scope/demo",
            "/@scope%2fdemo",
            "/@scope%2Fdemo/",
            "/%40scope%2Fdemo",
        ] {
            assert!(matches("npm", "@scope/demo", NPM, None, path));
            for wrong in ["demo", "@scope/Demo", "@scope/other", "@another/demo"] {
                assert!(!matches("npm", wrong, NPM, None, path));
            }
        }
        for path in [
            "/@scope%252Fdemo",
            "/@scope%2Fdemo%2Flatest",
            "/@scope/demo/latest",
            "/@scope/demo/-/demo-1.0.0.tgz",
            "/@scope/demo//",
        ] {
            assert!(!matches("npm", "@scope/demo", NPM, None, path));
        }
    }

    #[test]
    fn runtime_tag_indexes_are_fixed_even_for_repository_shaped_package_keys() {
        const HOST: &str = "api.github.com";
        let fixtures = [
            ("python-version", "python", "python/cpython"),
            ("ruby-version", "ruby", "ruby/ruby"),
            ("rust", "rust", "rust-lang/rust"),
        ];
        for (source, key, repo) in fixtures {
            for (_, _, candidate) in fixtures {
                let path = format!("/repos/{candidate}/tags");
                assert_eq!(matches(source, key, HOST, None, &path), candidate == repo);
                assert!(!matches(source, candidate, HOST, None, &path));
                assert!(!matches(
                    source,
                    key,
                    HOST,
                    None,
                    &path.replace("/tags", "/releases")
                ));
            }
            assert!(!matches(source, key, HOST, None, "/repos/other/fork/tags"));
            assert!(matches(source, key, "mirror.invalid", None, "/feed"));
        }
    }

    #[test]
    fn anaconda_routes_bind_one_owner_and_a_bare_pixi_key() {
        for (name, path, accepted) in [
            ("_lib-2", "/package/conda-forge/_lib-2", true),
            ("demo", "/package/anaconda/demo", true),
            ("demo", "/package/anaconda/Demo", false),
            ("demo", "/package/anaconda/other", false),
            ("demo", "/package/owner%2Fteam/demo", false),
            ("demo", "/package//demo", false),
            ("demo", "/package/owner/demo/files", false),
            ("demo", "/release/owner/demo/1.0.0", false),
            ("owner/demo", "/package/owner/demo", false),
            ("demo", "/package/owner/label/dev/demo", false),
        ] {
            assert_eq!(matches("conda", name, ANACONDA, None, path), accepted);
        }
        let path = "/package/owner/demo";
        assert!(!matches("conda", "demo", ANACONDA, Some(8443), path));
        assert!(!matches("conda", "demo", "api.anaconda.org.", None, path));
    }

    #[test]
    fn elm_and_hackage_release_maps_require_matching_package_paths() {
        const ELM: &str = "package.elm-lang.org";
        const HACKAGE: &str = "hackage.haskell.org";
        for (key, path, accepted) in [
            (
                "Org-A/demo-lib",
                "/packages/Org-A/demo-lib/releases.json",
                true,
            ),
            ("org/demo", "/packages/other/demo/releases.json", false),
            ("org/demo", "/packages/org%2Fdemo/releases.json", false),
            ("org/demo", "/packages/org/demo/1.2.3/elm.json", false),
            (
                "org/demo/sub",
                "/packages/org/demo/sub/releases.json",
                false,
            ),
            ("org/", "/packages/org//releases.json", false),
            ("demo", "/all-packages", false),
        ] {
            assert_eq!(matches("elm-package", key, ELM, None, path), accepted);
        }
        for (key, path, accepted) in [
            ("Demo-lib2", "/package/Demo-lib2.json", true),
            ("Demo-lib2", "/package/demo-lib2.json", false),
            ("demo", "/package/demo-1.0.json", false),
            ("demo-1", "/package/demo-1.json", false),
            ("demo", "/package/demo/revisions.json", false),
            ("org/demo", "/package/org/demo.json", false),
            ("demo.json", "/package/demo.json.json", false),
        ] {
            assert_eq!(matches("hackage", key, HACKAGE, None, path), accepted);
        }
    }

    #[test]
    fn hex_and_clojars_bind_whole_package_keys_and_separate_feed_types() {
        for (source, host, key, path) in [
            ("hex", "hex.pm", "sample_pkg", "/api/packages/sample_pkg"),
            ("clojure", "clojars.org", "demo", "/api/artifacts/demo"),
            (
                "clojure",
                "clojars.org",
                "org.sample/lib",
                "/api/artifacts/org.sample/lib",
            ),
            (
                "maven",
                "repo.clojars.org",
                "org.sample:lib",
                "/org/sample/lib/maven-metadata.xml",
            ),
        ] {
            assert!(matches(source, key, host, None, path));
            assert!(!matches(source, key, host, Some(8443), path));
            assert!(!matches(source, key, &format!("{host}."), None, path));
            assert!(!matches(
                source,
                key,
                host,
                None,
                &format!("{path}/releases")
            ));
            assert!(!matches(source, "other", host, None, path));
        }
        for (key, path) in [
            ("lib", "/api/artifacts/group/lib"),
            ("group/lib", "/api/artifacts/lib"),
            ("group/lib", "/api/artifacts/group%2Flib"),
            ("group/lib", "/api/artifacts/Group/lib"),
            ("group", "/api/groups/group"),
            ("group/sub/lib", "/api/artifacts/group/sub/lib"),
            ("group/", "/api/artifacts/group/"),
            ("group/lib", "/group/lib/maven-metadata.xml"),
        ] {
            assert!(!matches("clojure", key, "clojars.org", None, path));
        }
        for key in ["group/lib", "demo/releases/1.2.3", "group%2Flib"] {
            assert!(!matches(
                "hex",
                key,
                "hex.pm",
                None,
                &format!("/api/packages/{key}")
            ));
        }
        assert!(!matches(
            "hex",
            "demo",
            "hex.pm",
            None,
            "/api/repos/org/packages/demo"
        ));
        assert!(!matches(
            "maven",
            "org.sample:lib",
            "repo.clojars.org",
            None,
            "/maven2/org/sample/lib/maven-metadata.xml"
        ));
    }

    #[test]
    fn gradle_and_bazel_grants_exclude_distributions_and_module_sources() {
        for (key, path, allowed) in [
            ("gradle", "/versions/all", true),
            ("gradle", "/versions/current", false),
            ("other", "/versions/all", false),
            ("gradle", "/distributions/gradle-1.2.3-bin.zip", false),
        ] {
            assert_eq!(
                matches("gradle-version", key, "services.gradle.org", None, path),
                allowed
            );
        }
        for (name, path, allowed) in [
            ("rules_go", "/modules/rules_go/metadata.json", true),
            ("rules_go", "/modules/other/metadata.json", false),
            ("rules_go", "/modules/rules_go/1.0.0/source.json", false),
            ("rules_go", "/modules/rules_go/1.0.0/MODULE.bazel", false),
            ("rules_go/1.0", "/modules/rules_go/1.0/metadata.json", false),
        ] {
            assert_eq!(
                matches("bazel", name, "bcr.bazel.build", None, path),
                allowed
            );
        }
    }

    #[test]
    fn node_indexes_cannot_select_other_channels_or_package_names() {
        for path in ["/dist/index.json", "/download/release/index.json"] {
            assert!(matches("node-version", "node", "nodejs.org", None, path));
            assert!(!matches("node-version", "nodejs", "nodejs.org", None, path));
            assert!(!matches("node-version", "node", "nodejs.org.", None, path));
            assert!(!matches(
                "node-version",
                "node",
                "nodejs.org",
                Some(8443),
                path
            ));
        }
        for path in [
            "/dist/index.tab",
            "/download/nightly/index.json",
            "/dist/index.json/",
            "/dist/v24.0.0/node.exe",
        ] {
            assert!(!matches("node-version", "node", "nodejs.org", None, path));
        }
    }

    #[test]
    fn dart_and_jsr_require_one_exact_package_page() {
        for (host, source, package, path) in [
            ("jsr.io", "jsr", "@example/foo", "/@example/foo/meta.json"),
            ("pub.dev", "dart", "my_pkg", "/api/packages/my_pkg"),
        ] {
            assert!(matches(source, package, host, None, path));
            assert!(!matches(source, package, host, Some(8443), path));
            assert!(!matches(
                source,
                &package.to_ascii_uppercase(),
                host,
                None,
                path
            ));
            assert!(!matches(source, package, &format!("{host}."), None, path));
            assert!(matches(source, package, "mirror.invalid", None, "/index"));
        }
        for path in [
            "/@example%2Ffoo/meta.json",
            "/@example/other/meta.json",
            "/@other/foo/meta.json",
            "/@example/foo/1.0.0_meta.json",
            "/@example/foo/1.0.0/mod.ts",
        ] {
            assert!(!matches("jsr", "@example/foo", "jsr.io", None, path));
        }
        for id in [
            "example/foo",
            "@example",
            "@example/foo/sub",
            "@/foo",
            "@example/..",
        ] {
            assert!(!matches(
                "jsr",
                id,
                "jsr.io",
                None,
                &format!("/{id}/meta.json")
            ));
        }
        for path in [
            "/api/packages/other",
            "/api/packages/my_pkg/advisories",
            "/api/packages/my_pkg/versions/1.2.3",
            "/api/archives/my_pkg-1.2.3.tar.gz",
        ] {
            assert!(!matches("dart", "my_pkg", "pub.dev", None, path));
        }
        assert!(!matches(
            "dart",
            "other/versions/1",
            "pub.dev",
            None,
            "/api/packages/other/versions/1"
        ));
    }

    #[test]
    fn gitlab_paths_keep_user_group_and_subgroup_identity() {
        const HOST: &str = "gitlab.com";
        const ID: &str = "Org/Group/Tool";
        const PATH: &str = "/api/v4/projects/Org%2fGroup%2FTool/repository/tags";
        assert!(matches("gitlab-tags", ID, HOST, None, PATH));
        assert!(!matches("gitlab-tags", ID, HOST, Some(4430), PATH));
        assert!(!matches("gitlab-tags", ID, "gitlab.com.", None, PATH));
        assert!(matches(
            "gitlab-tags",
            "User/Repo",
            HOST,
            None,
            "/api/v4/projects/User%2FRepo/repository/tags"
        ));
        for id in [
            "Org/Tool",
            "Org/group/Tool",
            "org/Group/Tool",
            "Org/Group/tool",
            "Org/Group/Tool/",
            "Org%2fGroup/Tool",
        ] {
            assert!(!matches("gitlab-tags", id, HOST, None, PATH));
        }
        for encoded in [
            "1",
            "Org%2FTool",
            "Org/Group/Tool",
            "Org%2fGroup%252FTool",
            "Org%2fGroup%2FTool%00",
            "Org%2fGroup%2FTool%2f",
            "Org%2FGroup%2F%54ool",
        ] {
            assert!(!matches(
                "gitlab-tags",
                ID,
                HOST,
                None,
                &format!("/api/v4/projects/{encoded}/repository/tags")
            ));
        }
        for suffix in [
            "releases",
            "repository/tags/v1",
            "repository/files/README",
            "merge_requests",
            "packages/npm/demo",
        ] {
            assert!(!matches(
                "gitlab-tags",
                ID,
                HOST,
                None,
                &PATH.replace("repository/tags", suffix)
            ));
        }
        assert!(matches(
            "gitlab-tags",
            ID,
            "git.example.invalid",
            None,
            "/feed"
        ));
    }

    #[test]
    fn gitlab_registry_prefixes_select_only_matching_package_indexes() {
        const HOST: &str = "gitlab.com";
        for (prefix, valid) in [
            ("packages", true),
            ("projects/1/packages", true),
            ("groups/42/-/packages", true),
            ("projects/0/packages", false),
            ("projects/+1/packages", false),
            ("projects/02/packages", false),
            ("projects/1/repository/packages", false),
            ("projects/1%2F2/packages", false),
            ("groups/42/packages", false),
        ] {
            let npm = format!("/api/v4/{prefix}/npm/@org%2fdemo");
            let maven = format!("/api/v4/{prefix}/maven/org/demo/tool/maven-metadata.xml");
            assert_eq!(matches("npm", "@org/demo", HOST, None, &npm), valid);
            assert_eq!(matches("maven", "org.demo:tool", HOST, None, &maven), valid);
            assert!(!matches("npm", "@org/other", HOST, None, &npm));
            assert!(!matches("maven", "org.other:tool", HOST, None, &maven));
            assert!(!matches("npm", "@org/demo", HOST, None, &maven));
            assert!(!matches("maven", "org.demo:tool", HOST, None, &npm));
            assert!(!matches(
                "npm",
                "@org/demo",
                HOST,
                None,
                &format!("{npm}/-/demo.tgz")
            ));
        }
    }

    #[test]
    fn github_lists_require_the_package_repository_and_operation() {
        const HOST: &str = "api.github.com";
        for (source, list, other) in [
            ("github-tags", "tags", "releases"),
            ("github-releases", "releases", "tags"),
        ] {
            let name = "Example-Org/Tool.v2";
            let path = format!("/repos/example-org/tool.v2/{list}");
            assert!(matches(source, name, HOST, None, &path));
            assert!(!matches(source, name, HOST, Some(8443), &path));
            assert!(!matches(source, name, "api.github.com.", None, &path));
            for wrong in [
                "other/Tool.v2",
                "Example-Org/tool",
                "Example-Org/tool.v2/subdir",
            ] {
                assert!(!matches(source, wrong, HOST, None, &path));
            }
            for action in [
                other,
                "releases/latest",
                "releases/42/assets",
                "git/refs/tags",
                "tags/",
                "contents",
                "issues",
                "pulls",
                "actions/runs",
                "commits",
            ] {
                assert!(!matches(
                    source,
                    name,
                    HOST,
                    None,
                    &format!("/repos/{name}/{action}")
                ));
            }
            for package in [
                "org",
                "org/tool/sub",
                "org/tool.GIT",
                "org/..",
                "org/%2F",
                "/repo",
            ] {
                assert!(!matches(
                    source,
                    package,
                    HOST,
                    None,
                    &format!("/repos/{package}/{list}")
                ));
            }
            assert!(matches(
                source,
                name,
                "git.example.invalid",
                None,
                "/enterprise/feed"
            ));
        }
    }

    #[test]
    fn github_maven_binds_a_literal_registry_repository_and_coordinates() {
        const HOST: &str = "maven.pkg.github.com";
        const ID: &str = "org.example:demo";
        const PATH: &str = "/org-1/Tools.v2/org/example/demo/maven-metadata.xml";
        assert!(matches("maven", ID, HOST, None, PATH));
        assert!(!matches("maven", ID, HOST, Some(8443), PATH));
        assert!(!matches("maven", ID, &format!("{HOST}."), None, PATH));
        assert!(!matches("github-tags", "org-1/Tools.v2", HOST, None, PATH));
        assert!(!matches("maven", "org.other:demo", HOST, None, PATH));
        assert!(!matches("maven", "org.example:other", HOST, None, PATH));
        for prefix in [
            "",
            "/org-1",
            "//tools",
            "/org-1/",
            "/org-1/*",
            "/Org-1/tools",
            "/org-1/Tools.git",
            "/org-1/..",
            "/org-1/Tools%2Fother",
            "/org%2D1/tools",
            "/org-1/tools/extra",
        ] {
            let path = format!("{prefix}/org/example/demo/maven-metadata.xml");
            assert!(!matches("maven", ID, HOST, None, &path));
        }
    }

    #[test]
    fn maven_central_binds_group_directories_and_an_exact_artifact() {
        const ID: &str = "org.example:My.Library";
        const PATH: &str = "/maven2/org/example/My.Library/maven-metadata.xml";
        for host in ["repo.maven.apache.org", "repo1.maven.org"] {
            assert!(matches("maven", ID, host, None, PATH));
            assert!(!matches("maven", ID, host, Some(8443), PATH));
            assert!(!matches("maven", ID, &format!("{host}."), None, PATH));
            assert!(matches(
                "maven",
                "junit:junit",
                host,
                None,
                "/maven2/junit/junit/maven-metadata.xml"
            ));
            for path in [
                "/maven2/org/example/maven-metadata.xml",
                "/maven2/org.example/My.Library/maven-metadata.xml",
                "/maven2/org%2Fexample/My.Library/maven-metadata.xml",
                "/maven2/org/example/my.library/maven-metadata.xml",
                "/maven2/org/example/My/Library/maven-metadata.xml",
                "/maven2/org/example/My.Library/1.0/maven-metadata.xml",
                "/maven2/org/example/My.Library/1.0/My.Library-1.0.pom",
                "/maven2/org/example/My.Library/maven-metadata.xml.sha1",
                "/maven2/org/apache/maven/apache-maven/1.0/apache-maven-1.0-bin.zip",
            ] {
                assert!(!matches("maven", ID, host, None, path));
            }
            for (id, directory) in [
                ("org..example:demo", "org//example/demo"),
                ("org/example:demo", "org/example/demo"),
                ("org.example:demo:jar", "org/example/demo:jar"),
                ("org.example:", "org/example/"),
                ("org.example:..", "org/example/.."),
            ] {
                assert!(!matches(
                    "maven",
                    id,
                    host,
                    None,
                    &format!("/maven2/{directory}/maven-metadata.xml")
                ));
            }
        }
        assert!(matches(
            "maven",
            ID,
            "mirror.invalid",
            None,
            "/artifact-feed"
        ));
    }

    #[test]
    fn terraform_registry_keeps_provider_and_module_authority_separate() {
        const HOST: &str = "registry.terraform.io";
        for (source, other, prefix, package) in [
            (
                "terraform-provider",
                "terraform-module",
                "providers",
                "hashicorp/random",
            ),
            (
                "terraform-module",
                "terraform-provider",
                "modules",
                "example/network/aws",
            ),
        ] {
            let path = format!("/v1/{prefix}/{package}/versions");
            let full = format!("{HOST}/{package}");
            assert!(matches(source, package, HOST, None, &path));
            assert!(matches(source, &full, HOST, None, &path));
            assert!(!matches(other, package, HOST, None, &path));
            assert!(!matches(source, package, HOST, Some(8443), &path));
            assert!(!matches(
                source,
                package,
                "registry.terraform.io.",
                None,
                &path
            ));
            assert!(!matches(
                source,
                &format!("mirror.invalid/{package}"),
                HOST,
                None,
                &path
            ));
            for part in package.split('/') {
                assert!(!matches(
                    source,
                    package,
                    HOST,
                    None,
                    &path.replace(part, "other")
                ));
            }
            for suffix in [
                "download",
                "1.2.3/download/linux/amd64",
                "versions/",
                "versions/1.0.0",
            ] {
                assert!(!matches(
                    source,
                    package,
                    HOST,
                    None,
                    &path.replace("versions", suffix)
                ));
            }
            assert!(matches(source, package, "registry.invalid", None, "/feed"));
        }
        for (source, prefix, id) in [
            ("terraform-provider", "providers", "hashicorp"),
            (
                "terraform-provider",
                "providers",
                "mirror.invalid/hashicorp",
            ),
            ("terraform-provider", "providers", "example/network/aws"),
            ("terraform-module", "modules", "hashicorp/random"),
            ("terraform-module", "modules", "example//aws"),
            ("terraform-module", "modules", "example/network/aws/vpc"),
        ] {
            assert!(!matches(
                source,
                id,
                HOST,
                None,
                &format!("/v1/{prefix}/{id}/versions")
            ));
        }
    }

    #[test]
    fn go_list_preserves_module_case_and_binds_only_the_version_list() {
        const HOST: &str = "proxy.golang.org";
        const MODULE: &str = "github.com/Azure/Go-Tool/v2";
        const PATH: &str = "/github.com/!azure/!go-!tool/v2/@v/list";
        assert!(matches("go", MODULE, HOST, None, PATH));
        assert!(!matches("go", MODULE, HOST, Some(8443), PATH));
        assert!(!matches("go", MODULE, "proxy.golang.org.", None, PATH));
        assert!(!matches("golang-version", MODULE, HOST, None, PATH));
        for (module, wire) in [
            ("golang.org/x/mod", "golang.org/x/mod"),
            ("example.org", "example.org"),
            ("gopkg.in/yaml.v3", "gopkg.in/yaml.v3"),
            ("example.org/HTTP_API/v3", "example.org/!h!t!t!p_!a!p!i/v3"),
            ("example.org/~org/tool", "example.org/~org/tool"),
        ] {
            assert!(matches(
                "go",
                module,
                HOST,
                None,
                &format!("/{wire}/@v/list")
            ));
        }
        for module in [
            "github.com/azure/Go-Tool/v2",
            "github.com/!azure/!go-!tool/v2",
            "github.com/Azure/Go-Tool",
            "github.com/Azure/Go-Tool/v3",
        ] {
            assert!(!matches("go", module, HOST, None, PATH));
        }
        for module in [
            "internal",
            "-foo.org/pkg",
            "foo.org//pkg",
            "foo.org/a.",
            "foo.org/.mod",
            "foo.org/b@c",
        ] {
            assert!(!matches(
                "go",
                module,
                HOST,
                None,
                &format!("/{module}/@v/list")
            ));
        }
        for path in [
            "/github.com/Azure/Go-Tool/v2/@v/list",
            "/github.com/%21azure/!go-!tool/v2/@v/list",
            "/github.com/!azure/!go-!tool/v2/@latest",
            "/github.com/!azure/!go-!tool/v2/@v/list/",
            "/github.com/!azure/!go-!tool/v2/@v/v2.1.0.mod",
            "/github.com/!azure/!go-!tool/v2/@v/v2.1.0.zip",
        ] {
            assert!(!matches("go", MODULE, HOST, None, path));
        }
        assert!(matches("go", MODULE, "mirror.invalid", None, "/feed"));
    }

    #[test]
    fn packagist_grants_bind_one_vendor_and_project_for_each_p2_page() {
        const HOST: &str = "repo.packagist.org";
        for name in [
            "example/demo",
            "vendor-2/tool--kit",
            "symfony/console",
            "a1.b_c/d.e_f",
        ] {
            for suffix in [".json", "~dev.json"] {
                let path = format!("/p2/{name}{suffix}");
                assert!(matches("packagist", name, HOST, None, &path));
                assert!(!matches("packagist", name, HOST, Some(8443), &path));
                assert!(!matches(
                    "packagist",
                    name,
                    "repo.packagist.org.",
                    None,
                    &path
                ));
            }
        }
        for name in [
            "example",
            "Example/demo",
            "example/demo~dev",
            "a--b/demo",
            "a/b---c",
            "a/b._c",
            "a/-b",
            "a/b.",
            "a/b/c",
            "a/",
            "/b",
        ] {
            assert!(!matches(
                "packagist",
                name,
                HOST,
                None,
                &format!("/p2/{name}.json")
            ));
        }
        for path in [
            "/packages.json",
            "/p2/example/other.json",
            "/p2/other/demo~dev.json",
            "/p2/example/demo.json/",
            "/p2/example/demo~other.json",
            "/p2/example%2Fdemo.json",
        ] {
            assert!(!matches("packagist", "example/demo", HOST, None, path));
        }
        assert!(matches(
            "packagist",
            "example/demo",
            "mirror.invalid",
            None,
            "/feed"
        ));
    }

    #[test]
    fn nuget_version_index_binds_lowercase_id_without_folding_punctuation() {
        const HOST: &str = "api.nuget.org";
        const ID: &str = "Newtonsoft.Json";
        const PATH: &str = "/v3-flatcontainer/newtonsoft.json/index.json";
        assert!(matches("nuget", ID, HOST, None, PATH));
        assert!(matches("nuget", "newtonsoft.json", HOST, None, PATH));
        assert!(matches(
            "nuget",
            "Tool_Cli-2",
            HOST,
            None,
            "/v3-flatcontainer/tool_cli-2/index.json"
        ));
        assert!(!matches("nuget", "newtonsoft-json", HOST, None, PATH));
        assert!(!matches("nuget", ID, "api.nuget.org.", None, PATH));
        assert!(!matches("nuget", ID, HOST, Some(8443), PATH));
        for path in [
            "/v3/index.json",
            "/v3-flatcontainer/other/index.json",
            "/v3-flatcontainer/Newtonsoft.Json/index.json",
            "/v3-flatcontainer/newtonsoft%2ejson/index.json",
            "/v3-flatcontainer/newtonsoft.json/13.0.3/newtonsoft.json.13.0.3.nupkg",
            "/v3-flatcontainer/newtonsoft.json/13.0.3/newtonsoft.json.nuspec",
            "/v3-flatcontainer/newtonsoft.json/index.json/",
        ] {
            assert!(!matches("nuget", ID, HOST, None, path));
        }
        assert!(matches(
            "nuget",
            ID,
            "nuget.example.invalid",
            Some(8443),
            "/feed"
        ));
    }

    #[test]
    fn python_project_grants_only_cover_the_matching_release_index() {
        fn allows(name: &str, host: &str, port: Option<u16>, path: &str) -> bool {
            matches("pypi", name, host, port, path)
        }
        for project in ["my-demo", "MY_demo", "My..Demo"] {
            let path = format!("/pypi/{project}/json");
            assert!(allows("My._Demo", "pypi.org", None, &path));
            assert!(!allows("_my-demo", "pypi.org", None, &path));
            assert!(!allows("my-demo", "pypi.org.", None, &path));
            assert!(!allows("my-demo", "pypi.org", Some(8443), &path));
        }
        for path in [
            "/pypi/other/json",
            "/pypi/mydemo/json",
            "/pypi/my-demo-/json",
            "/pypi/-my-demo/json",
            "/pypi/my%2Ddemo/json",
            "/pypi/my-demo/1.0.0/json",
            "/simple/my-demo/",
        ] {
            assert!(!allows("my-demo", "pypi.org", None, path));
        }
        assert!(allows("my-demo", "registry.invalid", Some(8443), "/feed"));
    }

    #[test]
    fn crate_metadata_is_distinct_from_receipts_and_downloads() {
        let approved = "/api/v1/crates/serde_json";
        for path in [approved, "/api/v1/crates/serde_json/versions"] {
            assert!(matches("crate", "serde_json", "crates.io", None, path));
            assert!(!matches("crate", "serde", "crates.io", None, path));
            assert!(!matches(
                "crate",
                "serde_json",
                "crates.io",
                Some(8443),
                path
            ));
        }
        for path in [
            "/api/v1/crates/serde_json/1.0.0",
            "/api/v1/crates/serde_json/1.0.0/download",
            "/api/v1/crates/serde_json%2Fversions",
            "/api/v1/crates/serde_json/owners",
        ] {
            assert!(!matches("crate", "serde_json", "crates.io", None, path));
        }
    }

    #[test]
    fn gem_version_feeds_cannot_swap_names_or_origins() {
        let feed = "/api/v1/versions/rake.json";
        for host in [GEMS, "api.rubygems.org"] {
            assert!(matches("rubygems", "rake", host, None, feed));
            assert!(!matches("rubygems", "rails", host, None, feed));
            assert!(!matches("rubygems", "rake", host, Some(8443), feed));
            assert!(!matches("rubygems", "rake", host, None, "/gems/rake"));
            assert!(!matches("npm", "rake", host, None, "/rake"));
        }
        assert!(!matches("rubygems", "rake", NPM, None, feed));
        assert!(!matches("npm", "demo", NPM, Some(8443), "/demo"));
        assert!(!matches(
            "npm",
            "demo",
            "registry.npmjs.org.",
            None,
            "/other"
        ));
        for source in ["npm", "rubygems"] {
            assert!(matches(
                source,
                "demo",
                "mirror.invalid",
                Some(8443),
                "/feed"
            ));
        }
    }
}
