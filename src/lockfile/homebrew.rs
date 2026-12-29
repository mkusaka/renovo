//! Opt-in Homebrew source updates. The ordinary version-only editor stays
//! disabled because a Formula needs a coupled URL and content digest.
pub mod platforms;

use crate::{Dependency, Update};
use regex::{Match, Regex};
use semver::Version;
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

const INVALID: &str = "unsupported Homebrew formula";
const DENIED: &str = "Homebrew source does not match approval";

/// Trusted supervisor input. The target hash must come from a reviewed
/// source independent of the archive supplier.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval<'a> {
    pub file: &'a str,
    pub current_url: &'a str,
    pub current_sha256: &'a str,
    pub next_url: &'a str,
    pub next_sha256: &'a str,
}

// Whole-document grammar. Never evaluate Ruby or search for URL fragments
// inside interpolated expressions, comments, heredocs or secondary blocks.
static FORMULA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\Aclass (?<class>[A-Z][a-z0-9]*) < Formula\r?\n",
        r#"(?:  desc "[a-zA-Z0-9 .,:_+()/-]{1,256}"\r?\n)?"#,
        r#"(?:  homepage "https://github.com/(?<home>[a-zA-Z0-9_/-]+)"\r?\n)?"#,
        r#"  url "(?<url>https://github.com/[a-zA-Z0-9_./-]+)"\r?\n"#,
        r#"  sha256 "(?<sha>[0-9a-f]{64})"\r?\n"#,
        r#"(?:  license "[a-zA-Z0-9.+-]{1,80}"\r?\n)?"#,
        r#"(?:\r?\n  def install\r?\n    bin\.install "(?<bin>[a-z0-9]+)"\r?\n  end\r?\n)?"#,
        r"end(?:\r?\n)?\z",
    ))
    .expect("constant Formula grammar")
});

fn stable(value: &str) -> Result<Version, &'static str> {
    let version = Version::parse(value).map_err(|_| INVALID)?;
    if !version.build.is_empty() || !version.pre.is_empty() {
        return Err(INVALID);
    }
    Ok(version)
}

struct Formula<'a> {
    dep: Dependency,
    url: Match<'a>,
    sha: Match<'a>,
    asset: bool,
}

impl Formula<'_> {
    fn target(&self, next: &str) -> String {
        let name = &self.dep.name;
        if self.asset {
            let repo = name.rsplit('/').next().unwrap_or_default();
            format!("https://github.com/{name}/releases/download/v{next}/{repo}-{next}.tar.gz")
        } else {
            format!("https://github.com/{name}/archive/refs/tags/v{next}.tar.gz")
        }
    }
}

fn parse<'a>(file: &str, source: &'a str) -> Result<Formula<'a>, &'static str> {
    if source.len() > 16 * 1024 || file.len() > 128 {
        return Err(INVALID);
    }
    let fields = FORMULA.captures(source).ok_or(INVALID)?;
    let url = fields.name("url").ok_or(INVALID)?;
    let sha = fields.name("sha").ok_or(INVALID)?;
    let path = url
        .as_str()
        .strip_prefix("https://github.com/")
        .ok_or(INVALID)?;
    let (owner, rest) = path.split_once('/').ok_or(INVALID)?;
    let (repo, suffix) = rest.split_once('/').ok_or(INVALID)?;
    let name = format!("{owner}/{repo}");
    if !(1..=39).contains(&owner.len())
        || owner.starts_with('-')
        || owner.ends_with('-')
        || owner.contains("--")
        || !owner
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || v == b'-')
        || repo != fields["class"].to_ascii_lowercase()
        || file != format!("Formula/{repo}.rb")
        || fields.name("bin").is_some_and(|v| v.as_str() != repo)
        || fields.name("home").is_some_and(|v| v.as_str() != name)
    {
        return Err(INVALID);
    }
    let (current, asset) = if let Some(tag) = suffix.strip_prefix("archive/refs/tags/v") {
        (tag.strip_suffix(".tar.gz").ok_or(INVALID)?, false)
    } else {
        let (tag, _) = suffix
            .strip_prefix("releases/download/v")
            .and_then(|v| v.split_once('/'))
            .ok_or(INVALID)?;
        (tag, true)
    };
    stable(current)?;
    let parsed = Formula {
        dep: Dependency {
            manager: "homebrew".into(),
            datasource: "github-releases".into(),
            name,
            current: current.into(),
            file: file.into(),
        },
        url,
        sha,
        asset,
    };
    if parsed.target(current) != url.as_str() {
        return Err(INVALID);
    }
    Ok(parsed)
}

pub fn extract(file: &str, source: &str) -> Result<Dependency, &'static str> {
    Ok(parse(file, source)?.dep)
}

/// Compute a two-span edit from trusted release provenance and raw compressed
/// archive bytes. The caller must bind the source to a reviewed revision.
/// This function never extracts, executes, downloads or publishes anything.
pub fn edit(
    source: &str,
    update: &Update,
    approval: &Approval<'_>,
    archive: &[u8],
) -> Result<String, &'static str> {
    let formula = parse(approval.file, source)?;
    if formula.dep != update.dep
        || formula.url.as_str() != approval.current_url
        || formula.sha.as_str() != approval.current_sha256
        || stable(&update.next)? <= stable(&formula.dep.current)?
        || formula.target(&update.next) != approval.next_url
        || approval.current_sha256 == approval.next_sha256
        || approval.next_sha256.len() != 64
        || archive.len() > 64 * 1024 * 1024
        || !archive.starts_with(&[0x1f, 0x8b, 8])
        || format!("{:x}", Sha256::digest(archive)) != approval.next_sha256
    {
        return Err(DENIED);
    }
    let mut edited = source.to_owned();
    edited.replace_range(formula.sha.range(), approval.next_sha256);
    edited.replace_range(formula.url.range(), approval.next_url);
    Ok(edited)
}
