//! Test-only cross-check against the preloaded image. No repository input
//! or worker output is passed to the independent metadata process.
use super::{Cancellation, Limits, spec, supervisor};
use serde::Deserialize;

const PROBE: &str = r#"
spec = Gem::Specification.find_by_name("rake", Rake::VERSION)
cache = spec.cache_file
digest = ""
if File.file?(cache) && File.readable?(cache)
  data = File.binread(cache, 1_048_577)
  abort if data.empty? || data.bytesize > 1_048_576
  digest = Digest::SHA256.hexdigest(data)
end
print JSON.generate({
  cached_sha256: digest,
  local: Gem::Platform.local.to_s,
  rake: spec.version.to_s,
  platform: spec.platform.to_s,
  dependencies: spec.runtime_dependencies.length,
  bundler: Bundler::VERSION
})
"#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Installed<'a> {
    rake: &'a str,
    local: &'a str,
    cached_sha256: &'a str,
    platform: &'a str,
    dependencies: usize,
    bundler: &'a str,
}

fn sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// This rehearsal only runs on Linux. Bundler may write a generic Ruby
// entry or omit the local libc suffix when normalizing a Linux target.
fn platforms_match(platforms: &str, local: &str) -> bool {
    let linux = local
        .strip_suffix("-gnu")
        .or_else(|| local.strip_suffix("-musl"))
        .unwrap_or(local);
    let Some(arch) = linux.strip_suffix("-linux") else {
        return false;
    };
    if arch.is_empty() || !arch.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return false;
    }
    let allowed = [local, linux, "ruby"];
    let mut seen = [false; 3];
    platforms.split('\n').all(|line| {
        let Some(index) = allowed
            .iter()
            .position(|&name| line.strip_prefix("  ") == Some(name))
        else {
            return false;
        };
        !std::mem::replace(&mut seen[index], true)
    })
}

fn matches(input: &[u8], rake: &str, lock: &str) -> bool {
    let Ok(meta) = serde_json::from_slice::<Installed<'_>>(input) else {
        return false;
    };
    if (!meta.cached_sha256.is_empty() && !sha256(meta.cached_sha256))
        || meta.rake != rake
        || meta.dependencies != 0
        || meta.platform != "ruby"
        || [meta.rake, meta.bundler]
            .iter()
            .any(|v| semver::Version::parse(v).is_err())
    {
        return false;
    }
    let Some(mut sections) = lock.strip_suffix('\n').map(|body| body.split("\n\n")) else {
        return false;
    };
    let expected = format!("GEM\n  remote: https://rubygems.org/\n  specs:\n    rake ({rake})");
    if sections.next() != Some(expected.as_str()) {
        return false;
    }
    let Some(platforms) = sections.next().and_then(|s| s.strip_prefix("PLATFORMS\n")) else {
        return false;
    };
    if !platforms_match(platforms, meta.local) {
        return false;
    }
    let required = format!("DEPENDENCIES\n  rake (= {rake})");
    if sections.next() != Some(required.as_str()) {
        return false;
    }
    let mut trailer = sections.next();
    if let Some(checksums) = trailer.and_then(|s| s.strip_prefix("CHECKSUMS\n")) {
        // Some Bundler versions record only the name and version when
        // installed gems lack a cached archive. Neither form is trusted.
        let entry = format!("  rake ({rake})");
        let Some(rest) = checksums.strip_prefix(&entry) else {
            return false;
        };
        if !rest.is_empty()
            && !rest.strip_prefix(" sha256=").is_some_and(|digest| {
                sha256(digest) && (meta.cached_sha256.is_empty() || digest == meta.cached_sha256)
            })
        {
            return false;
        }
        trailer = sections.next();
    }
    let tool = format!("BUNDLED WITH\n   {}", meta.bundler);
    trailer == Some(tool.as_str()) && sections.next().is_none()
}

pub(crate) fn inspect(image: &str, rake: &str, lock: &str) {
    let limits = Limits {
        memory_mib: 256,
        timeout_secs: 60,
    };
    let flags = spec(
        image,
        &[
            "/usr/bin/env",
            "ruby",
            "-rrubygems",
            "-rrake",
            "-rbundler",
            "-rjson",
            "-rdigest/sha2",
            "-e",
            PROBE,
        ],
        limits,
    )
    .unwrap();
    let data = supervisor::run(flags, limits, &Cancellation::default(), None, 1024).unwrap();
    assert!(matches(&data, rake, lock));
    assert!(!matches(&data, rake, &lock.replace(rake, "12.0.0")));
}

#[test]
fn installed_rake_and_bundler_are_bound_to_the_only_dependency() {
    let meta = br#"{"rake":"13.3.0","platform":"ruby","dependencies":0,"bundler":"4.0.1","cached_sha256":"","local":"x86_64-linux-gnu"}"#;
    let lock = "GEM\n  remote: https://rubygems.org/\n  specs:\n    rake (13.3.0)\n\nPLATFORMS\n  ruby\n  x86_64-linux-gnu\n\nDEPENDENCIES\n  rake (= 13.3.0)\n\nBUNDLED WITH\n   4.0.1\n";
    let receipt = format!(
        "CHECKSUMS\n  rake (13.3.0) sha256={}\n\nBUNDLED WITH",
        "b".repeat(64)
    );
    for updated in [
        lock.to_string(),
        lock.replace("BUNDLED WITH", "CHECKSUMS\n  rake (13.3.0)\n\nBUNDLED WITH"),
        lock.replace("BUNDLED WITH", &receipt),
    ] {
        assert!(matches(meta, "13.3.0", &updated));
    }
    let raw = std::str::from_utf8(meta).unwrap();
    let cached = |value: &str| {
        raw.replace(
            r#""cached_sha256":"""#,
            &format!(r#""cached_sha256":"{value}""#),
        )
    };
    let with_receipt = lock.replace("BUNDLED WITH", &receipt);
    assert!(matches(
        cached(&"b".repeat(64)).as_bytes(),
        "13.3.0",
        &with_receipt
    ));
    assert!(!matches(
        cached(&"c".repeat(64)).as_bytes(),
        "13.3.0",
        &with_receipt
    ));
    assert!(!matches(cached("bad").as_bytes(), "13.3.0", lock));
    assert!(matches(
        meta,
        "13.3.0",
        &lock.replace("x86_64-linux-gnu", "x86_64-linux")
    ));
    for (field, value) in [
        ("x86_64-linux-gnu", "aarch64-linux-gnu"),
        ("x86_64-linux-gnu", "x86_64-linux-musl"),
        ("x86_64-linux-gnu", "ruby"),
        ("rake (13.3.0)", "rake (12.0.0)"),
        ("rake (= 13.3.0)", "rake (~> 13.3.0)"),
        ("rubygems.org", "example.invalid"),
        ("4.0.1", "4.0.2"),
        ("    rake", "    other (1.0.0)\n    rake"),
        (
            "BUNDLED WITH",
            "CHECKSUMS\n  rake (13.3.0) sha256=bad\n\nBUNDLED WITH",
        ),
    ] {
        assert!(!matches(meta, "13.3.0", &lock.replace(field, value)));
    }
    for (field, value) in [
        ("ruby", "native"),
        ("13.3.0", "13.3.1"),
        ("4.0.1", "4.0.2"),
        ("dependencies\":0", "dependencies\":1"),
    ] {
        assert!(!matches(
            raw.replace(field, value).as_bytes(),
            "13.3.0",
            lock
        ));
    }
}
