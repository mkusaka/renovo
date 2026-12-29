//! Parse a single supplied registry response. Pagination and transport belong to callers.
use serde_json::Value;
use std::collections::BTreeSet;

/// Return deterministic raw release names. Callers must merge all pages before planning.
/// Errors omit response data, which can contain private package metadata.
pub fn releases(datasource: &str, body: &[u8]) -> Result<Vec<String>, String> {
    if body.len() > 16 * 1024 * 1024 {
        return Err("registry response exceeds 16 MiB".into());
    }
    let data: Value = serde_json::from_slice(body).map_err(|_| "invalid registry JSON")?;
    let mut names = BTreeSet::new();
    let mut add = |name: &str| -> Result<(), String> {
        if name.is_empty() || name.len() > 512 || name.chars().any(char::is_control) {
            return Err("invalid release name".into());
        }
        names.insert(name.to_owned());
        Ok(())
    };
    match datasource {
        "npm" => {
            let versions = data
                .get("versions")
                .and_then(Value::as_object)
                .ok_or("missing npm versions")?;
            for (name, package) in versions {
                if !package.is_object()
                    || package
                        .get("version")
                        .is_some_and(|v| v.as_str() != Some(name))
                {
                    return Err("invalid npm package version".into());
                }
                add(name)?;
            }
        }
        "docker" => {
            let tags = data.get("tags").ok_or("missing Docker tags")?;
            if !tags.is_null() {
                for tag in tags.as_array().ok_or("invalid Docker tags")? {
                    add(tag.as_str().ok_or("invalid Docker tag")?)?;
                }
            }
        }
        "github-tags" | "rubygems" | "crate" => {
            let (rows, field) = match datasource {
                "crate" => (data.get("versions").ok_or("missing crate versions")?, "num"),
                "rubygems" => (&data, "number"),
                _ => (&data, "name"),
            };
            for row in rows.as_array().ok_or("expected a release list")? {
                let name = row
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or("missing release name")?;
                let yanked = match row.get("yanked") {
                    Some(v) => v.as_bool().ok_or("invalid yanked flag")?,
                    None if datasource == "crate" => return Err("missing crate yanked flag".into()),
                    None => false,
                };
                if !yanked {
                    add(name)?;
                }
            }
        }
        _ => return Err("unsupported registry datasource".into()),
    }
    Ok(names.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_offline_registry_samples() -> Result<(), String> {
        for (kind, input) in [
            ("npm", r#"{"versions":{"1.0.0":{"version":"1.0.0"}}}"#),
            (
                "rubygems",
                r#"[{"number":"1.0.0"},{"number":"2.0.0","yanked":true}]"#,
            ),
            ("github-tags", r#"[{"name":"1.0.0"}]"#),
            ("docker", r#"{"tags":["1.0.0","1.0.0"]}"#),
            (
                "crate",
                r#"{"versions":[{"num":"1.0.0","yanked":false},{"num":"2.0.0","yanked":true}]}"#,
            ),
        ] {
            assert_eq!(releases(kind, input.as_bytes())?, ["1.0.0"]);
            assert!(releases(kind, br#"{"error":"private response"}"#).is_err());
        }
        assert!(releases("docker", br#"{"tags":null}"#)?.is_empty());
        Ok(())
    }

    #[test]
    fn malformed_pages_never_return_partial_results() {
        for (kind, input) in [
            ("github-tags", r#"[{"name":"v2.0.1"},{}]"#),
            ("npm", r#"{"versions":{"1.2.3":{"version":"2.0.0"}}}"#),
            ("crate", r#"{"versions":[{"num":"1.0.0"}]}"#),
            ("rubygems", r#"[{"number":"1.0.0","yanked":"false"}]"#),
            ("docker", r#"{"tags":["2.0.0",42]}"#),
            ("unsupported", "[]"),
        ] {
            assert!(releases(kind, input.as_bytes()).is_err());
        }
    }
}
