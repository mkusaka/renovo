//! Preserve non-SemVer identifiers as raw metadata. These readers never map
//! an opaque identifier to a synthetic release number or infer chronology.
use serde_json::Value;

/// Exact UTC timestamps; no precision loss or local timezone assumptions.
pub(super) fn utc_timestamp(raw: &str) -> Option<u64> {
    let raw = raw
        .strip_suffix(".000Z")
        .or_else(|| raw.strip_suffix('Z'))?;
    if raw.len() != 19
        || !raw.is_ascii()
        || &raw[4..5] != "-"
        || &raw[7..8] != "-"
        || &raw[10..11] != "T"
        || &raw[13..14] != ":"
        || &raw[16..17] != ":"
    {
        return None;
    }
    let number = |a: usize, b: usize| -> Option<u64> {
        let part = raw.get(a..b)?;
        part.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        part.parse().ok()
    };
    super::gradle::reviewed_utc_epoch([
        number(0, 4)?,
        number(5, 7)?,
        number(8, 10)?,
        number(11, 13)?,
        number(14, 16)?,
        number(17, 19)?,
    ])
}

// The upstream schema keeps the first three fractional digits. A timestamp
// with positive milliseconds reaches a whole-second threshold only on the
// next tick. Round once here, never round a sub-millisecond remainder up.
pub(super) fn fractional_utc_ceiling(raw: &str) -> Option<u64> {
    let (second, fraction) = raw.strip_suffix('Z')?.split_once('.')?;
    if !(3..=9).contains(&fraction.len()) || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let epoch = utc_timestamp(&format!("{second}Z"))?;
    epoch.checked_add(u64::from(!fraction.starts_with("000")))
}

fn string<'a>(item: &'a Value, key: &str) -> Result<&'a str, String> {
    item.get(key)
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "missing metadata identifier".into())
}
fn list<'a>(item: &'a Value, key: &str) -> Result<&'a [Value], String> {
    item.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| "missing metadata list".into())
}

pub(super) fn decode(
    source: &str,
    data: &Value,
    expected: Option<&str>,
    mut add: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let verify = |actual: &str| -> Result<(), String> {
        if expected.is_some_and(|name| name != actual) {
            return Err("unexpected resource".into());
        }
        Ok(())
    };
    match source {
        "devbox" => {
            verify(string(data, "name")?)?;
            for release in list(data, "releases")? {
                add(string(release, "version")?)?;
            }
        }
        "github-runners" => {
            verify(string(data, "name")?)?;
            for release in list(data, "releases")? {
                let flag = |field: &str, default: bool| {
                    release
                        .get(field)
                        .map(|v| v.as_bool().ok_or("invalid runner status"))
                        .transpose()
                        .map(|v| v.unwrap_or(default))
                };
                let version = string(release, "version")?;
                let stable = flag("isStable", true)?;
                let deprecated = flag("isDeprecated", false)?;
                if stable && !deprecated {
                    add(version)?;
                }
            }
        }
        "hermit" => {
            let rows = data.as_array().ok_or("expected Hermit search index")?;
            if expected.is_none() && rows.len() != 1 {
                return Err("expected a single Hermit package".into());
            }
            let mut matched = false;
            for row in rows {
                let name = string(row, "Name")?;
                if expected.is_some_and(|e| e != name) {
                    continue;
                }
                if matched {
                    return Err("duplicate Hermit package".into());
                }
                matched = true;
                for item in list(row, "Versions")? {
                    add(item.as_str().ok_or("invalid Hermit version")?)?;
                }
            }
            if !matched {
                return Err("missing Hermit package".into());
            }
        }
        "aws-machine-image" => {
            let mut family = None;
            for item in list(data, "Images")? {
                let owner = string(item, "OwnerId")?;
                let arch = string(item, "Architecture")?;
                if family
                    .replace((owner, arch))
                    .is_some_and(|old| old != (owner, arch))
                {
                    return Err("mixed image owners or architectures".into());
                }
                verify(string(item, "Name")?)?;
                if string(item, "State")? != "available" {
                    continue;
                }
                let id = string(item, "ImageId")?;
                let raw = id.strip_prefix("ami-").ok_or("invalid image ID")?;
                if !matches!(raw.len(), 8 | 17) || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("invalid image ID".into());
                }
                add(id)?;
            }
        }
        "azure-bicep-resource" => {
            verify(string(data, "resourceType")?)?;
            for item in list(data, "apiVersions")? {
                let api = item.as_str().ok_or("expected Azure API version")?;
                let date = api.strip_suffix("-preview").unwrap_or(api);
                if date.len() != 10
                    || !date.bytes().enumerate().all(|(i, b)| {
                        if i == 4 || i == 7 {
                            b == b'-'
                        } else {
                            b.is_ascii_digit()
                        }
                    })
                {
                    return Err("invalid API date format".into());
                }
                add(api)?;
            }
        }
        "github-digest" => {
            let id = string(data, "sha")?;
            if !matches!(id.len(), 40 | 64) || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid object ID".into());
            }
            add(id)?;
        }
        "github-release-attachments" => {
            for release in data.as_array().ok_or("expected release page")? {
                if release
                    .get("draft")
                    .and_then(Value::as_bool)
                    .ok_or("missing draft status")?
                {
                    continue;
                }
                let mut uploaded = false;
                for asset in list(release, "assets")? {
                    string(asset, "name")?;
                    uploaded |= string(asset, "state")? == "uploaded";
                }
                if uploaded {
                    add(string(release, "tag_name")?)?;
                }
            }
        }
        "kubernetes-api" => {
            if string(data, "kind")? != "APIGroup" {
                return Err("expected Kubernetes API group".into());
            }
            let group = string(data, "name")?;
            verify(group)?;
            for item in list(data, "versions")? {
                let version = string(item, "version")?;
                let qualified = string(item, "groupVersion")?;
                if qualified.split_once('/') != Some((group, version))
                    || !version.starts_with('v')
                    || version.contains('/')
                {
                    return Err("unexpected Kubernetes API group version".into());
                }
                add(qualified)?;
            }
        }
        _ => return Err("unsupported metadata format".into()),
    }
    Ok(())
}

/// One build record per line. The optional digest column is not used to
/// authenticate downloads. Ignore moving refs, prereleases and OTP variants.
pub(super) fn builds(
    body: &[u8],
    expected: Option<&str>,
    mut add: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut family = None;
    for line in std::str::from_utf8(body)
        .map_err(|_| "invalid build list")?
        .lines()
    {
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.split_ascii_whitespace();
        let tag = fields.next().ok_or("missing build tag")?;
        let commit = fields.next().ok_or("missing build commit")?;
        let time = fields.next().ok_or("missing build timestamp")?;
        let digest = fields.next();
        if fields.next().is_some()
            || commit.len() != 40
            || !commit.bytes().all(|b| b.is_ascii_hexdigit())
            || !time.contains('T')
            || !time.ends_with('Z')
            || digest.is_some_and(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("invalid build record".into());
        }
        let (source, raw) = if let Some(v) = tag.strip_prefix("OTP-") {
            ("erlang", v)
        } else if let Some(v) = tag.strip_prefix('v') {
            ("elixir", v)
        } else {
            continue;
        };
        if family.replace(source).is_some_and(|old| old != source)
            || expected.is_some_and(|name| name != source)
        {
            return Err("unexpected build type".into());
        }
        if let Ok(pin) = semver::Version::parse(raw)
            && pin.pre.is_empty()
            && pin.build.is_empty()
        {
            add(raw)?;
        }
    }
    if family.is_none() {
        return Err("missing versioned builds".into());
    }
    Ok(())
}

pub(super) fn glasskube(
    body: &[u8],
    mut add: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut latest = None;
    let mut list = false;
    let mut matched = false;
    for line in std::str::from_utf8(body)
        .map_err(|_| "invalid version index")?
        .lines()
    {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(raw) = line.strip_prefix("latestVersion:")
            && latest.is_none()
            && !list
        {
            latest = Some(raw.trim());
        } else if line == "versions:" && latest.is_some() && !list {
            list = true;
        } else if list && let Some(raw) = line.strip_prefix("- version:") {
            let pin = raw.trim();
            semver::Version::parse(pin.strip_prefix('v').unwrap_or(pin))
                .map_err(|_| "invalid package version")?;
            matched |= Some(pin) == latest;
            add(pin)?;
        } else {
            return Err("unsupported version index".into());
        }
    }
    if !matched {
        return Err("latest release missing from index".into());
    }
    Ok(())
}
