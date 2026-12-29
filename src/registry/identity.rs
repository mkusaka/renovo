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
        "jenkins-plugins" => {
            if data.get("plugins").and_then(|v| v.get(expected)).is_none() {
                return Err(MISMATCH.into());
            }
        }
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
        root.children()
            .find(|n| n.is_element() && n.tag_name().name() == key)
    };
    match (component("groupId"), component("artifactId")) {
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
