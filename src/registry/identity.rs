//! Compare the identity carried by a page with the supervisor's grant.
//! Many tag/version feeds carry no identity. Their endpoint must be trusted.
use serde_json::Value;

const MISMATCH: &str = "inconsistent registry package identity";

fn python_name(name: &str) -> String {
    name.split(['.', '_', '-'])
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

pub(super) fn json(source: &str, expected: &str, data: &Value) -> Result<(), String> {
    let check = |value: Option<&Value>| -> Result<(), String> {
        let Some(value) = value else {
            return Ok(());
        };
        let name = value.as_str().ok_or(MISMATCH)?;
        if name == expected
            || source == "pypi" && python_name(name) == python_name(expected)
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
        "docker" | "hex" | "dart" | "conda" | "pod" | "jsr" | "helm" => check(data.get("name"))?,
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
