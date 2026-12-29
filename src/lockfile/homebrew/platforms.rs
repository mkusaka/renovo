//! Offline four-archive Homebrew updates. The supervisor authenticates
//! the complete input formula, revision and independent release approvals.
//! This module never executes the formula or unpacks the supplied bytes.
use super::{Approval, DENIED, INVALID, stable};
use crate::{Dependency, Update};
use regex::{Match, Regex};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

pub const TARGETS: [&str; 4] = ["darwin_arm64", "darwin_amd64", "linux_arm64", "linux_amd64"];
pub const MAX_ARCHIVE: usize = 8 * 1024 * 1024;
const MAX_SOURCE: usize = 16 * 1024;

const ASSET: &str = concat!(
    r#"      url "(https://github.com/[a-zA-Z0-9_./-]+)"\r?\n"#,
    r#"      sha256 "([0-9a-f]{64})"\r?\n"#,
);

// Constrain the entire document. In particular, a matching URL in a
// comment or heredoc cannot replace one of the four platform branches.
static FORMULA: LazyLock<Regex> = LazyLock::new(|| {
    let header = concat!(
        r"\Aclass (?<class>[A-Z][a-z0-9]*) < Formula\r?\n",
        r#"(?:  desc "[a-zA-Z0-9 .,:_+()/-]+"\r?\n)?"#,
        r#"  homepage "https://github.com/(?<owner>[a-zA-Z0-9-]{1,39})/(?<repo>[a-z0-9]+)"\r?\n"#,
        r#"  version "(?<pin>[0-9.]+)"\r?\n"#,
        r#"(?:  license "[a-zA-Z0-9.+-]+"\r?\n)?"#,
        r#"(?:\r?\n  depends_on "git"\r?\n)?"#,
    );
    let branch = [
        r"    if Hardware::CPU\.arm\?\r?\n",
        ASSET,
        r"    else\r?\n",
        ASSET,
        r"    end\r?\n  end\r?\n",
    ]
    .concat();
    let footer = concat!(
        r#"\r?\n  def install\r?\n    bin\.install "(?<bin>[a-z0-9]+)"\r?\n  end\r?\n"#,
        r"(?:\r?\n  def caveats\r?\n    <<~EOS\r?\n(?<note>(?:      [ -~]+\r?\n)+)    EOS\r?\n  end\r?\n)?",
        r##"(?:\r?\n  test do\r?\n    assert_match version\.to_s, shell_output\("#\{bin\}/(?<test>[a-z0-9]+) version"\)\r?\n  end\r?\n)?"##,
        r"end(?:\r?\n)?\z",
    );
    Regex::new(
        &[
            header,
            r"\r?\n  on_macos do\r?\n",
            &branch,
            r"\r?\n  on_linux do\r?\n",
            &branch,
            footer,
        ]
        .concat(),
    )
    .expect("constant four-platform formula grammar")
});

struct Formula<'a> {
    dep: Dependency,
    pin: Match<'a>,
    pairs: [(Match<'a>, Match<'a>); 4],
}

fn url(name: &str, repo: &str, version: &str, target: &str) -> String {
    format!(
        "https://github.com/{name}/releases/download/v{version}/{repo}_{version}_{target}.tar.gz"
    )
}

fn parse<'a>(file: &str, source: &'a str) -> Result<Formula<'a>, &'static str> {
    if source.len() > MAX_SOURCE || file.len() > 128 {
        return Err(INVALID);
    }
    let fields = FORMULA.captures(source).ok_or(INVALID)?;
    let owner = &fields["owner"];
    let repo = &fields["repo"];
    let pin = fields.name("pin").ok_or(INVALID)?;
    stable(pin.as_str())?;
    if owner.starts_with('-')
        || owner.ends_with('-')
        || owner.contains("--")
        || fields["class"].to_ascii_lowercase() != repo
        || &fields["bin"] != repo
        || fields.name("test").is_some_and(|m| m.as_str() != repo)
        || file != format!("Formula/{repo}.rb")
    {
        return Err(INVALID);
    }
    if let Some(note) = fields.name("note") {
        let text = note.as_str();
        if text.contains('\\')
            || text.lines().any(|line| line.trim() == "EOS")
            || text.split('#').skip(1).any(|tail| {
                !tail.starts_with(' ')
                    && !tail.starts_with("{opt_bin}")
                    && !tail.starts_with("{HOMEBREW_PREFIX}")
            })
        {
            return Err(INVALID);
        }
    }
    let name = format!("{owner}/{repo}");
    // Each pair immediately follows the version capture in platform order.
    let mut captures = fields.iter().skip(5).flatten();
    let mut pair = |target: &str| {
        let link = captures.next().ok_or(INVALID)?;
        let sha = captures.next().ok_or(INVALID)?;
        if link.as_str() != url(&name, repo, pin.as_str(), target) {
            return Err(INVALID);
        }
        Ok((link, sha))
    };
    let pairs = [
        pair(TARGETS[0])?,
        pair(TARGETS[1])?,
        pair(TARGETS[2])?,
        pair(TARGETS[3])?,
    ];
    Ok(Formula {
        dep: Dependency {
            file: file.into(),
            manager: "homebrew".into(),
            datasource: "github-releases".into(),
            name,
            current: pin.as_str().into(),
        },
        pin,
        pairs,
    })
}

/// Parse only the supported four-platform form, without granting an update.
pub fn extract(file: &str, source: &str) -> Result<Dependency, &'static str> {
    Ok(parse(file, source)?.dep)
}

/// Verify all four independent approvals and compressed archive digests in
/// TARGETS order before returning one nine-field edit. Archive bytes remain
/// opaque. The caller must authenticate the approvals independently.
pub fn edit(
    source: &str,
    update: &Update,
    approvals: &[Approval<'_>; 4],
    archives: [&[u8]; 4],
) -> Result<String, &'static str> {
    let formula = parse(&update.dep.file, source)?;
    if formula.dep != update.dep
        || update.next.len() > 64
        || stable(&update.next)? <= stable(&formula.dep.current)?
    {
        return Err(DENIED);
    }
    let (_, repo) = formula.dep.name.split_once('/').ok_or(INVALID)?;
    for (i, approval) in approvals.iter().enumerate() {
        let (link, sha) = formula.pairs[i];
        let archive = archives[i];
        if approval.file != formula.dep.file
            || approval.current_url != link.as_str()
            || approval.current_sha256 != sha.as_str()
            || approval.next_url != url(&formula.dep.name, repo, &update.next, TARGETS[i])
            || approval.next_sha256.len() != 64
            || formula.pairs[..i]
                .iter()
                .any(|(_, old)| old.as_str() == approval.current_sha256)
            || formula
                .pairs
                .iter()
                .any(|(_, old)| old.as_str() == approval.next_sha256)
            || approvals[..i]
                .iter()
                .any(|prev| prev.next_sha256 == approval.next_sha256)
            || !(18..=MAX_ARCHIVE).contains(&archive.len())
            || !archive.starts_with(&[0x1f, 0x8b, 8])
            || archive[3] & 0xe0 != 0
            || format!("{:x}", Sha256::digest(archive)) != approval.next_sha256
        {
            return Err(DENIED);
        }
    }
    let mut edited = source.to_owned();
    for ((link, sha), approval) in formula.pairs.iter().zip(approvals).rev() {
        edited.replace_range(sha.range(), approval.next_sha256);
        edited.replace_range(link.range(), approval.next_url);
    }
    edited.replace_range(formula.pin.range(), &update.next);
    if edited.len() > MAX_SOURCE {
        return Err(DENIED);
    }
    Ok(edited)
}
