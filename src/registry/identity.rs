//! Compare the identity carried by a page with the supervisor's grant.
//! Many tag/version feeds carry no identity. Their endpoint must be trusted.
use serde_json::Value;

const MISMATCH: &str = "inconsistent registry package identity";

fn valid_python_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphanumeric)
        && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(byte))
}

// URL and response checks must agree on valid names, including both
// boundary characters, before ignoring separator runs.
pub(crate) fn matches_python_project(left: &str, right: &str) -> bool {
    valid_python_name(left) && valid_python_name(right) && same_python_name(left, right)
}

// Compare normalized components directly. Neither name needs a lowercase copy.
fn same_python_name(left: &str, right: &str) -> bool {
    let mut parts = right.split(['.', '_', '-']).filter(|s| !s.is_empty());
    for part in left.split(['.', '_', '-']).filter(|s| !s.is_empty()) {
        if !parts.next().is_some_and(|s| part.eq_ignore_ascii_case(s)) {
            return false;
        }
    }
    parts.next().is_none()
}

// Module pages expose the owner, module and a slug for every release.
// An unrelated row invalidates the whole page, even if later filtered.
pub(super) fn puppet_module(slug: &str, data: &Value) -> Result<(), String> {
    let (owner, name) = slug.split_once('-').ok_or(MISMATCH)?;
    if data.get("slug").and_then(Value::as_str) != Some(slug)
        || data.get("name").and_then(Value::as_str) != Some(name)
        || data.pointer("/owner/slug").and_then(Value::as_str) != Some(owner)
        || data.get("results").is_some()
    {
        return Err(MISMATCH.into());
    }
    for row in data
        .get("releases")
        .and_then(Value::as_array)
        .ok_or(MISMATCH)?
    {
        let version = row.get("version").and_then(Value::as_str).ok_or(MISMATCH)?;
        let suffix = row
            .get("slug")
            .and_then(Value::as_str)
            .and_then(|key| key.strip_prefix(slug))
            .and_then(|tail| tail.strip_prefix('-'));
        if suffix != Some(version)
            || version.len() > 512
            || semver::Version::parse(version).is_err()
        {
            return Err(MISMATCH.into());
        }
    }
    Ok(())
}

// Never follow the channel's URLs. A runtime release may carry SDKs from
// several feature bands, but they must stay in the approved major.minor.
pub(super) fn dotnet_sdk(channel: &str, data: &Value) -> Result<(), String> {
    let in_channel = |value: &Value| {
        value.as_str().is_some_and(|v| {
            v.len() <= 512
                && v.strip_prefix(channel)
                    .is_some_and(|tail| tail.starts_with('.'))
                && semver::Version::parse(v).is_ok()
        })
    };
    if data.get("channel-version").and_then(Value::as_str) != Some(channel)
        || data.get("latest-sdk").is_some_and(|v| !in_channel(v))
    {
        return Err(MISMATCH.into());
    }
    for row in data
        .get("releases")
        .and_then(Value::as_array)
        .ok_or(MISMATCH)?
    {
        if !row.get("release-version").is_some_and(in_channel) {
            return Err(MISMATCH.into());
        }
        for sdk in row.get("sdks").and_then(Value::as_array).ok_or(MISMATCH)? {
            if !sdk.get("version").is_some_and(in_channel) {
                return Err(MISMATCH.into());
            }
        }
    }
    Ok(())
}

// Clojars assigns the same group and artifact for a single-part path.
// Dependency coordinates belong to other artifacts and are never selected.
pub(super) fn clojars(name: &str, data: &Value) -> Result<(), String> {
    let (group, artifact) = name.split_once('/').unwrap_or((name, name));
    if data.get("group_name").and_then(Value::as_str) != Some(group)
        || data.get("jar_name").and_then(Value::as_str) != Some(artifact)
    {
        return Err(MISMATCH.into());
    }
    if let Some(rows) = data.get("recent_versions").and_then(Value::as_array) {
        for row in rows {
            if row.get("group_name").is_some_and(|value| value != group)
                || row.get("jar_name").is_some_and(|value| value != artifact)
            {
                return Err(MISMATCH.into());
            }
        }
    }
    Ok(())
}

// A private repository can publish a package with the same bare name.
// The public catalog and its embedded release references must agree.
pub(super) fn hexpm(name: &str, data: &Value) -> Result<(), String> {
    let url = data.get("url").and_then(Value::as_str).ok_or(MISMATCH)?;
    if data.get("name").and_then(Value::as_str) != Some(name)
        || data.get("repository").and_then(Value::as_str) != Some("hexpm")
        || url.strip_prefix("https://hex.pm/api/packages/") != Some(name)
    {
        return Err(MISMATCH.into());
    }
    if let Some(retirements) = data.get("retirements") {
        for note in retirements.as_object().ok_or(MISMATCH)?.values() {
            if !note.get("reason").is_some_and(Value::is_string) {
                return Err("invalid Hex retirement".into());
            }
        }
    }
    let rows = data
        .get("releases")
        .and_then(Value::as_array)
        .ok_or(MISMATCH)?;
    for row in rows {
        let version = row.get("version").and_then(Value::as_str).ok_or(MISMATCH)?;
        if version.len() > 512
            || semver::Version::parse(version).is_err()
            || row.get("url").is_some_and(|link| {
                link.as_str()
                    .and_then(|s| s.strip_prefix(url))
                    .and_then(|s| s.strip_prefix("/releases/"))
                    != Some(version)
            })
            || row.get("repository").is_some_and(|repo| repo != "hexpm")
            || row.get("package").is_some_and(|pkg| pkg != name)
        {
            return Err(MISMATCH.into());
        }
    }
    Ok(())
}

// Only the exact Anaconda route can select this stronger contract. A
// versions array alone cannot distinguish channels publishing the same key.
pub(super) fn anaconda(full_name: &str, data: &Value) -> Result<(), String> {
    let (owner, name) = full_name.split_once('/').ok_or(MISMATCH)?;
    if data.get("full_name").and_then(Value::as_str) != Some(full_name)
        || data.get("name").and_then(Value::as_str) != Some(name)
        || data.pointer("/owner/login").and_then(Value::as_str) != Some(owner)
        || !data
            .get("package_types")
            .and_then(Value::as_array)
            .is_some_and(|types| types.len() == 1 && types[0] == "conda")
    {
        return Err(MISMATCH.into());
    }
    if let Some(files) = data.get("files") {
        for file in files.as_array().ok_or(MISMATCH)? {
            let fields = file.as_object().ok_or(MISMATCH)?;
            if fields
                .get("distribution_type")
                .is_some_and(|kind| kind != "conda")
                || fields.get("type").is_some_and(|kind| kind != "conda")
                || fields.get("attrs").is_some_and(|attrs| {
                    !attrs.is_object() || attrs.get("name").is_some_and(|id| id != name)
                })
            {
                return Err(MISMATCH.into());
            }
        }
    }
    Ok(())
}

pub(super) fn json(source: &str, expected: &str, data: &Value) -> Result<(), String> {
    if source == "pypi" && !valid_python_name(expected) {
        return Err(MISMATCH.into());
    }
    let check = |value: Option<&Value>| -> Result<(), String> {
        let Some(value) = value else {
            return Ok(());
        };
        let name = value.as_str().ok_or(MISMATCH)?;
        if name == expected
            || source == "pypi" && valid_python_name(name) && same_python_name(name, expected)
            || source == "docker"
                && !expected.contains('/')
                && name.strip_prefix("library/") == Some(expected)
        {
            return Ok(());
        }
        Err(MISMATCH.into())
    };
    match source {
        "npm" | "unity3d" | "unity3d-packages" => {
            check(data.get("name"))?;
            if let Some(versions) = data.get("versions").and_then(Value::as_object) {
                for package in versions.values() {
                    check(package.get("name"))?;
                }
            }
        }
        "crate" => {
            check(data.pointer("/crate/id"))?;
            check(data.pointer("/crate/name"))?;
            if let Some(versions) = data.get("versions").and_then(Value::as_array) {
                for item in versions {
                    check(item.get("crate"))?;
                }
            }
        }
        "orb" => check(data.pointer("/data/orb/name"))?,
        "buildpacks-registry" => check(data.get("id"))?,
        "bitrise" => {
            if data.get("steps").and_then(|v| v.get(expected)).is_none() {
                return Err(MISMATCH.into());
            }
        }
        "jenkins-plugins" => {
            if data.get("plugins").and_then(|v| v.get(expected)).is_none() {
                return Err(MISMATCH.into());
            }
        }
        "cpan" => {
            let distribution = expected.replace("::", "-");
            if let Some(rows) = data.pointer("/hits/hits").and_then(Value::as_array) {
                for row in rows {
                    if row.pointer("/_source/distribution").and_then(Value::as_str)
                        != Some(distribution.as_str())
                    {
                        return Err(MISMATCH.into());
                    }
                }
            }
        }
        "galaxy-collection" => {
            if let Some(rows) = data.get("data").and_then(Value::as_array) {
                for row in rows {
                    if row.get("namespace").is_some() || row.get("name").is_some() {
                        let key = expected.split_once('.');
                        let actual = row
                            .get("namespace")
                            .and_then(Value::as_str)
                            .zip(row.get("name").and_then(Value::as_str));
                        if actual.is_none() || actual != key {
                            return Err(MISMATCH.into());
                        }
                    }
                }
            }
        }
        "puppet-forge" => {
            if let Some(rows) = data.get("results").and_then(Value::as_array) {
                for row in rows {
                    check(row.pointer("/module/slug"))?;
                }
            }
        }
        "aws-rds" => {
            if let Some(rows) = data.get("DBEngineVersions").and_then(Value::as_array) {
                for row in rows {
                    check(row.get("Engine"))?;
                }
            }
        }
        "aws-eks-addon" => check(data.pointer("/addons/0/addonName"))?,
        "nextcloud" => check(data.get("id"))?,
        "custom" => check(data.get("packageName"))?,
        "pypi" => check(data.pointer("/info/name"))?,
        "packagist" => {
            if !data
                .get("packages")
                .is_some_and(|packages| packages.get(expected).is_some())
            {
                return Err(MISMATCH.into());
            }
            if let Some(versions) = data["packages"][expected].as_array() {
                for item in versions {
                    check(item.get("name"))?;
                }
            }
        }
        "terraform-module" => check(data.pointer("/modules/0/source"))?,
        "unpkg" => check(data.get("package"))?,
        "gitlab-packages" | "typst" => {
            if let Some(rows) = data.as_array() {
                for row in rows {
                    check(row.get("name"))?;
                }
            }
        }
        "dart" => {
            check(data.get("name"))?;
            if let Some(versions) = data.get("versions").and_then(Value::as_array) {
                for row in versions {
                    if let Some(manifest) = row.get("pubspec") {
                        let fields = manifest.as_object().ok_or(MISMATCH)?;
                        check(fields.get("name"))?;
                        if let Some(version) = fields.get("version")
                            && Some(version) != row.get("version")
                        {
                            return Err(MISMATCH.into());
                        }
                    }
                }
            }
        }
        "docker" | "hex" | "conda" | "pod" | "jsr" | "helm" => check(data.get("name"))?,
        _ => {}
    }
    Ok(())
}

pub(super) fn maven(root: roxmltree::Node<'_, '_>, name: &str) -> Result<(), String> {
    let component = |key: &str| {
        let mut items = root
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == key);
        let result = items.next();
        if items.next().is_some() {
            return Err(MISMATCH);
        }
        Ok(result)
    };
    match (component("groupId")?, component("artifactId")?) {
        (None, None) => Ok(()),
        (Some(group), Some(artifact))
            if group
                .text()
                .zip(artifact.text())
                .is_some_and(|(g, a)| name.split_once(':') == Some((g.trim(), a.trim()))) =>
        {
            Ok(())
        }
        _ => Err(MISMATCH.into()),
    }
}
