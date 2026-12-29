//! Pairs in a single, exact YAML block path. Do not associate a version
//! with another entry across documents, duplicate blocks or alternate sources.
use super::{Hit, hit, image_pin};
use regex::Regex;
use semver::Version;
use std::sync::LazyLock;

static REPOSITORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[a-z0-9][a-z0-9._-]*(?::[0-9]+)?(?:/[a-z0-9][a-z0-9._-]*)*$")
        .expect("image repository")
});
static CHART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]*$").expect("chart name"));

struct PathSpec {
    manager: &'static str,
    path: &'static [&'static str],
    name: &'static str,
    version: &'static str,
}

fn spec(file: &str, source: &str) -> Option<PathSpec> {
    match file.rsplit('/').next()? {
        "values.yaml" | "values.yml" => Some(PathSpec {
            manager: "helm-values",
            path: &["image"],
            name: "repository",
            version: "tag",
        }),
        "fleet.yaml" | "fleet.yml" => Some(PathSpec {
            manager: "fleet",
            path: &["helm"],
            name: "chart",
            version: "version",
        }),
        _ if source.contains("apiVersion: packages.glasskube.dev/") => Some(PathSpec {
            manager: "glasskube",
            path: &["spec", "packageInfo"],
            name: "name",
            version: "version",
        }),
        _ if source.contains("kind: Application") => Some(PathSpec {
            manager: "argocd",
            path: &["spec", "source"],
            name: "chart",
            version: "targetRevision",
        }),
        _ if source.contains("kind: HelmRelease") => Some(PathSpec {
            manager: "flux",
            path: &["spec", "chart", "spec"],
            name: "chart",
            version: "version",
        }),
        _ => None,
    }
}

pub(super) fn extract(file: &str, source: &str) -> Option<Hit> {
    let spec = spec(file, source)?;
    let mut path = Vec::<(usize, &str)>::new();
    let mut api = None;
    let mut kind = None;
    let mut name = None;
    let mut version = None;
    let mut seen = false;
    let mut started = false;
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let raw = line.split_once('#').map_or(line, |(s, _)| s).trim_end();
        let field = raw.trim_start();
        let indent = raw.len() - field.len();
        let end = offset + raw.len();
        offset += line.len();
        if field.is_empty() {
            continue;
        }
        if field == "---" && !started {
            started = true;
            continue;
        }
        started = true;
        if matches!(field, "---" | "...") || raw.starts_with('\t') {
            return None;
        }
        while path.last().is_some_and(|(level, _)| *level >= indent) {
            path.pop();
        }
        let (key, value) = field.split_once(':').unwrap_or((field, ""));
        let value = value.trim_start();
        if indent == 0 {
            match key {
                "apiVersion" if api.replace(value).is_some() => return None,
                "kind" if kind.replace(value).is_some() => return None,
                _ => {}
            }
        }
        if path
            .iter()
            .map(|(_, name)| *name)
            .eq(spec.path.iter().copied())
        {
            let (value, quotes) = super::text::scalar(value)?;
            match key {
                "digest" | "registry" | "path" | "git" | "chartRef" => return None,
                key if key == spec.name && name.replace(value).is_some() => return None,
                key if key == spec.version => {
                    let end = end - quotes;
                    if version.replace(end - value.len()..end).is_some() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        // Keep scalar and script fields on the stack as blockers for nested text.
        path.push((indent, if value.is_empty() { key } else { "" }));
        if path
            .iter()
            .map(|(_, name)| *name)
            .eq(spec.path.iter().copied())
        {
            if seen {
                return None;
            }
            seen = true;
        }
    }
    let name = name?;
    let span = version?;
    let pin = source.get(span.clone())?;
    let datasource = if spec.manager == "glasskube" {
        if !matches!(kind, Some("Package" | "ClusterPackage"))
            || !api?.starts_with("packages.glasskube.dev/")
            || !CHART.is_match(name)
            || Version::parse(pin.strip_prefix('v').unwrap_or(pin)).is_err()
        {
            return None;
        }
        "glasskube-packages"
    } else if spec.manager == "helm-values" {
        if !REPOSITORY.is_match(name)
            || !image_pin(pin)
            || name.contains(':') && !name.contains('/')
        {
            return None;
        }
        "docker"
    } else {
        if !CHART.is_match(name) || Version::parse(pin).is_err() {
            return None;
        }
        match spec.manager {
            "argocd" if kind != Some("Application") || !api?.starts_with("argoproj.io/") => {
                return None;
            }
            "flux"
                if kind != Some("HelmRelease") || !api?.starts_with("helm.toolkit.fluxcd.io/") =>
            {
                return None;
            }
            _ => {}
        }
        "helm"
    };
    Some(hit(file, source, (spec.manager, datasource), name, span))
}

/// Helm desired state files list named applications. Keep each chart and
/// version paired even when fields are in reverse order. Skip disabled entries.
#[derive(Default)]
struct Application<'a> {
    chart: Option<&'a str>,
    version: Option<std::ops::Range<usize>>,
    ignored: bool,
}

impl Application<'_> {
    fn finish(self, file: &str, source: &str, manager: &str) -> Option<Hit> {
        let (repo, chart) = self.chart?.split_once('/')?;
        let span = self.version?;
        if self.ignored
            || !CHART.is_match(repo)
            || !CHART.is_match(chart)
            || Version::parse(&source[span.clone()]).is_err()
        {
            return None;
        }
        Some(hit(file, source, (manager, "helm"), chart, span))
    }
}

pub(super) fn helmsman(file: &str, source: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut active = false;
    let mut entry_depth = None;
    let mut field_depth = None;
    let mut app = Application::default();
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let code = raw.trim_start();
        let indent = raw.len() - code.len();
        let end = offset + raw.len();
        offset += line.len();
        if code.is_empty() {
            continue;
        }
        if indent == 0 {
            hits.extend(std::mem::take(&mut app).finish(file, source, "helmsman"));
            active = code == "apps:";
            entry_depth = None;
            continue;
        }
        if !active {
            continue;
        }
        if *entry_depth.get_or_insert(indent) >= indent {
            hits.extend(std::mem::take(&mut app).finish(file, source, "helmsman"));
            field_depth = None;
            app.ignored = !code.ends_with(':');
            continue;
        }
        if *field_depth.get_or_insert(indent) != indent {
            continue;
        }
        let Some((key, raw_value)) = code.split_once(':') else {
            continue;
        };
        let Some((value, quote)) = super::text::scalar(raw_value.trim_start()) else {
            app.ignored = true;
            continue;
        };
        app.ignored |= match key {
            "chart" => app.chart.replace(value).is_some(),
            "version" => {
                let end = end - quote;
                app.version.replace(end - value.len()..end).is_some()
            }
            "enabled" => value != "true",
            _ => false,
        };
    }
    hits.extend(app.finish(file, source, "helmsman"));
    hits
}

pub(super) fn sveltos(file: &str, source: &str) -> Vec<Hit> {
    let mut app = Application::default();
    let mut hits = Vec::new();
    let mut offset = 0;
    let mut api = false;
    let mut kind = false;
    let mut spec = false;
    let mut charts = false;
    let mut depth = None;
    for line in source.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let mut code = raw.trim_start();
        let indent = raw.len() - code.len();
        let end = offset + raw.len();
        offset += line.len();
        if code.is_empty() {
            continue;
        }
        if indent == 0 {
            if code == "---" || code == "..." {
                return Vec::new();
            }
            hits.extend(std::mem::take(&mut app).finish(file, source, "sveltos"));
            if let Some(value) = code.strip_prefix("apiVersion:") {
                api = super::text::scalar(value.trim())
                    .is_some_and(|(name, _)| name.starts_with("config.projectsveltos.io/"));
            }
            if let Some(value) = code.strip_prefix("kind:") {
                kind = matches!(value.trim(), "ClusterProfile" | "Profile");
            }
            spec = api && kind && code == "spec:";
            charts = false;
            depth = None;
            continue;
        }
        if !spec {
            continue;
        }
        if indent == 2 && !code.starts_with("- ") {
            hits.extend(std::mem::take(&mut app).finish(file, source, "sveltos"));
            charts = code == "helmCharts:";
            depth = None;
            continue;
        }
        if !charts {
            continue;
        }
        if let Some(field) = code.strip_prefix("- ") {
            if *depth.get_or_insert(indent) != indent {
                continue;
            }
            hits.extend(std::mem::take(&mut app).finish(file, source, "sveltos"));
            code = field;
        } else if !depth.is_some_and(|level| level + 2 == indent) {
            continue;
        }
        let Some((key, value)) = code.split_once(':') else {
            continue;
        };
        let Some((value, quote)) = super::text::scalar(value.trim_start()) else {
            app.ignored = true;
            continue;
        };
        app.ignored |= match key {
            "chartName" => app.chart.replace(value).is_some(),
            "chartVersion" => {
                let end = end - quote;
                app.version.replace(end - value.len()..end).is_some()
            }
            "action" => value == "Uninstall",
            _ => false,
        };
    }
    hits.extend(app.finish(file, source, "sveltos"));
    hits
}
