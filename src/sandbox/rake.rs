//! Test-only cross-check against the preloaded image. No repository input
//! or worker output is passed to the independent metadata process.
use super::{Cancellation, Limits, spec, supervisor};
use serde::Deserialize;

const PROBE: &str = r#"
spec = Gem::Specification.find_by_name("rake", Rake::VERSION)
print JSON.generate({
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
    platform: &'a str,
    dependencies: usize,
    bundler: &'a str,
}

fn matches(input: &[u8], rake: &str, lock: &str) -> bool {
    let Ok(meta) = serde_json::from_slice::<Installed<'_>>(input) else {
        return false;
    };
    if meta.rake != rake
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
    if platforms.is_empty()
        || !platforms.lines().all(|line| {
            line.strip_prefix("  ").is_some_and(|p| {
                !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            })
        })
    {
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
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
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
    let meta = br#"{"rake":"13.3.0","platform":"ruby","dependencies":0,"bundler":"4.0.1"}"#;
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
    for (field, value) in [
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
    let raw = std::str::from_utf8(meta).unwrap();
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
