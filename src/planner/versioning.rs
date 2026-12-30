//! Narrow numeric tags for release lines. Never synthesize a tag from a more
//! precise release. In particular, actions/foo@v3 must exist as an actual tag.
use semver::Version;
use serde::Deserialize;
use std::cmp::Ordering;

/// Parse one, two, or three canonical unsigned decimal components. Prefixes,
/// suffixes, ranges, leading zeroes and overflows are rejected. The padded
/// SemVer is for comparisons only. Preserve the returned component count.
pub fn numeric_pin(raw: &str) -> Option<(Version, usize)> {
    let mut parts = [0; 3];
    let mut count = 0;
    for part in raw.split('.') {
        if part.is_empty()
            || part.len() > 20
            || (part.len() > 1 && part.starts_with('0'))
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        *parts.get_mut(count)? = part.parse().ok()?;
        count += 1;
    }
    Some((Version::new(parts[0], parts[1], parts[2]), count))
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Versioning {
    #[default]
    Semver,
    Npm,
    Loose,
    Docker,
    #[serde(rename = "docker-rounded")]
    DockerRounded,
    #[serde(rename = "docker-calendar")]
    DockerCalendar,
}

// npm's semver reader rejects core components beyond JS safe integers.
// Keep this mode limited to canonical, stable, three-component pins.
fn npm_pin(raw: &str) -> Option<Version> {
    let (version, precision) = numeric_pin(raw)?;
    (precision == 3 && version.major.max(version.minor).max(version.patch) < 1_u64 << 53)
        .then_some(version)
}

impl Versioning {
    pub fn current(self, raw: &str) -> Option<(Version, usize)> {
        match self {
            Self::Npm => npm_pin(raw).map(|v| (v, 3)),
            Self::Semver => Version::parse(raw).ok().map(|v| (v, 3)),
            Self::Loose | Self::Docker | Self::DockerRounded => numeric_pin(raw),
            Self::DockerCalendar => docker_month(raw).map(|version| (version, 2)),
        }
    }

    pub fn candidate(self, raw: &str, prefix: &str, precision: usize) -> Option<Version> {
        match self {
            Self::Semver => Version::parse(raw.strip_prefix('v').unwrap_or(raw)).ok(),
            Self::Npm => npm_pin(raw),
            Self::DockerCalendar => docker_month(raw),
            Self::Loose | Self::Docker | Self::DockerRounded => {
                let raw = if prefix == "v" {
                    raw.strip_prefix('v')?
                } else {
                    raw
                };
                let (version, count) = numeric_pin(raw)?;
                (count == precision).then_some(version)
            }
        }
    }
}

/// Calendar image tags have exactly one spelling for each supported month.
/// Use the numeric projection for ordering only, never for registry lookup.
pub(crate) fn docker_month(raw: &str) -> Option<Version> {
    let (year, month) = raw.split_once('.')?;
    if year.len() != 4
        || month.len() != 2
        || year.starts_with('0')
        || !year
            .bytes()
            .chain(month.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let month = month.parse().ok()?;
    (1..=12)
        .contains(&month)
        .then_some(Version::new(year.parse().ok()?, month, 0))
}

pub(super) fn format_pin(
    prefix: &str,
    version: &Version,
    precision: usize,
    flavor: &str,
) -> String {
    match precision {
        1 => format!("{prefix}{}{flavor}", version.major),
        2 => format!("{prefix}{}.{}{flavor}", version.major, version.minor),
        _ => format!("{prefix}{version}{flavor}"),
    }
}

/// Parse the unprefixed numeric Docker tag and its exact compatibility suffix.
/// The returned suffix includes the initial dash, or is empty for plain tags.
pub fn docker_pin(raw: &str) -> Option<(Version, usize, &str)> {
    let (pin, suffix) = image_parts(raw)?;
    let (version, count) = numeric_pin(pin)?;
    Some((version, count, suffix))
}

fn image_parts(raw: &str) -> Option<(&str, &str)> {
    if raw.len() > 128 {
        return None;
    }
    let (pin, suffix) = raw.split_at(raw.find('-').unwrap_or(raw.len()));
    if suffix == "-"
        || !suffix
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return None;
    }
    Some((pin, suffix))
}

/// The numeric tail participates in ordering without becoming SemVer
/// build metadata. Keep the actual spelling separately in the release map.
pub(crate) struct ImageTag<'a> {
    pub version: Version,
    pub revision: &'a str,
    pub precision: usize,
    pub suffix: &'a str,
}

pub(crate) fn image_tag(raw: &str, extended: bool) -> Option<ImageTag<'_>> {
    if !extended {
        let (version, precision, suffix) = docker_pin(raw)?;
        return Some(ImageTag {
            version,
            revision: "",
            precision,
            suffix,
        });
    }
    let (pin, suffix) = image_parts(raw)?;
    let mut digits = [0_u64; 3];
    let mut revision = "";
    let mut precision = 0;
    for part in pin.splitn(4, '.') {
        if precision == 3 {
            // Retain the entire numeric tail without allocating an array.
            revision = part;
            for number in part.split('.') {
                if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
                    return None;
                }
                precision += 1;
            }
            break;
        }
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        digits[precision] = part.parse().ok()?;
        precision += 1;
    }
    Some(ImageTag {
        version: Version::new(digits[0], digits[1], digits[2]),
        revision,
        precision,
        suffix,
    })
}

/// The explicit Docker selector compares numeric components without a
/// prefix. Keep the observed tag for edits. Digest approvals use the
/// stricter numeric parser independently.
pub(crate) fn observed_image_tag(raw: &str) -> Option<ImageTag<'_>> {
    // The reference rejects a lowercase hexadecimal commit before removing
    // the version prefix. Pure decimal tags are valid at the same lengths.
    let commit = (7..=40).contains(&raw.len())
        && raw.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
        && raw.bytes().any(|c| !c.is_ascii_digit());
    if raw.len() > 128 || commit {
        return None;
    }
    let (pin, suffix) = image_parts(raw.strip_prefix(['v', 'V']).unwrap_or(raw))?;
    let (numeric, marker) = pin.split_at(
        pin.find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(pin.len()),
    );
    let mut tag = image_tag(numeric, true)?;
    tag.suffix = suffix;
    if !marker.is_empty() {
        if !marker
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return None;
        }
        // A raw dash always starts the suffix, so it can stand for an
        // underscore internally. Both sort before digits in their respective
        // orders. Never expose this projection to SemVer constraints or edits.
        tag.version.pre = if marker.contains('_') {
            semver::Prerelease::new(&marker.replace('_', "-")).ok()?
        } else {
            semver::Prerelease::new(marker).ok()?
        };
    }
    Some(tag)
}

// For the accepted ASCII marker alphabet, Renovate compares the whole
// word and digit string before case. Lowercase comes first on a case tie.
// Borrow the original bytes so ordering never allocates a normalized tag.
#[derive(PartialEq, Eq)]
pub(super) struct DockerMarker<'a>(pub(super) &'a str);

impl Ord for DockerMarker<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        let folded = |byte: u8| {
            if byte == b'_' {
                b'-'
            } else {
                byte.to_ascii_lowercase()
            }
        };
        self.0
            .is_empty()
            .cmp(&other.0.is_empty())
            .then_with(|| self.0.bytes().map(folded).cmp(other.0.bytes().map(folded)))
            .then_with(|| other.0.cmp(self.0))
    }
}

impl PartialOrd for DockerMarker<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Revision<'a>(&'a str);

impl Revision<'_> {
    fn numbers(&self) -> impl Iterator<Item = (usize, &str)> {
        self.0.split('.').map(|part| {
            let digits = part.trim_start_matches('0');
            (digits.len(), digits)
        })
    }
}

impl Ord for Revision<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers().cmp(other.numbers())
    }
}

impl PartialOrd for Revision<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Revision<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Revision<'_> {}

/// Callers check equal precision and flavor before ranking numeric parts.
pub(crate) fn image_rank<'a>(version: &'a Version, revision: &'a str) -> impl Ord + 'a {
    (
        version.major,
        version.minor,
        version.patch,
        Revision(revision),
        DockerMarker(version.pre.as_str()),
    )
}

// Migration ordering is only applied to already validated Docker tags.
// Nonnegative, finite binary64 values sort by their unsigned bit patterns.
// An empty revision denotes a tag with at most three numeric components.
pub(super) fn rounded_image_cmp(a: &Version, tail_a: &str, b: &Version, tail_b: &str) -> Ordering {
    let head = |v: &Version| [v.major, v.minor, v.patch].map(|n| (n as f64).to_bits());
    let number = |part: &str| part.parse::<f64>().expect("validated revision").to_bits();
    head(a)
        .cmp(&head(b))
        .then_with(|| {
            tail_a
                .split_terminator('.')
                .map(number)
                .cmp(tail_b.split_terminator('.').map(number))
        })
        .then_with(|| DockerMarker(a.pre.as_str()).cmp(&DockerMarker(b.pre.as_str())))
}

#[cfg(test)]
mod npm_tests {
    use super::Versioning;

    #[test]
    fn npm_requires_safe_decimal_triples() {
        let npm = Versioning::Npm;
        for valid in [
            "0.0.0",
            "9007199254740991.2.3",
            "1.9007199254740991.3",
            "1.2.9007199254740991",
        ] {
            let (current, width) = npm.current(valid).unwrap();
            assert_eq!(npm.candidate(valid, "^", width), Some(current));
        }
        for invalid in [
            "1.2",
            "v1.2.3",
            "01.02.03",
            "1.2.3-alpha",
            "1.2.3+build",
            "9007199254740992.2.3",
            "1.9007199254740992.3",
            "1.2.9007199254740992",
        ] {
            assert!(npm.current(invalid).is_none());
            assert!(npm.candidate(invalid, "", 3).is_none());
        }
    }
}
