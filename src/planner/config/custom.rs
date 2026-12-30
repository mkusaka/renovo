//! Closed, offline projections of the pinned annotation presets.
use serde_json::{Value, json};

const HINT: &str =
    r"(?m)^[ \t]*# renovate: datasource=(?<datasource>[\w.-]+) depName=(?<depName>[^\s]+)";
const OPTIONS: &str = r"(?: versioning=(?<versioning>\S+))?(?: extractVersion=(?<extractVersion>\S+))?(?: registryUrl=(?<registryUrl>\S+))?";
const VERSION: &str = r"(?<currentValue>[0-9A-Za-z.+-]+)";
const VARIABLE: &str = r"[a-zA-Z0-9_]+_VERSION";
const LINE: &str = r"[ \t]*\r?\n[ \t]*";

fn quoted(prefix: &str) -> Vec<String> {
    ["", "'", "\""]
        .map(|q| format!(r"{prefix}{q}{VERSION}{q}(?:[ \t]|\r?\n)"))
        .into()
}

pub(super) fn lookup(key: &str) -> Option<Value> {
    let (files, binding, alias) = match key {
        "githubActionsVersions" => (
            json!([
                r"/(?:^|/)(?:workflow-templates|\.(?:github|gitea|forgejo)/(?:workflows|actions))/[^\n]+\.ya?ml$/",
                r"/(?:^|/)action\.ya?ml$/"
            ]),
            "yaml",
            true,
        ),
        "azurePipelinesVersions" => (
            json!([
                "**/.azuredevops/**/*.{yml,yaml}",
                "azure*pipeline*.{yml,yaml}"
            ]),
            "yaml",
            true,
        ),
        "gitlabPipelineVersions" => (json!(["**/*.gitlab-ci.{yml,yaml}"]), "yaml", false),
        "makefileVersions" => (
            json!(["**/[Mm]akefile", "**/GNUMakefile", "**/*.mk"]),
            "make",
            false,
        ),
        "dockerfileVersions" => (
            json!([
                "**/[Dd]ockerfile*",
                "**/[Cc]ontainerfile*",
                "**/*.[Dd]ockerfile*",
                "**/*.[Cc]ontainerfile*"
            ]),
            "docker",
            true,
        ),
        "bitbucketPipelinesVersions" => (json!(["**/*-pipelines.yml"]), "bitbucket", true),
        "mavenPropertyVersions" => {
            let pattern = |source: &str| {
                let property = r"[A-Za-z_][A-Za-z0-9_.-]*\.version";
                format!(
                    r"<!--\s?renovate:{source} depName=(?<depName>[^\s<>]+)(?: packageName=(?<packageName>\S+))?{OPTIONS}\s+-->\s+<(?<renovoProperty>{property})>{VERSION}</(?<renovoClosingProperty>{property})>"
                )
            };
            return Some(json!({"customManagers":[
                {"customType":"regex","managerFilePatterns":["**/pom.xml"],
                 "matchStrings":[pattern("")],"datasourceTemplate":"maven"},
                {"customType":"regex","managerFilePatterns":["**/pom.xml"],
                 "matchStrings":[pattern(r" datasource=(?<datasource>[A-Za-z0-9_.-]+)")]}
            ]}));
        }
        "helmChartYamlAppVersions" => {
            let prefix = format!(
                r"(?m)^[ \t]*#[ \t]*renovate: image=(?<depName>\S+){LINE}appVersion:[ \t]*"
            );
            return Some(json!({"customManagers":[{
                "customType":"regex","managerFilePatterns":["**/Chart.yaml"],
                "datasourceTemplate":"docker","matchStrings":quoted(&prefix)
            }]}));
        }
        "valeVersions" => {
            return Some(json!({"customManagers":[{
                "customType":"regex","managerFilePatterns":[r"/(?:^|/)\.vale\.ini$/"],
                "datasourceTemplate":"github-releases",
                "matchStrings":[r"https://github\.com/(?<packageName>[a-zA-Z0-9_.-]+/[a-zA-Z0-9_.-]+)/releases/download/(?<currentValue>[a-zA-Z0-9.+-]+)/"]
            }]}));
        }
        "tfvarsVersions" => {
            return Some(json!({"customManagers":[{
                "customType":"regex","managerFilePatterns":["**/*.tfvars"],
                "matchStrings":[format!(r#"{HINT}{OPTIONS}{LINE}[a-zA-Z0-9_]+_version[ \t]*=[ \t]*"{VERSION}""#)]
            }]}));
        }
        _ => return None,
    };
    let package = if alias {
        r"(?: (?:lookupName|packageName)=(?<packageName>\S+))?"
    } else {
        r"(?: packageName=(?<packageName>\S+))?"
    };
    let prefix = format!("{HINT}{package}{OPTIONS}");
    let start = match binding {
        "make" => format!(r"{LINE}{VARIABLE}[ \t]*(?::{{1,2}}|\?)?=[ \t]*"),
        "docker" => format!(r"\n(?:ARG|ENV)[ \t]+{VARIABLE}[ =]"),
        "bitbucket" => format!(r"{LINE}-[ \t]+export[ \t]+{VARIABLE}[ =:][ \t]?"),
        _ => format!(r"{LINE}{VARIABLE}[ \t]*:[ \t]*"),
    };
    Some(json!({"customManagers":[{
        "customType":"regex","managerFilePatterns":files,
        "matchStrings":quoted(&format!("{prefix}{start}"))
    }]}))
}
