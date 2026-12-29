//! Independent npm, Cargo and Bundler lockfile checks for exact direct dependencies.
//! The caller must validate the edited manifest against the update plan and
//! supply provenance obtained independently of the worker and its artifacts.
pub mod batch;
pub mod bun;
pub mod bundler;
pub mod cargo;
pub mod go_sums;
pub mod gradle;
mod graph;
pub(crate) use graph::ReviewedPins;
pub mod homebrew;
mod leaf;
pub mod native;
pub mod npm;
pub mod pip;
pub mod pnpm;
pub mod receipt;
pub mod shared;
pub mod yarn;

use semver::Version;
use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt;
use url::Url;

/// A trusted release of a direct leaf package without install scripts.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpmRelease<'a> {
    pub package: &'a str,
    pub version: &'a str,
    pub resolved: &'a str,
    pub integrity: &'a str,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckedRelease<'a> {
    package: &'a str,
    version: &'a str,
    checksum: &'a str,
}

// Reject duplicate (including escaped) object keys rather than silently
// accepting the last value. Restrict numbers to integers to avoid rounding.
pub(crate) struct Strict(pub(crate) Value);
struct StrictVisitor;

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor)
    }
}

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Strict;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unambiguous JSON")
    }

    fn visit_unit<E>(self) -> Result<Strict, E> {
        Ok(Strict(Value::Null))
    }
    fn visit_bool<E>(self, v: bool) -> Result<Strict, E> {
        Ok(Strict(v.into()))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Strict, E> {
        Ok(Strict(v.into()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Strict, E> {
        Ok(Strict(v.into()))
    }
    fn visit_str<E>(self, v: &str) -> Result<Strict, E> {
        Ok(Strict(v.into()))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Strict, A::Error> {
        let mut array = Vec::new();
        while let Some(Strict(value)) = seq.next_element()? {
            array.push(value);
        }
        Ok(Strict(Value::Array(array)))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Strict, A::Error> {
        let mut object = Map::new();
        while let Some((key, Strict(value))) = map.next_entry::<String, Strict>()? {
            if object.insert(key, value).is_some() {
                return Err(A::Error::custom("duplicate key"));
            }
        }
        Ok(Strict(Value::Object(object)))
    }
}

fn parse(input: &str) -> Result<Value, String> {
    if input.len() > 8 * 1024 * 1024 {
        return Err("oversized npm input".into());
    }
    serde_json::from_str::<Strict>(input)
        .map(|s| s.0)
        .map_err(|_| "unsupported npm JSON".into())
}

pub(crate) fn package_name(name: &str) -> bool {
    fn component(s: &str) -> bool {
        s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-._".contains(&b))
    }
    name.len() <= 214
        && match name.strip_prefix('@') {
            Some(rest) => rest
                .split_once('/')
                .is_some_and(|(scope, package)| component(scope) && component(package)),
            None => component(name),
        }
}

fn provenance(resolved: &str, integrity: &str) -> bool {
    Url::parse(resolved).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() != "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && url.as_str() == resolved
    }) && sha512_integrity(integrity)
}

fn sha512_integrity(integrity: &str) -> bool {
    integrity.strip_prefix("sha512-").is_some_and(|s| {
        let bytes = s.as_bytes();
        bytes.len() == 88
            && bytes.ends_with(b"==")
            && b"AQgw".contains(&bytes[85])
            && bytes[..86]
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(b))
    })
}

fn exact_version(value: &str) -> Result<Version, String> {
    Version::parse(value).map_err(|_| "expected exact npm version".into())
}

/// Reconstruct the permitted lockfile change from the trusted base and release
/// records. All JSON outside these exact replacements must remain unchanged.
pub fn validate_npm(
    original_manifest: &str,
    edited_manifest: &str,
    original_lock: &str,
    candidate_lock: &str,
    trusted: &[NpmRelease<'_>],
) -> Result<(), String> {
    let (manifest, expected) = expected_npm(original_manifest, original_lock, trusted)?;
    if manifest != parse(edited_manifest)? || expected != parse(candidate_lock)? {
        return Err("unexpected npm manifest or graph change".into());
    }
    Ok(())
}

fn expected_npm(
    original_manifest: &str,
    original_lock: &str,
    trusted: &[NpmRelease<'_>],
) -> Result<(Value, Value), String> {
    let mut manifest = parse(original_manifest)?;
    let mut expected = parse(original_lock)?;
    if trusted.is_empty()
        || expected["lockfileVersion"].as_u64() != Some(3)
        || expected.get("dependencies").is_some()
        || [
            "workspaces",
            "overrides",
            "optionalDependencies",
            "peerDependencies",
            "bundledDependencies",
            "bundleDependencies",
        ]
        .iter()
        .any(|key| manifest.get(*key).is_some())
    {
        return Err("unsupported npm graph".into());
    }
    let root = &expected["packages"][""];
    if !root.is_object()
        || !manifest.is_object()
        || ["dependencies", "devDependencies"].iter().any(|key| {
            manifest.get(*key) != root.get(*key)
                || manifest.get(*key).is_some_and(|v| !v.is_object())
        })
    {
        return Err("manifest and lock root disagree".into());
    }
    let mut names = BTreeSet::new();
    for release in trusted {
        let name = release.package;
        if !package_name(name)
            || !names.insert(name)
            || !provenance(release.resolved, release.integrity)
        {
            return Err("invalid or repeated trusted npm release".into());
        }
        let section = match (
            manifest["dependencies"].get(name),
            manifest["devDependencies"].get(name),
        ) {
            (Some(_), None) => "dependencies",
            (None, Some(_)) => "devDependencies",
            _ => return Err("expected one direct dependency declaration".into()),
        };
        let from = manifest[section][name]
            .as_str()
            .ok_or("invalid npm version")?;
        let key = format!("node_modules/{name}");
        let node = expected["packages"]
            .get(&key)
            .ok_or("missing npm package")?;
        if exact_version(release.version)?
            .cmp_precedence(&exact_version(from)?)
            .is_le()
            || node["version"].as_str() != Some(from)
            || !node["resolved"].is_string()
            || !node["integrity"].is_string()
            || node.get("name").is_some_and(|n| n != name)
            || [
                "link",
                "inBundle",
                "hasInstallScript",
                "dependencies",
                "optionalDependencies",
                "peerDependencies",
                "bundleDependencies",
                "bundledDependencies",
            ]
            .iter()
            .any(|field| node.get(*field).is_some())
        {
            return Err("expected an existing exact leaf upgrade".into());
        }
        manifest[section][name] = release.version.into();
        expected["packages"][""][section][name] = release.version.into();
        let node = &mut expected["packages"][key];
        node["version"] = release.version.into();
        node["resolved"] = release.resolved.into();
        node["integrity"] = release.integrity.into();
    }
    Ok((manifest, expected))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    file: String,
    original_manifest: String,
    original_lock: String,
    candidate_lock: String,
    #[serde(borrow)]
    trusted: Vec<NpmRelease<'a>>,
}

/// Validate one npm artifact using the trusted supervisor's release list.
/// This decision is relative to its inputs. It never authenticates the submitter
/// or makes any mutation. Do not expose the complete request to a worker.
pub fn validate_request(input: &[u8]) -> Result<Value, String> {
    if input.len() > 32 * 1024 * 1024 {
        return Err("npm validation request too large".into());
    }
    let request: Request<'_> =
        serde_json::from_slice(input).map_err(|_| "invalid npm validation request")?;
    let file = request.file;
    if file.rsplit('/').next() != Some("package.json")
        || request.trusted.is_empty()
        || request.trusted.len() > 256
    {
        return Err("expected a package.json with 1 to 256 approved upgrades".into());
    }
    let deps = crate::providers::extract(&file, &request.original_manifest)
        .map_err(|_| "invalid npm manifest")?;
    let mut updates = Vec::with_capacity(request.trusted.len());
    for release in &request.trusted {
        let mut matches = deps
            .iter()
            .filter(|dep| dep.manager == "npm" && dep.name == release.package);
        let dep = matches.next().ok_or("unmatched npm release")?;
        if matches.next().is_some() {
            return Err("ambiguous npm dependency".into());
        }
        updates.push(crate::Update {
            dep: dep.clone(),
            next: release.version.to_owned(),
        });
    }
    let group = crate::Group {
        name: "approved npm upgrades".into(),
        updates,
    };
    let originals = std::collections::BTreeMap::from([(file.clone(), request.original_manifest)]);
    let staged = crate::publish::reconstruct(&group, &originals)
        .map_err(|_| "unsupported npm update plan")?;
    let edited = staged.get(&file).ok_or("missing edited npm manifest")?;
    validate_npm(
        &originals[&file],
        edited,
        &request.original_lock,
        &request.candidate_lock,
        &request.trusted,
    )?;
    Ok(serde_json::json!({"schema":1, "verified":true, "updates":group.updates.len()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BEFORE: &str = r#"{"dependencies":{"@org/demo":"1.0.0"}}"#;
    const AFTER: &str = r#"{"dependencies":{"@org/demo":"1.1.0"}}"#;

    fn release() -> NpmRelease<'static> {
        NpmRelease {
            package: "@org/demo",
            version: "1.1.0",
            resolved: "https://registry.example.invalid/demo-1.1.0.tgz",
            integrity: "sha512-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==",
        }
    }

    fn lock(version: &str) -> Value {
        json!({"lockfileVersion":3,"packages":{
            "":{"dependencies":{"@org/demo":version}},
            "node_modules/@org/demo":{"version":version,"resolved":format!("https://registry.example.invalid/demo-{version}.tgz"),"integrity":release().integrity},
            "node_modules/other":{"version":"3.0.0"}
        }})
    }

    #[test]
    fn trusted_exact_upgrade_only() {
        let base = lock("1.0.0").to_string();
        let next = lock("1.1.0").to_string();
        assert_eq!(
            validate_npm(BEFORE, AFTER, &base, &next, &[release()]),
            Ok(())
        );
        assert!(validate_npm(BEFORE, BEFORE, &base, &next, &[release()]).is_err());
        assert!(validate_npm(BEFORE, AFTER, &base, &next, &[release(), release()]).is_err());
        assert!(validate_npm(BEFORE, AFTER, &base, &next, &[]).is_err());
        assert!(parse(r#"{"a":1,"\u0061":1}"#).is_err());
    }

    #[test]
    fn unrelated_changes_and_substituted_provenance_are_rejected() {
        let base = lock("1.0.0").to_string();
        for pointer in [
            "/packages/node_modules~1other/version",
            "/packages/node_modules~1@org~1demo/resolved",
            "/packages/node_modules~1@org~1demo/integrity",
            "/packages//dependencies/@org~1demo",
        ] {
            let mut next = lock("1.1.0");
            *next.pointer_mut(pointer).unwrap() = "unexpected".into();
            assert!(validate_npm(BEFORE, AFTER, &base, &next.to_string(), &[release()]).is_err());
        }
        let mut next = lock("1.1.0");
        next["packages"]["node_modules/@org/demo"]["hasInstallScript"] = true.into();
        assert!(validate_npm(BEFORE, AFTER, &base, &next.to_string(), &[release()]).is_err());
    }
}
