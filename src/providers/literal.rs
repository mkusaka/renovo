//! Limited single-line declarations in executable manifests. No source is run.
use super::{Hit, hit, strip_prefix};
use regex::Regex;
use semver::Version;
use std::sync::LazyLock;

pub(super) static BAZEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)^[ \t]*bazel_dep\([ \t]*name[ \t]*=[ \t]*"([a-z][a-z0-9._-]*)"[ \t]*,[ \t]*version[ \t]*=[ \t]*"([0-9][0-9a-zA-Z.+-]*)"[ \t]*,?[ \t]*\)[ \t]*(?:#[^\n]*)?\r?$"#
).expect("Bazel module dependency")
});

pub(super) static MIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)^[ \t]*\{[ \t]*:([a-z][a-z0-9_]*)[ \t]*,[ \t]*"((?:~> )?[0-9][0-9a-zA-Z.+-]*)"[ \t]*\},?[ \t]*(?:#[^\n]*)?\r?$"#
).expect("Hex dependency")
});

pub(super) static SWIFT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)^[ \t]*\.package\([ \t]*url:[ \t]*"https://github\.com/([A-Za-z0-9_-]+/[A-Za-z0-9_.-]+?)(?:\.git)?"[ \t]*,[ \t]*(?:exact|from):[ \t]*"([0-9][0-9a-zA-Z.+-]*)"[ \t]*\),?[ \t]*(?://[^\n]*)?\r?$"#
).expect("Swift Package Manager dependency")
});

pub(super) static GEMSPEC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)^[ \t]*[a-zA-Z_][a-zA-Z0-9_]*\.add_(?:development_|runtime_)?dependency[ \t]+['"]([a-zA-Z0-9_.-]+)['"][ \t]*,[ \t]*['"]((?:~> )?[0-9][0-9a-zA-Z.+-]*)['"][ \t]*(?:#[^\n]*)?\r?$"#
).expect("Ruby gemspec dependency")
});

pub(super) static POD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)^[ \t]*pod[ \t]+['"]([A-Za-z0-9_.-]+)(?:/[A-Za-z0-9_.-]+)*['"][ \t]*,[ \t]*['"]((?:~> )?[0-9][0-9a-zA-Z.+-]*)['"][ \t]*(?:#[^\n]*)?\r?$"#
).expect("CocoaPods dependency")
});

static SBT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"(?m)^[ \t]*(?:libraryDependencies[ \t]*\+=[ \t]*)?"([A-Za-z0-9_.-]+)"[ \t]*%[ \t]*"([A-Za-z0-9_.-]+)"[ \t]*%[ \t]*"([0-9][0-9a-zA-Z.+-]*)"(?:[ \t]*%[ \t]*(?:Test|Provided|Runtime|Compile))?,?[ \t]*(?://[^\n]*)?\r?$"#
).expect("sbt Maven dependency")
});

pub(super) fn sbt(file: &str, content: &str) -> Vec<Hit> {
    SBT.captures_iter(content)
        .filter_map(|cap| {
            let version = cap.get(3)?;
            Version::parse(strip_prefix(version.as_str())).ok()?;
            let name = format!("{}:{}", &cap[1], &cap[2]);
            Some(hit(file, content, ("sbt", "maven"), &name, version.range()))
        })
        .collect()
}

pub(super) fn sbt_version(file: &str, content: &str) -> Vec<Hit> {
    let raw = content.trim();
    let Some((key, value)) = raw.split_once('=') else {
        return vec![];
    };
    let pin = value.trim();
    if key.trim() != "sbt.version" || Version::parse(pin).is_err() {
        return vec![];
    }
    let end = content.trim_end().len();
    vec![hit(
        file,
        content,
        ("sbt-version", "maven"),
        "org.scala-sbt:sbt",
        end - pin.len()..end,
    )]
}

static CONAN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9][A-Za-z0-9_.-]*)/([0-9][0-9A-Za-z.+-]*)$").expect("Conan recipe")
});

pub(super) fn conan(file: &str, content: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut active = false;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line.trim();
        let end = offset + line.trim_end().len();
        offset += line.len();
        if raw.starts_with('[') {
            active = matches!(
                raw,
                "[requires]" | "[tool_requires]" | "[build_requires]" | "[test_requires]"
            );
            continue;
        }
        if active
            && let Some(caps) = CONAN.captures(raw)
            && Version::parse(&caps[2]).is_ok()
        {
            hits.push(hit(
                file,
                content,
                ("conan", "conan"),
                &caps[1],
                end - caps[2].len()..end,
            ));
        }
    }
    hits
}
