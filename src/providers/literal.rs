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

pub(super) static LEIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*(?::dependencies[ \t]*\[)?\[([A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)[ \t]+"([0-9][0-9A-Za-z.+-]*)"\]\]?\)?[ \t]*(?:;[^\n]*)?\r?$"#).expect("Leiningen coordinate")
});

pub(super) static EDN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*(?:\{?[ \t]*:deps[ \t]*\{[ \t]*)?([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)[ \t]+\{[ \t]*:mvn/version[ \t]+"([0-9][0-9A-Za-z.+-]*)"[ \t]*\}\}?\}?[ \t]*,?[ \t]*(?:;[^\n]*)?\r?$"#).expect("EDN Maven coordinate")
});

pub(super) static PAKET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*nuget[ \t]+([A-Za-z0-9_.-]+)[ \t]+(?:==[ \t]+)?([0-9][0-9A-Za-z.+-]*)[ \t]*(?://[^\n]*)?\r?$").expect("Paket NuGet declaration")
});

pub(super) static KOTLIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*@file:DependsOn\([ \t]*"([A-Za-z0-9_.-]+:[A-Za-z0-9_.-]+):([0-9][0-9A-Za-z.+-]*)"[ \t]*\)[ \t]*(?://[^\n]*)?\r?$"#).expect("Kotlin Maven dependency")
});

static FVM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*\{\s*"flutter"\s*:\s*"([0-9][0-9A-Za-z.+-]*)"\s*\}\s*$"#).expect("FVM pin")
});
static SCALAFMT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^version[ \t]*=[ \t]*"([0-9][0-9A-Za-z.+-]*)"[ \t]*(?:#[^\n]*)?\r?$"#)
        .expect("Scalafmt version")
});

pub(super) fn configuration(file: &str, content: &str, fvm: bool) -> Vec<Hit> {
    let (pattern, source, package) = if fvm {
        (&*FVM, ("fvm", "flutter-version"), "flutter")
    } else {
        (
            &*SCALAFMT,
            ("scalafmt", "github-releases"),
            "scalameta/scalafmt",
        )
    };
    let mut matches = pattern.captures_iter(content);
    let Some(pin) = matches.next().and_then(|cap| cap.get(1)) else {
        return vec![];
    };
    if matches.next().is_some() || Version::parse(pin.as_str()).is_err() {
        return vec![];
    }
    vec![hit(file, content, source, package, pin.range())]
}

pub(super) static MINT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*([A-Za-z0-9_-]+/[A-Za-z0-9_.-]+)@(v?[0-9][0-9A-Za-z.+-]*)[ \t]*(?:#[^\n]*)?\r?$").expect("Mint GitHub pin")
});

pub(super) static PUPPET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*mod[ \t]+['"]([A-Za-z0-9_]+-[A-Za-z0-9_]+)['"][ \t]*,[ \t]*['"]([0-9][0-9A-Za-z.+-]*)['"][ \t]*(?:#[^\n]*)?\r?$"#).expect("Puppet Forge dependency")
});

pub(super) static CPAN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*(?:requires|recommends|suggests)[ \t]+['"]([A-Za-z][A-Za-z0-9_]*(?:::[A-Za-z0-9_]+)*)['"][ \t]*,[ \t]*['"]([0-9][0-9a-zA-Z.+-]*)['"][ \t]*;[ \t]*(?:#[^\n]*)?\r?$"#).expect("CPAN dependency")
});

pub(super) static TYPST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*#import[ \t]+"@preview/([a-z0-9-]+):([0-9][0-9a-zA-Z.+-]*)"[ \t]*(?::[ \t]*(?:\*|[A-Za-z0-9_, -]+))?[ \t]*(?://[^\n]*)?\r?$"#).expect("Typst preview package")
});

pub(super) static REBAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*\{[ \t]*([a-z][a-zA-Z0-9_]*)[ \t]*,[ \t]*"([0-9][0-9a-zA-Z.+-]*)"[ \t]*\},?[ \t]*(?:%[^\n]*)?\r?$"#).expect("Rebar package pair")
});

pub(super) static JENKINS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*([A-Za-z0-9_.-]+):([0-9][0-9A-Za-z.+-]*)[ \t]*(?:#[^\n]*)?\r?$")
        .expect("Jenkins plugin pin")
});

pub(super) static CAKE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*#(?:addin|tool)[ \t]+nuget:\?package=([A-Za-z0-9_.-]+)&version=([0-9][0-9A-Za-z.+-]*)[ \t]*(?://[^\n]*)?\r?$").expect("Cake dependency directive")
});

pub(super) static CABAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*build-depends:[ \t]*([A-Za-z0-9-]+)[ \t]*==[ \t]*([0-9]+\.[0-9]+\.[0-9]+),?[ \t]*(?:--[^\n]*)?\r?$").expect("Cabal exact dependency")
});

pub(super) static BICEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*module[ \t]+[a-zA-Z_][a-zA-Z0-9_]*[ \t]+'br:([a-z0-9.-]+/[a-z0-9_./-]+):([vV]?[0-9][0-9a-zA-Z._-]*)'[ \t]*=[ \t]*\{[ \t]*(?://[^\n]*)?\r?$").expect("Bicep registry module")
});

pub(super) static SCRIPT_SRC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*<script[ \t]+src="https://(?:cdn\.jsdelivr\.net/npm/|unpkg\.com/)((?:@[A-Za-z0-9_.-]+/)?[A-Za-z0-9_.-]+)@([0-9][0-9a-zA-Z.+-]*)/[a-zA-Z0-9_./-]+"[ \t]*></script>[ \t]*\r?$"#).expect("single unadorned script URL")
});

pub(super) static TERRAGRUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*terraform[ \t]*\{[ \t\r\n]*source[ \t]*=[ \t]*"git::https://github\.com/([A-Za-z0-9_-]+/[A-Za-z0-9_.-]+?)\.git(?://[A-Za-z0-9_./-]+)?\?ref=(v?[0-9][A-Za-z0-9.+-]*)"[ \t\r\n]*\}[ \t]*\r?$"#).expect("Terragrunt GitHub module")
});

pub(super) static BAZEL_GIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*git_repository\(\s*name\s*=\s*"[A-Za-z0-9_.-]+"\s*,\s*remote\s*=\s*"https://github\.com/([A-Za-z0-9_-]+/[A-Za-z0-9_.-]+?)\.git"\s*,\s*tag\s*=\s*"(v?[0-9][A-Za-z0-9.+-]*)"\s*,?\s*\)[ \t]*\r?$"#).expect("Bazel GitHub repository")
});

pub(super) static CDN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*import[ \t]+(?:[A-Za-z0-9_$*{}, ]+[ \t]+from[ \t]+)?["']https://(?:cdn\.jsdelivr\.net/npm/|unpkg\.com/)((?:@[A-Za-z0-9_.-]+/)?[A-Za-z0-9_.-]+)@([0-9][0-9a-zA-Z.+-]*)/[a-zA-Z0-9_./-]+["'];?[ \t]*\r?$"#).expect("CDN import")
});

pub(super) static FLAKE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*inputs\.[A-Za-z0-9_-]+\.url[ \t]*=[ \t]*"github:([A-Za-z0-9_-]+/[A-Za-z0-9_.-]+)/(v?[0-9][0-9A-Za-z.+-]*)"[ \t]*;[ \t]*(?:#[^\n]*)?\r?$"#).expect("tagged GitHub flake input")
});

static METEOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^['"]((?:@[A-Za-z0-9._-]+/)?[A-Za-z0-9._-]+)['"][ \t]*:[ \t]*['"]([0-9][0-9A-Za-z.+-]*)['"],?$"#).expect("Meteor npm requirement")
});
pub(super) fn meteor(file: &str, content: &str) -> Vec<Hit> {
    let mut active = false;
    let mut offset = 0;
    let mut hits = Vec::new();
    let mut pending = Vec::new();
    for line in content.split_inclusive('\n') {
        let base = offset + line.len() - line.trim_start().len();
        offset += line.len();
        let field = line.trim();
        if field.is_empty() || field.starts_with("//") {
            continue;
        }
        if !active {
            active = field == "Npm.depends({";
            continue;
        }
        if field == "});" {
            hits.append(&mut pending);
            active = false;
            continue;
        }
        if let Some(caps) = METEOR.captures(field)
            && let Some(pin) = caps.get(2)
            && Version::parse(pin.as_str()).is_ok()
        {
            pending.push(hit(
                file,
                content,
                ("meteor", "npm"),
                &caps[1],
                base + pin.start()..base + pin.end(),
            ));
        } else {
            pending.clear();
            active = false;
        }
    }
    hits
}
