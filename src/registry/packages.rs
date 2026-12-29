//! Single-package inputs only. Reject mixed search results rather than
//! offering a version from an unrelated package.
use serde_json::Value;

#[derive(Default)]
struct Package<'a>(Option<&'a str>);
impl<'a> Package<'a> {
    fn accept(&mut self, name: Option<&'a str>) -> Result<(), String> {
        let name = name
            .filter(|s| !s.trim().is_empty())
            .ok_or("missing package identity")?;
        if self.0.replace(name).is_some_and(|old| old != name) {
            return Err("mixed registry packages".into());
        }
        Ok(())
    }
}

pub(super) fn index(
    kind: &str,
    body: &[u8],
    expected: Option<&str>,
    mut add: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let text = std::str::from_utf8(body).map_err(|_| "invalid package index")?;
    if kind == "rpm" {
        let doc = roxmltree::Document::parse_with_options(
            text,
            roxmltree::ParsingOptions {
                nodes_limit: 250_000,
                ..Default::default()
            },
        )
        .map_err(|_| "invalid RPM metadata")?;
        let mut package = Package::default();
        let root = doc.root_element();
        if root.tag_name().name() != "metadata" {
            return Err("missing RPM metadata".into());
        }
        for row in root.children().filter(roxmltree::Node::is_element) {
            if row.tag_name().name() != "package" || row.attribute("type") != Some("rpm") {
                return Err("expected RPM package".into());
            }
            let field = |key: &str| {
                row.children()
                    .find(|v| v.is_element() && v.tag_name().name() == key)
            };
            let name = field("name").and_then(|node| node.text());
            if expected.is_some() && expected != name {
                return Err("inconsistent RPM package".into());
            }
            package.accept(name)?;
            let version = field("version").ok_or("missing RPM version")?;
            if version.attribute("epoch").is_some_and(|epoch| epoch != "0") {
                return Err("unsupported RPM epoch".into());
            }
            add(version.attribute("ver").ok_or("missing RPM version")?)?;
        }
        return package
            .0
            .map(|_| ())
            .ok_or_else(|| "expected an RPM package".into());
    }
    let mut package = Package::default();
    let (name_key, version_key) = if kind == "apk" {
        ("P:", "V:")
    } else {
        ("Package:", "Version:")
    };
    let mut name = None;
    let mut version = None;
    for line in text.lines().chain(std::iter::once("")) {
        if line.is_empty() {
            if name.is_some() || version.is_some() {
                if expected.is_some() && expected != name {
                    return Err("inconsistent index package".into());
                }
                package.accept(name.take())?;
                add(version.take().ok_or("missing package version")?)?;
            }
        } else if let Some(value) = line.strip_prefix(name_key) {
            if name.is_some() {
                return Err("duplicate package field".into());
            }
            name = Some(value.trim());
        } else if let Some(value) = line.strip_prefix(version_key) {
            if version.is_some() {
                return Err("duplicate version field".into());
            }
            version = Some(value.trim());
        } else if !line.starts_with([' ', '\t']) && !line.contains(':') {
            return Err("invalid package field".into());
        }
    }
    if package.0.is_none() {
        return Err("expected a package".into());
    }
    Ok(())
}

pub(super) fn json(
    kind: &str,
    data: &Value,
    mut add: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut package = Package::default();
    match kind {
        "cpan" | "java-version" | "typst" => {
            let (rows, version, identity) = match kind {
                "cpan" => (
                    data.pointer("/hits/hits"),
                    "/_source/version",
                    Some("/_source/distribution"),
                ),
                "typst" => (Some(data), "/version", Some("/name")),
                _ => (Some(data), "/version_data/semver", None),
            };
            for row in rows
                .and_then(Value::as_array)
                .ok_or("expected release search results")?
            {
                if let Some(field) = identity {
                    package.accept(row.pointer(field).and_then(Value::as_str))?;
                }
                add(row
                    .pointer(version)
                    .and_then(Value::as_str)
                    .ok_or("missing release version")?)?;
            }
        }
        "custom" | "nextcloud" | "artifactory" => {
            let field = if kind == "artifactory" {
                "results"
            } else {
                "releases"
            };
            for item in data
                .get(field)
                .and_then(Value::as_array)
                .ok_or("expected package releases")?
            {
                let skip = match kind {
                    "nextcloud" => "isNightly",
                    "custom" => "isDeprecated",
                    _ => "integration",
                };
                if let Some(value) = item.get(skip)
                    && value.as_bool().ok_or("invalid release flag")?
                {
                    continue;
                }
                add(item
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("missing version")?)?;
            }
        }
        "orb" => {
            if data.get("errors").is_some() {
                return Err("incomplete orb response".into());
            }
            let edges = data
                .pointer("/data/orb/versions/edges")
                .and_then(Value::as_array)
                .ok_or("missing orb versions")?;
            for entry in edges {
                add(entry
                    .pointer("/node/version")
                    .and_then(Value::as_str)
                    .ok_or("missing orb version")?)?;
            }
        }
        "buildpacks-registry" => {
            package.accept(data.get("id").and_then(Value::as_str))?;
            for item in data
                .get("versions")
                .and_then(Value::as_array)
                .ok_or("missing buildpack versions")?
            {
                add(item
                    .get("version")
                    .and_then(Value::as_str)
                    .ok_or("missing buildpack version")?)?;
            }
        }
        "bitrise" => {
            let steps = data
                .get("steps")
                .and_then(Value::as_object)
                .ok_or("missing step library")?;
            if steps.len() != 1 {
                return Err("expected one step".into());
            }
            let versions = steps
                .values()
                .next()
                .and_then(|step| step.get("versions"))
                .and_then(Value::as_object)
                .ok_or("missing step versions")?;
            for (name, metadata) in versions {
                if !metadata.is_object() {
                    return Err("invalid step version".into());
                }
                add(name)?;
            }
        }
        "azure-pipelines-tasks" => {
            for row in data
                .get("value")
                .and_then(Value::as_array)
                .ok_or("expected task list")?
            {
                package.accept(row.get("id").and_then(Value::as_str))?;
                let parts = row.get("version").ok_or("missing task version")?;
                let part = |key: &str| {
                    parts
                        .get(key)
                        .and_then(Value::as_u64)
                        .ok_or("invalid task version")
                };
                add(&format!(
                    "{}.{}.{}",
                    part("major")?,
                    part("minor")?,
                    part("patch")?
                ))?;
            }
        }
        "jenkins-plugins" => {
            let plugins = data
                .get("plugins")
                .and_then(Value::as_object)
                .ok_or("missing Jenkins plugins")?;
            if plugins.len() != 1 {
                return Err("expected a single plugin".into());
            }
            let releases = plugins
                .values()
                .next()
                .and_then(Value::as_object)
                .ok_or("missing plugin versions")?;
            for (version, entry) in releases {
                if entry.get("version").and_then(Value::as_str) != Some(version) {
                    return Err("inconsistent plugin version".into());
                }
                add(version)?;
            }
        }
        "unpkg" => {
            package.accept(data.get("package").and_then(Value::as_str))?;
            data.get("files")
                .and_then(Value::as_array)
                .ok_or("missing unpkg metadata")?;
            add(data
                .get("version")
                .and_then(Value::as_str)
                .ok_or("missing package version")?)?;
        }
        _ => return Err("unsupported registry datasource".into()),
    }
    Ok(())
}
