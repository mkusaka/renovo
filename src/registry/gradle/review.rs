//! The reviewed typed Gradle metadata projection is not a fetch, ordinary
//! name-only plan or artifact/update authority. Preserve exact observations.
use super::condition::{
    Flags, Projection, ReleaseAge, classify, deprecated_target, effective_age, release_age,
    response_fresh,
};
use super::flag;
use crate::registry::validate_name;
use crate::unique_json::Unique;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const INVALID: &str = "invalid reviewed Gradle metadata";
const FILE: &str = "gradle/wrapper/gradle-wrapper.properties";
const ENDPOINT: &str = "https://services.gradle.org/versions/all";
const EPOCH_2000: u64 = 946_684_800;
const LAST_SUPPORTED_NOW: u64 = 253_402_300_799;
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    manifest: Manifest,
    #[serde(deserialize_with = "crate::unique_json::object")]
    metadata: Metadata,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    base: String,
    file: String,
    contents: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    base: String,
    datasource: String,
    package: String,
    endpoint: String,
    body: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    manifest_sha256: String,
    metadata_sha256: String,
    observed_at: u64,
    now: u64,
    max_response_age_seconds: u64,
    ignore_deprecated: bool,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    timestamp_required: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Timestamp {
    Missing,
    Parsed,
    Unsupported,
    OutOfWindow,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    ChannelExcluded,
    UnsupportedVersion,
    NotUpgrade,
    DeprecatedTarget,
    MissingTimestamp,
    TimestampUnsupported,
    ReleaseTooYoung,
    FutureRelease,
    Eligible,
}

#[derive(Serialize)]
struct Current {
    declaration: String,
    matched_version: Option<String>,
    matching_releases: usize,
    present: bool,
    stable: Option<bool>,
    deprecated: Option<bool>,
}

#[derive(Serialize)]
struct Row {
    version: String,
    deprecated: bool,
    snapshot: bool,
    nightly: bool,
    timestamp: Timestamp,
    published_at: Option<u64>,
    after_observation: bool,
    status: Status,
    reviewed_eligible: bool,
}

#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    datasource: &'static str,
    package: &'static str,
    manifest_sha256: String,
    metadata_sha256: String,
    observed_at: u64,
    now: u64,
    response_age_seconds: u64,
    response_fresh: bool,
    max_response_age_seconds: u64,
    ignore_deprecated: bool,
    timestamp_required: bool,
    effective_minimum_release_age_seconds: u64,
    current: Current,
    projection_complete: bool,
    full_config_supported: bool,
    executable: bool,
    artifact_complete: bool,
    rows: Vec<Row>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct RawRow<'a> {
    version: &'a str,
    flags: Flags,
    build_time: Option<&'a str>,
}

fn valid_base(base: &str) -> bool {
    matches!(base.len(), 40 | 64)
        && base.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && base.bytes().any(|b| b != b'0')
}

fn digest_matches(value: &str, digest: &str, limit: usize) -> bool {
    value.len() <= limit && format!("{:x}", Sha256::digest(value.as_bytes())) == digest
}

fn canonical(raw: &str) -> Option<Version> {
    let version = Version::parse(raw).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

// Gradle's comparator treats exactly three numeric tokens as equal even
// if separators/leading zeroes differ. A string token, extra token or
// missing token cannot compare equal to a canonical three-number current.
fn equal_current(raw: &str, current: &Version) -> bool {
    let mut parts = raw.split(['.', '-', '_', '+']);
    for expected in [current.major, current.minor, current.patch] {
        let Some(part) = parts.next() else {
            return false;
        };
        if part.is_empty()
            || !part.bytes().all(|b| b.is_ascii_digit())
            || part.parse::<u64>().ok() != Some(expected)
        {
            return false;
        }
    }
    parts.next().is_none()
}

fn parse_rows(data: &Value) -> Result<Vec<RawRow<'_>>, String> {
    let input = data.as_array().ok_or(INVALID)?;
    let mut seen = BTreeMap::new();
    let mut rows = Vec::with_capacity(input.len());
    for row in input {
        let version = row.get("version").and_then(Value::as_str).ok_or(INVALID)?;
        validate_name(version)?;
        let flags = Flags {
            snapshot: flag(row, "snapshot")?,
            nightly: flag(row, "nightly")?,
            broken: flag(row, "broken")?,
        };
        if flag(row, "yanked")? {
            return Err(INVALID.into());
        }
        let build_time = match row.get("buildTime") {
            None => None,
            Some(value) => Some(value.as_str().ok_or(INVALID)?),
        };
        let raw = RawRow {
            version,
            flags,
            build_time,
        };
        match seen.insert(version, raw) {
            Some(old) if old != raw => return Err(INVALID.into()),
            Some(_) => {}
            None => rows.push(raw),
        }
    }
    Ok(rows)
}

/// Gradle's available version feed uses exactly yyyyMMddHHmmss±HHMM.
/// Dates outside this finite Gregorian format are not inferred. The
/// explicit offset can differ from UTC; no host time-zone is consulted.
fn parse_build_time(raw: &str) -> Option<u64> {
    let bytes = raw.as_bytes();
    if bytes.len() != 19
        || !bytes[..14].iter().all(u8::is_ascii_digit)
        || !matches!(bytes[14], b'+' | b'-')
        || !bytes[15..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let value = |start: usize, end: usize| {
        std::str::from_utf8(&bytes[start..end])
            .ok()?
            .parse::<u64>()
            .ok()
    };
    let year = value(0, 4)?;
    let month = value(4, 6)?;
    let day = value(6, 8)?;
    let hour = value(8, 10)?;
    let minute = value(10, 12)?;
    let second = value(12, 14)?;
    let offset_hour = value(15, 17)?;
    let offset_minute = value(17, 19)?;
    super::calendar::epoch(super::calendar::Calendar {
        year,
        month,
        day,
        hour,
        minute,
        second,
        offset_hour,
        offset_minute,
        positive_offset: bytes[14] == b'+',
    })
}

fn timestamp(raw: Option<&str>, now: u64) -> (Timestamp, Option<u64>) {
    let Some(raw) = raw else {
        return (Timestamp::Missing, None);
    };
    let Some(date) = parse_build_time(raw) else {
        return (Timestamp::Unsupported, None);
    };
    if date <= EPOCH_2000 || u128::from(date) >= u128::from(now) + 86400 {
        return (Timestamp::OutOfWindow, None);
    }
    (Timestamp::Parsed, Some(date))
}

pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        manifest,
        metadata,
        trusted,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || manifest.base != base
        || metadata.base != base
        || trusted.base != base
        || manifest.file != FILE
        || metadata.datasource != "gradle-version"
        || metadata.package != "gradle"
        || metadata.endpoint != ENDPOINT
        || !digest_matches(&manifest.contents, &manifest.sha256, 1_048_576)
        || !digest_matches(&metadata.body, &metadata.sha256, MAX_RESPONSE)
        || trusted.manifest_sha256 != manifest.sha256
        || trusted.metadata_sha256 != metadata.sha256
        || !(EPOCH_2000..=LAST_SUPPORTED_NOW).contains(&trusted.now)
        || trusted.observed_at < EPOCH_2000
        || trusted.observed_at > trusted.now
    {
        return Err(INVALID.into());
    }
    let dependencies = crate::providers::extract(FILE, &manifest.contents)?;
    let [dependency] = dependencies.as_slice() else {
        return Err(INVALID.into());
    };
    if dependency.manager != "gradle-wrapper"
        || dependency.datasource != metadata.datasource
        || dependency.name != metadata.package
        || dependency.file != FILE
    {
        return Err(INVALID.into());
    }
    let current_version = canonical(&dependency.current).ok_or(INVALID)?;
    let Unique(data) = serde_json::from_str::<Unique<true>>(&metadata.body).map_err(|_| INVALID)?;
    let rows = parse_rows(&data)?;
    let current_matches = rows
        .iter()
        .filter(|row| {
            classify(row.flags) != Projection::Excluded
                && equal_current(row.version, &current_version)
        })
        .collect::<Vec<_>>();
    let current_deprecated = current_matches.first().map(|row| row.flags.broken);
    let current = Current {
        declaration: dependency.current.clone(),
        matched_version: current_matches.first().map(|row| row.version.to_owned()),
        matching_releases: current_matches.len(),
        present: current_deprecated.is_some(),
        stable: current_deprecated.map(|_| true),
        deprecated: current_deprecated,
    };
    let fresh = response_fresh(
        trusted.now,
        trusted.observed_at,
        trusted.max_response_age_seconds,
    );
    let minimum = effective_age(
        trusted.minimum_release_age_seconds,
        trusted.minimum_release_age_buffer_seconds,
    )
    .ok_or(INVALID)?;
    let mut complete = fresh && current_matches.len() == 1;
    let mut projected = Vec::with_capacity(rows.len());
    for row in rows {
        let (date_kind, published_at) = timestamp(row.build_time, trusted.now);
        let after_observation = published_at.is_some_and(|date| date > trusted.observed_at);
        if classify(row.flags) != Projection::Excluded && after_observation {
            complete = false;
        }
        let status = if classify(row.flags) == Projection::Excluded {
            Status::ChannelExcluded
        } else if let Some(version) = canonical(row.version) {
            if version <= current_version {
                Status::NotUpgrade
            } else if deprecated_target(
                trusted.ignore_deprecated,
                current_deprecated,
                row.flags.broken,
            ) {
                Status::DeprecatedTarget
            } else if matches!(date_kind, Timestamp::Unsupported | Timestamp::OutOfWindow) {
                complete = false;
                Status::TimestampUnsupported
            } else {
                match release_age(
                    trusted.now,
                    published_at,
                    minimum,
                    trusted.timestamp_required,
                ) {
                    ReleaseAge::Ready => Status::Eligible,
                    ReleaseAge::Pending => Status::ReleaseTooYoung,
                    ReleaseAge::Missing => {
                        complete = false;
                        Status::MissingTimestamp
                    }
                    ReleaseAge::Future => Status::FutureRelease,
                }
            }
        } else {
            complete = false;
            Status::UnsupportedVersion
        };
        projected.push(Row {
            version: row.version.to_owned(),
            deprecated: row.flags.broken,
            snapshot: row.flags.snapshot,
            nightly: row.flags.nightly,
            timestamp: date_kind,
            published_at,
            after_observation,
            status,
            reviewed_eligible: false,
        });
    }
    // A row may be source-eligible even if a stale response, absent current
    // release or unsupported sibling makes the full reviewed projection
    // incomplete. Never claim reviewed eligibility in that case.
    for row in &mut projected {
        row.reviewed_eligible = complete && row.status == Status::Eligible;
    }
    Ok(Report {
        schema,
        base,
        datasource: "gradle-version",
        package: "gradle",
        manifest_sha256: manifest.sha256,
        metadata_sha256: metadata.sha256,
        observed_at: trusted.observed_at,
        now: trusted.now,
        response_age_seconds: trusted.now - trusted.observed_at,
        response_fresh: fresh,
        max_response_age_seconds: trusted.max_response_age_seconds,
        ignore_deprecated: trusted.ignore_deprecated,
        timestamp_required: trusted.timestamp_required,
        effective_minimum_release_age_seconds: minimum,
        current,
        projection_complete: complete,
        full_config_supported: false,
        executable: false,
        artifact_complete: false,
        rows: projected,
    })
}

#[cfg(test)]
mod tests {
    use super::{EPOCH_2000, Timestamp, canonical, equal_current, parse_build_time, timestamp};

    #[test]
    fn explicit_offsets_leap_days_and_invalid_calendar_fields() {
        assert_eq!(parse_build_time("19700101000000+0000"), Some(0));
        assert_eq!(parse_build_time("20270101000000+0000"), Some(1_798_761_600));
        assert_eq!(parse_build_time("20270101020000+0200"), Some(1_798_761_600));
        assert_eq!(parse_build_time("20261231200000-0400"), Some(1_798_761_600));
        assert!(parse_build_time("20240229010000+0000").is_some());
        for invalid in [
            "20230229010000+0000",
            "20260230010101+0000",
            "20261301000000+0000",
            "20261231240000+0000",
            "20261231006000+0000",
            "20261231000060+0000",
            "20261231000000+1401",
            "20261231000000+0160",
            "20261231000000Z",
            "19700101000000+0100",
            "20261231あ0000+0000",
        ] {
            assert_eq!(parse_build_time(invalid), None);
        }
        assert_eq!(
            timestamp(Some("20000101000000+0000"), EPOCH_2000),
            (Timestamp::OutOfWindow, None)
        );
        assert_eq!(timestamp(None, EPOCH_2000), (Timestamp::Missing, None));
    }

    #[test]
    fn equivalent_current_labels_do_not_silently_become_absent() {
        let current = canonical("8.5.0").unwrap();
        for raw in ["8.5.0", "08.5.0", "8-5-0", "8+5_0"] {
            assert!(equal_current(raw, &current));
        }
        for raw in ["8.5", "8.5.0.0", "8.5.0-final", "v8.5.0", "8..5.0", "8.5.1"] {
            assert!(!equal_current(raw, &current));
        }
    }
}
