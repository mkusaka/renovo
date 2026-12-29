//! Wrapper downloads are eligible only for known distribution hosts without a
//! separate checksum pin. A checksum must never be silently removed or invalidated.
use super::{Hit, hit};
use regex::Regex;
use semver::Version;
use std::sync::LazyLock;

static GRADLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https\\?://(?:services|downloads)\.gradle\.org/distributions/gradle-([0-9]+\.[0-9]+\.[0-9]+)-(?:all|bin)\.zip$").expect("Gradle wrapper URL")
});

static MAVEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^https\\?://repo\.maven\.apache\.org/maven2/org/apache/maven/apache-maven/([0-9]+\.[0-9]+\.[0-9]+)/apache-maven-([0-9]+\.[0-9]+\.[0-9]+)-bin\.zip$").expect("Maven wrapper URL")
});

pub(super) fn distribution(file: &str, content: &str, is_maven: bool) -> Result<Vec<Hit>, String> {
    let (pattern, provider, name) = if is_maven {
        (
            &*MAVEN,
            ("maven-wrapper", "maven"),
            "org.apache.maven:apache-maven",
        )
    } else {
        (&*GRADLE, ("gradle-wrapper", "gradle-version"), "gradle")
    };
    let mut pos = 0;
    let mut distribution = None;
    for line in content.split_inclusive('\n') {
        let start = pos;
        pos += line.len();
        let raw = line.trim();
        if raw.is_empty() || raw.starts_with(['#', '!']) {
            continue;
        }
        if raw.contains("Sha256") || raw.contains("sha256") || raw.ends_with('\\') {
            return Ok(Vec::new());
        }
        let Some((key, value)) = raw.split_once('=') else {
            return Ok(Vec::new());
        };
        if key.contains('\\') {
            return Ok(Vec::new());
        }
        if key.trim() != "distributionUrl" {
            continue;
        }
        if distribution.is_some() {
            return Err("ambiguous wrapper distribution".into());
        }
        let Some(caps) = pattern.captures(value.trim()) else {
            return Ok(Vec::new());
        };
        let Some(version) = caps.get(1) else {
            continue;
        };
        if is_maven
            && caps
                .get(2)
                .is_none_or(|filename| filename.as_str() != version.as_str())
        {
            return Ok(Vec::new());
        }
        if Version::parse(version.as_str()).is_err() {
            continue;
        }
        let offset = start + line.trim_end().len() - value.trim().len();
        distribution = Some(hit(
            file,
            content,
            provider,
            name,
            offset + version.start()..offset + version.end(),
        ));
    }
    Ok(distribution.into_iter().collect())
}
