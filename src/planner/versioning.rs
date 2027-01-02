//! Narrow numeric tags for release lines. Never synthesize a tag from a more
//! precise release. In particular, actions/foo@v3 must exist as an actual tag.
use semver::Version;
use serde::Deserialize;
use std::cmp::Ordering;

#[derive(PartialEq, Eq)]
enum GoPseudoForm {
    NoBaseTag,
    AfterRelease,
}

pub(super) struct GoPseudoCommit<'a> {
    core: &'a str,
    form: GoPseudoForm,
    revision: &'a str,
}

impl GoPseudoCommit<'_> {
    pub(super) fn changed_to(&self, raw: &str) -> bool {
        go_pseudo_commit(raw).is_some_and(|target| {
            self.core == target.core && self.form == target.form && self.revision != target.revision
        })
    }
}

/// Recognize canonical no-base-tag and after-release proxy labels.
/// Exclude local replacements and pseudo-versions based on prerelease tags.
pub(super) fn go_pseudo_commit(raw: &str) -> Option<GoPseudoCommit<'_>> {
    let (core, tail) = raw.strip_prefix('v')?.split_once('-')?;
    let (_, precision) = numeric_pin(core)?;
    let (form, tail) = if let Some(tail) = tail.strip_prefix("0.") {
        (GoPseudoForm::AfterRelease, tail)
    } else if core.ends_with(".0.0") {
        (GoPseudoForm::NoBaseTag, tail)
    } else {
        return None;
    };
    let (stamp, revision) = tail.split_once('-')?;
    (precision == 3
        && stamp.len() == 14
        && stamp.bytes().all(|b| b.is_ascii_digit())
        && !matches!(stamp, "00000000000000" | "00010101000000")
        && revision.len() == 12
        && revision
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && revision.bytes().any(|b| b != b'0'))
    .then_some(GoPseudoCommit {
        core,
        form,
        revision,
    })
}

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
    #[serde(rename = "node-locked-pin")]
    Node,
    Exact,
    #[serde(rename = "same-major")]
    SameMajor,
    Helm,
    Hashicorp,
    Nuget,
    Cargo,
    Ruby,
    Pep440,
    Maven,
    Gradle,
    #[serde(rename = "github-actions")]
    GithubActions,
    Gomod,
    Composer,
    #[serde(rename = "bazel-module")]
    BazelModule,
    Devbox,
    Elm,
    Hex,
    Loose,
    #[serde(rename = "semver-coerced")]
    SemverCoerced,
    Perl,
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

// Only canonical numeric npm version labels (including a SemVer
// prerelease) can participate in the reviewed Node policy. Build metadata
// and alternate spellings are not inferred.
fn node_version(raw: &str) -> Option<Version> {
    if raw.len() > 128 {
        return None;
    }
    let version = Version::parse(raw).ok()?;
    (version.build.is_empty() && version.major.max(version.minor).max(version.patch) < 1_u64 << 53)
        .then_some(version)
}

fn js_numeric(raw: &str) -> Option<(Version, usize)> {
    let (version, precision) = numeric_pin(raw)?;
    super::action_tags::safe_components(version.major, version.minor, version.patch)
        .then_some((version, precision))
}

/// The fixed GitLab repository tag subset: one to three ASCII decimal
/// components, optional lowercase v, and bounded JS-safe numeric values.
/// Keep the spelling as catalog evidence; the tuple is only for ordering.
pub(crate) fn gitlab_coerced_tag(raw: &str) -> Option<(Version, usize)> {
    let raw = raw.strip_prefix('v').unwrap_or(raw);
    let mut parts = [0; 3];
    let mut count = 0;
    for part in raw.split('.') {
        if part.is_empty() || part.len() > 16 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let value: u64 = part.parse().ok()?;
        if value >= 1u64 << 53 {
            return None;
        }
        *parts.get_mut(count)? = value;
        count += 1;
    }
    Some((Version::new(parts[0], parts[1], parts[2]), count))
}

/// Fixed stable CPAN module literals. A single decimal fraction is split
/// into right-padded three-digit Perl components; canonical dotted triples
/// use their actual coordinates. Retain the raw release separately.
pub(crate) fn cpan_perl_pin(raw: &str) -> Option<(Version, usize)> {
    let (whole, fraction) = raw.split_once('.')?;
    if fraction.contains('.') {
        return js_numeric(raw).filter(|(_, precision)| *precision == 3);
    }
    let (major, width) = js_numeric(whole)?;
    if width != 1
        || fraction.is_empty()
        || fraction.len() > 6
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let value = fraction.parse::<u64>().ok()? * 10u64.pow((6 - fraction.len()) as u32);
    Some((
        Version::new(major.major, value / 1000, value % 1000),
        if fraction.len() <= 3 { 2 } else { 3 },
    ))
}

impl Versioning {
    /// Only the independently compared canonical literal profile is enabled.
    pub(super) fn literal_ecosystem(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Helm => Some(("helmv3", "helm")),
            Self::Hashicorp => Some(("terraform", "terraform-provider")),
            Self::Nuget => Some(("nuget", "nuget")),
            Self::Cargo => Some(("cargo", "crate")),
            Self::Ruby => Some(("bundler", "rubygems")),
            Self::Pep440 => Some(("pip_requirements", "pypi")),
            Self::Maven => Some(("maven", "maven")),
            Self::Gradle => Some(("gradle", "maven")),
            Self::GithubActions => Some(("github-actions", "github-tags")),
            Self::Gomod => Some(("gomod", "go")),
            Self::Composer => Some(("composer", "packagist")),
            Self::BazelModule => Some(("bazel-module", "bazel")),
            Self::Devbox => Some(("devbox", "devbox")),
            Self::Elm => Some(("elm", "elm-package")),
            Self::Hex => Some(("mix", "hex")),
            Self::SemverCoerced => Some(("gitlabci-include", "gitlab-tags")),
            Self::Perl => Some(("cpanfile", "cpan")),
            _ => None,
        }
    }

    pub(super) fn literal_prefix(self, prefix: &str) -> bool {
        match self {
            Self::Cargo => matches!(prefix, "" | "="),
            Self::Composer => matches!(prefix, "" | "^"),
            Self::GithubActions | Self::SemverCoerced => matches!(prefix, "" | "v"),
            Self::Gomod => prefix == "v",
            Self::Hex => matches!(prefix, "" | "== "),
            _ => prefix.is_empty(),
        }
    }

    pub fn current(self, raw: &str) -> Option<(Version, usize)> {
        match self {
            Self::Npm
            | Self::Node
            | Self::SameMajor
            | Self::Helm
            | Self::Hashicorp
            | Self::Nuget
            | Self::Cargo
            | Self::Ruby
            | Self::Pep440
            | Self::Gomod
            | Self::Composer
            | Self::BazelModule
            | Self::Devbox
            | Self::Elm
            | Self::Hex => npm_pin(raw).map(|v| (v, 3)),
            Self::Maven | Self::Gradle | Self::GithubActions => js_numeric(raw),
            Self::SemverCoerced => gitlab_coerced_tag(raw),
            Self::Perl => cpan_perl_pin(raw),
            // Exact strings have equality but no ordered SemVer projection.
            Self::Exact => None,
            Self::Semver => Version::parse(raw).ok().map(|v| (v, 3)),
            Self::Loose | Self::Docker | Self::DockerRounded => numeric_pin(raw),
            Self::DockerCalendar => docker_month(raw).map(|version| (version, 2)),
        }
    }

    pub fn candidate(self, raw: &str, prefix: &str, precision: usize) -> Option<Version> {
        match self {
            Self::Node => node_version(raw),
            Self::Semver => Version::parse(raw.strip_prefix('v').unwrap_or(raw)).ok(),
            Self::Npm
            | Self::Helm
            | Self::Hashicorp
            | Self::Nuget
            | Self::Cargo
            | Self::Ruby
            | Self::Pep440
            | Self::Composer
            | Self::BazelModule
            | Self::Devbox
            | Self::Elm
            | Self::Hex => npm_pin(raw),
            Self::Maven | Self::Gradle => js_numeric(raw).map(|(version, _)| version),
            Self::SemverCoerced => gitlab_coerced_tag(raw).map(|(version, _)| version),
            Self::Perl => cpan_perl_pin(raw).map(|(version, _)| version),
            Self::GithubActions => {
                let value = raw.strip_prefix(prefix)?;
                if prefix.is_empty() && raw.len() >= 7 && raw.bytes().all(|b| b.is_ascii_hexdigit())
                {
                    return None;
                }
                js_numeric(value).map(|(version, _)| version)
            }
            Self::Gomod => npm_pin(raw.strip_prefix('v')?),
            Self::Exact => None,
            Self::SameMajor => {
                let raw = match prefix {
                    "" => raw,
                    "v" => raw.strip_prefix('v')?,
                    _ => return None,
                };
                npm_pin(raw)
            }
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

/// Keep the full spelling for exact ordering, including integers too
/// large for SemVer. Only representable versions can drive range rules.
pub(crate) struct ImageTag<'a> {
    pub version: Version,
    pub numbers: ImageNumbers<'a>,
    pub precision: usize,
    pub suffix: &'a str,
}

pub(crate) fn image_tag(raw: &str, extended: bool) -> Option<ImageTag<'_>> {
    if !extended {
        let (version, precision, suffix) = docker_pin(raw)?;
        return Some(ImageTag {
            version,
            numbers: ImageNumbers::default(),
            precision,
            suffix,
        });
    }
    let (pin, suffix) = image_parts(raw)?;
    let tag = numeric_image(pin, suffix)?;
    // Digest review retains the original unsigned policy boundary.
    (!tag.numbers.wide).then_some(tag)
}

fn numeric_image<'a>(pin: &'a str, suffix: &'a str) -> Option<ImageTag<'a>> {
    let mut digits = [0_u64; 3];
    let mut precision = 0;
    let mut wide = false;
    for part in pin.split('.') {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        if let Some(field) = digits.get_mut(precision) {
            if let Ok(value) = part.parse() {
                *field = value;
            } else {
                wide = true;
            }
        }
        precision += 1;
    }
    Some(ImageTag {
        version: Version::new(digits[0], digits[1], digits[2]),
        numbers: ImageNumbers { raw: pin, wide },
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
    let mut tag = numeric_image(numeric, suffix)?;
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

#[derive(Clone, Copy, Default)]
pub(crate) struct ImageNumbers<'a> {
    raw: &'a str,
    pub(super) wide: bool,
}

impl ImageNumbers<'_> {
    fn components(&self) -> impl Iterator<Item = (usize, &str)> {
        self.raw.split('.').map(|part| {
            let digits = part.trim_start_matches('0');
            (digits.len(), digits)
        })
    }

    /// 0, 1 and 2 identify the first changed SemVer field. A change
    /// limited to a tail or marker leaves the first three fields equal.
    pub(super) fn changed(&self, other: &Self) -> usize {
        self.components()
            .zip(other.components())
            .take(3)
            .position(|(left, right)| left != right)
            .unwrap_or(3)
    }
}

impl Ord for ImageNumbers<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.components().cmp(other.components())
    }
}

impl PartialOrd for ImageNumbers<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ImageNumbers<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for ImageNumbers<'_> {}

/// Callers check equal precision and flavor before ranking numeric parts.
pub(crate) fn image_rank<'a>(version: &'a Version, numbers: ImageNumbers<'a>) -> impl Ord + 'a {
    (numbers, DockerMarker(version.pre.as_str()))
}

// The migration comparator runs only on validated numeric components.
// Nonnegative, finite binary64 values sort by their unsigned bit patterns.
pub(super) fn rounded_image_cmp(
    a: &Version,
    left: ImageNumbers<'_>,
    b: &Version,
    right: ImageNumbers<'_>,
) -> Ordering {
    let number = |part: &str| part.parse::<f64>().expect("validated component").to_bits();
    left.raw
        .split_terminator('.')
        .map(number)
        .cmp(right.raw.split_terminator('.').map(number))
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
