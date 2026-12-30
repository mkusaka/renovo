//! Offline review of literal tag + digest pairs. The caller must authenticate
//! registry observations independently. No operation here authorizes a push.
mod compose;
use crate::planner::{docker_month, image_rank, image_tag};
use crate::unique_json::{from_object, object};
pub use compose::compose_history_matches;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, io::Read, sync::LazyLock};

const INVALID: &str = "invalid Docker digest review";
const LIMIT: usize = 16 * 1024 * 1024;
const MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
const DOCKER_MANIFEST: &str = "application/vnd.docker.distribution.manifest.v2+json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval<'a> {
    pub file: &'a str,
    pub source_sha256: &'a str,
    pub image: &'a str,
    pub current_tag: &'a str,
    pub next_tag: &'a str,
    pub current_digest: &'a str,
    pub next_digest: &'a str,
    pub occurrences: usize,
}

/// The exact UTF-8 response, never a parsed and reserialized document.
/// Its SHA-256 cannot authenticate the image name or tag on its own.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence<'a> {
    pub image: &'a str,
    pub tag: &'a str,
    pub content_digest: &'a str,
    pub manifest: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Descriptor<'a> {
    digest: &'a str,
    media_type: &'a str,
    size: u64,
}

// Descriptors may include OCI extensions. Their three required fields
// must be named even when the descriptor is inside a list.
#[derive(Deserialize)]
struct DescriptorRecord<'a>(#[serde(borrow, deserialize_with = "object")] Descriptor<'a>);

#[derive(Deserialize)]
#[serde(tag = "mediaType")]
enum Document<'a> {
    #[serde(
        rename = "application/vnd.oci.image.manifest.v1+json",
        alias = "application/vnd.docker.distribution.manifest.v2+json"
    )]
    Image {
        #[serde(rename = "schemaVersion")]
        schema: u8,
        #[serde(borrow, deserialize_with = "object")]
        config: Descriptor<'a>,
        #[serde(borrow)]
        layers: Vec<DescriptorRecord<'a>>,
    },
    #[serde(
        rename = "application/vnd.oci.image.index.v1+json",
        alias = "application/vnd.docker.distribution.manifest.list.v2+json"
    )]
    Index {
        #[serde(rename = "schemaVersion")]
        schema: u8,
        #[serde(borrow)]
        manifests: Vec<DescriptorRecord<'a>>,
    },
}

fn digest(text: &str) -> bool {
    text.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex.bytes().any(|b| b != b'0')
            && hex
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}
fn descriptor(d: &Descriptor<'_>) -> bool {
    d.size > 0 && digest(d.digest) && !d.media_type.is_empty()
}
fn document(text: &str) -> bool {
    if text.len() > 1024 * 1024 {
        return false;
    }
    match from_object::<Document<'_>>(text.as_bytes()) {
        Ok(Document::Image {
            schema: 2,
            config,
            layers,
        }) => {
            descriptor(&config)
                && matches!(
                    config.media_type,
                    "application/vnd.oci.image.config.v1+json"
                        | "application/vnd.docker.container.image.v1+json"
                )
                && layers.iter().all(|record| descriptor(&record.0))
        }
        Ok(Document::Index {
            schema: 2,
            manifests,
        }) => {
            !manifests.is_empty()
                && manifests.iter().all(|DescriptorRecord(m)| {
                    descriptor(m) && matches!(m.media_type, MANIFEST | DOCKER_MANIFEST)
                })
        }
        _ => false,
    }
}
fn tags(old: &str, new: &str) -> bool {
    if old.len() > 128 || new.len() > 128 || old.starts_with('v') != new.starts_with('v') {
        return false;
    }
    let (Some(a), Some(b)) = (
        image_tag(old.strip_prefix('v').unwrap_or(old), true),
        image_tag(new.strip_prefix('v').unwrap_or(new), true),
    ) else {
        return false;
    };
    old == new
        || (a.precision == b.precision
            && a.suffix == b.suffix
            && (docker_month(old).is_none() || docker_month(new).is_some())
            && image_rank(&b.version, b.revision) > image_rank(&a.version, a.revision))
}

static FROM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?i:FROM)[ \t]+([^ \t]+)(?:[ \t]+(?i:AS)[ \t]+([a-zA-Z][a-zA-Z0-9_.-]*))?$")
        .expect("simple stage")
});
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[a-z0-9]+(?:[_.-][a-z0-9]+)*(?:/[a-z0-9]+(?:[_.-][a-z0-9]+)*)*$")
        .expect("literal image name")
});

/// Return the complete preview only after every targeted stage agrees.
pub fn apply(
    file: &str,
    source: &str,
    a: &Approval<'_>,
    e: &Evidence<'_>,
) -> Result<String, &'static str> {
    let name = file.rsplit('/').next().ok_or(INVALID)?;
    let is_compose = matches!(
        name,
        "compose.yml" | "compose.yaml" | "docker-compose.yml" | "docker-compose.yaml"
    );
    if source.len() > LIMIT
        || file != a.file
        || !crate::git::valid_path(file)
        || (!is_compose && !matches!(name, "Dockerfile" | "Containerfile"))
        || !(1..=1024).contains(&a.occurrences)
        || a.image.len() > 255
        || !NAME.is_match(a.image)
        || !tags(a.current_tag, a.next_tag)
        || !digest(a.current_digest)
        || !digest(a.next_digest)
        || a.current_digest == a.next_digest
        || e.image != a.image
        || e.tag != a.next_tag
        || e.content_digest != a.next_digest
        || format!("{:x}", Sha256::digest(source)) != a.source_sha256
        || !document(&e.manifest)
        || format!("sha256:{:x}", Sha256::digest(&e.manifest)) != a.next_digest
    {
        return Err(INVALID);
    }
    let expected = format!("{}:{}@{}", a.image, a.current_tag, a.current_digest);
    let target = format!("{}:{}@{}", a.image, a.next_tag, a.next_digest);
    if is_compose {
        return compose::preview(source, &expected, &target, a.occurrences);
    }
    let mut aliases = BTreeSet::new();
    let mut output = String::with_capacity(source.len());
    let mut count = 0;
    let mut offset = 0;
    let mut copied = 0;
    for line in source.split_inclusive('\n') {
        let base = offset;
        offset += line.len();
        let raw = line.strip_suffix('\n').unwrap_or(line);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if raw.chars().any(|c| c.is_control() && c != '\t') {
            return Err(INVALID);
        }
        let instruction = raw.trim_matches([' ', '\t']);
        if instruction.is_empty() {
            continue;
        }
        if let Some(comment) = instruction.strip_prefix('#') {
            if comment.contains('=') {
                return Err(INVALID);
            }
            continue;
        }
        if instruction.contains("<<") || instruction.ends_with(['\\', '`']) {
            return Err(INVALID);
        }
        if !instruction
            .split_ascii_whitespace()
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("FROM"))
        {
            continue;
        }
        let fields = FROM.captures(instruction).ok_or(INVALID)?;
        let image = fields.get(1).ok_or(INVALID)?;
        if image.as_str() == expected {
            count += 1;
            if count > a.occurrences {
                return Err(INVALID);
            }
            let start =
                base + raw.len() - raw.trim_start_matches([' ', '\t']).len() + image.start();
            output.push_str(&source[copied..start]);
            output.push_str(&target);
            copied = start + expected.len();
        } else if image.as_str() != "scratch" && !aliases.contains(image.as_str()) {
            return Err(INVALID);
        }
        if let Some(alias) = fields.get(2)
            && (aliases.len() >= 1024 || !aliases.insert(alias.as_str().to_ascii_lowercase()))
        {
            return Err(INVALID);
        }
    }
    if count != a.occurrences {
        return Err(INVALID);
    }
    output.push_str(&source[copied..]);
    if output.len() > LIMIT {
        return Err(INVALID);
    }
    Ok(output)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request<'a> {
    schema: u8,
    file: &'a str,
    source: String,
    #[serde(borrow, deserialize_with = "object")]
    approval: Approval<'a>,
    #[serde(borrow, deserialize_with = "object")]
    evidence: Evidence<'a>,
}
#[derive(Serialize)]
pub struct Review {
    pub schema: u8,
    pub tag_changed: bool,
    pub occurrences: usize,
    pub output_sha256: String,
}

pub fn read_review(reader: impl Read) -> Result<Review, &'static str> {
    let mut data = zeroize::Zeroizing::new(Vec::new());
    reader
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() > LIMIT {
        return Err(INVALID);
    }
    let req: Request<'_> = from_object(&data).map_err(|_| INVALID)?;
    if req.schema != 1 {
        return Err(INVALID);
    }
    let output = apply(req.file, &req.source, &req.approval, &req.evidence)?;
    Ok(Review {
        schema: 1,
        tag_changed: req.approval.current_tag != req.approval.next_tag,
        occurrences: req.approval.occurrences,
        output_sha256: format!("{:x}", Sha256::digest(output)),
    })
}
