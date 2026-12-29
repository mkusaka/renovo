//! The trusted supervisor obtains provenance independently of resolver output.
use super::{batch::Release, exact_version, package_name, parse, provenance};
use serde::Deserialize;
use url::Url;

const INVALID: &str = "invalid release receipt";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    manager: String,
    file: String,
    package: String,
    version: String,
}

impl Target {
    fn endpoint(&self) -> Result<Url, &'static str> {
        let name = &self.package;
        let v = &self.version;
        let parsed = exact_version(v).map_err(|_| INVALID)?;
        if !parsed.pre.is_empty() || !parsed.build.is_empty() {
            return Err(INVALID);
        }
        if !crate::git::valid_path(&self.file) || !package_name(name) {
            return Err(INVALID);
        }
        let (manifest, url) = match self.manager.as_str() {
            "npm" => (
                "package.json",
                format!(
                    "https://registry.npmjs.org/{}/{v}",
                    name.replace('/', "%2f")
                ),
            ),
            "cargo" if !name.contains(['/', '.']) => (
                "Cargo.toml",
                format!("https://crates.io/api/v1/crates/{name}/{v}"),
            ),
            "bundler" if !name.contains('/') => (
                "Gemfile",
                format!("https://rubygems.org/api/v2/rubygems/{name}/versions/{v}.json"),
            ),
            _ => return Err(INVALID),
        };
        if self.file.rsplit('/').next() != Some(manifest) {
            return Err(INVALID);
        }
        Url::parse(&url).map_err(|_| INVALID)
    }

    fn receipt(self, bytes: &[u8]) -> Result<Release, &'static str> {
        let doc = parse(std::str::from_utf8(bytes).map_err(|_| INVALID)?).map_err(|_| INVALID)?;
        let Self {
            manager,
            file,
            package,
            version,
        } = self;
        let checksum = |v: &serde_json::Value| {
            v.as_str()
                .filter(|s| {
                    s.len() == 64
                        && s.bytes()
                            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                })
                .map(String::from)
                .ok_or(INVALID)
        };
        match manager.as_str() {
            "npm" if doc["name"] == package && doc["version"] == version => {
                let leaf = package.rsplit('/').next().ok_or(INVALID)?;
                let resolved =
                    format!("https://registry.npmjs.org/{package}/-/{leaf}-{version}.tgz");
                let integrity = doc["dist"]["integrity"].as_str().ok_or(INVALID)?;
                if doc["dist"]["tarball"] != resolved
                    || !provenance(&resolved, integrity)
                    || [
                        "dependencies",
                        "optionalDependencies",
                        "peerDependencies",
                        "bundleDependencies",
                        "bundledDependencies",
                    ]
                    .iter()
                    .any(|k| {
                        doc.get(k).is_some_and(|v| {
                            !v.as_object().is_some_and(serde_json::Map::is_empty)
                                && !v.as_array().is_some_and(Vec::is_empty)
                        })
                    })
                    || ["preinstall", "install", "postinstall"]
                        .iter()
                        .any(|k| doc["scripts"].get(k).is_some())
                {
                    return Err(INVALID);
                }
                Ok(Release::Npm {
                    file,
                    package,
                    version,
                    resolved,
                    integrity: integrity.into(),
                })
            }
            "cargo"
                if doc["version"]["crate"] == package
                    && doc["version"]["num"] == version
                    && doc["version"]["yanked"] == false =>
            {
                Ok(Release::Cargo {
                    file,
                    package,
                    version,
                    checksum: checksum(&doc["version"]["checksum"])?,
                })
            }
            "bundler"
                if doc["name"] == package
                    && doc["version"] == version
                    && doc["platform"] == "ruby"
                    && doc["dependencies"]["runtime"]
                        .as_array()
                        .is_some_and(Vec::is_empty) =>
            {
                Ok(Release::Bundler {
                    file,
                    package,
                    version,
                    checksum: checksum(&doc["sha"])?,
                })
            }
            _ => Err(INVALID),
        }
    }
}

/// One trusted target per invocation. No credentials, URLs or raw response in the interface.
pub fn fetch(input: &[u8]) -> Result<Release, &'static str> {
    if input.len() > 4096 {
        return Err(INVALID);
    }
    let target: Target = serde_json::from_slice(input).map_err(|_| INVALID)?;
    let response = crate::isolation::public_release(&target.endpoint()?)
        .map_err(|_| "registry read failed")?;
    target.receipt(&response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn target(manager: &str, file: &str) -> Target {
        Target {
            manager: manager.into(),
            file: file.into(),
            package: "demo".into(),
            version: "1.2.3".into(),
        }
    }

    #[test]
    fn fixed_origins_and_exact_manifests() {
        for (manager, file, host) in [
            ("npm", "ui/package.json", "registry.npmjs.org"),
            ("cargo", "Cargo.toml", "crates.io"),
            ("bundler", "Gemfile", "rubygems.org"),
        ] {
            let mut t = target(manager, file);
            assert_eq!(t.endpoint().unwrap().host_str(), Some(host));
            for package in ["../demo", "demo?token", "demo#v", "https://other.invalid"] {
                t.package = package.into();
                assert!(t.endpoint().is_err());
            }
        }
        assert!(target("npm", "Gemfile").endpoint().is_err());
        assert!(target("cargo", "../Cargo.toml").endpoint().is_err());
        assert!(fetch(br#"{"manager":"npm","package":"demo","file":"package.json","version":"1.2.3","endpoint":"https://example.invalid"}"#).is_err());
    }

    #[test]
    fn reject_wrong_identity_artifact_and_runtime_dependencies() {
        let sha = "a".repeat(64);
        let npm = json!({"name":"demo","version":"1.2.3","dist":{"tarball":"https://registry.npmjs.org/demo/-/demo-1.2.3.tgz","integrity":format!("sha512-{}==","A".repeat(86))}});
        let cargo = json!({"version":{"crate":"demo","num":"1.2.3","yanked":false,"checksum":sha}});
        let gem = json!({"name":"demo","version":"1.2.3","platform":"ruby","dependencies":{"runtime":[]},"sha":sha});
        for (manager, file, doc, paths) in [
            (
                "npm",
                "package.json",
                npm,
                vec!["/name", "/version", "/dist/tarball", "/dist/integrity"],
            ),
            (
                "cargo",
                "Cargo.toml",
                cargo,
                vec![
                    "/version/num",
                    "/version/crate",
                    "/version/yanked",
                    "/version/checksum",
                ],
            ),
            (
                "bundler",
                "Gemfile",
                gem,
                vec![
                    "/name",
                    "/sha",
                    "/version",
                    "/platform",
                    "/dependencies/runtime",
                ],
            ),
        ] {
            let record = target(manager, file)
                .receipt(doc.to_string().as_bytes())
                .unwrap();
            assert_eq!(serde_json::to_value(record).unwrap()["manager"], manager);
            for path in paths {
                let mut bad = doc.clone();
                *bad.pointer_mut(path).unwrap() = json!("changed");
                assert!(
                    target(manager, file)
                        .receipt(bad.to_string().as_bytes())
                        .is_err()
                );
            }
            if manager == "npm" {
                for key in ["dependencies", "scripts"] {
                    let mut bad = doc.clone();
                    bad[key] = json!({"install":"1.0.0"});
                    assert!(
                        target(manager, file)
                            .receipt(bad.to_string().as_bytes())
                            .is_err()
                    );
                }
            }
        }
    }
}
