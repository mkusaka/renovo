//! Pinned grouping projections for runtime, JVM and server-side ecosystems.
//! Keep selectors explicit. A user-supplied prefix must never create a preset.
use serde_json::{Value, json};

fn spring(component: &str) -> Option<Value> {
    match component {
        "Boot" => {
            return Some(json!({"packageRules":[
                {"matchDepNames":["org.springframework.boot"],"groupName":"spring boot"},
                {"matchPackageNames":["org.springframework.boot:**"],"groupName":"spring boot"}
            ]}));
        }
        "Core" => {
            return Some(json!({"packageRules":[
                {"matchPackageNames":["org.springframework:**"],"groupName":"spring core"}
            ]}));
        }
        "Amqp" | "Android" | "Batch" | "Cloud" | "Data" | "Hateoas" | "Integration" | "Kafka"
        | "Ldap" | "Mobile" | "Osgi" | "RestDocs" | "Roo" | "Scala" | "Security" | "Session"
        | "Shell" | "Social" | "Statemachine" | "Webflow" | "Ws" => (),
        _ => return None,
    }
    let key = component.to_ascii_lowercase();
    Some(json!({"packageRules":[{"groupName":format!("spring {key}"),
        "matchPackageNames":[format!("org.springframework.{key}:**")]}]}))
}

pub(super) fn lookup(id: &str) -> Option<Value> {
    if let Some(component) = id.strip_prefix("spring") {
        return spring(component);
    }
    let rule = match id {
        "allDigest" => json!({
            "groupName":"all digest updates","groupSlug":"all-digest",
            "matchPackageNames":["*"],"matchUpdateTypes":["digest"]
        }),
        "drupal-core" => json!({
            "groupName":"Drupal core","matchPackageNames":["drupal/core","drupal/core-*"]
        }),
        "pulumi" => {
            let rules:Vec<_>=[
                ("npm","@pulumi/**","pulumi-node"),
                ("pypi","pulumi-**","pulumi-python"),
                ("go","github.com/pulumi/**","pulumi-go"),
                ("maven","com.pulumi**","pulumi-java"),
                ("nuget","Pulumi**","pulumi-dotnet"),
            ].into_iter().map(|(source,pattern,slug)|json!({
               "groupName":"Pulumi","groupSlug":slug,"matchDatasources":[source],"matchPackageNames":[pattern]
            })).collect();
            return Some(json!({"packageRules":rules}));
        }
        "nodeJsWithTypes" => {
            return Some(json!({"extends":["group:nodeJs"],"packageRules":[
                {"matchDatasources":["docker","node-version"],"groupName":"Node.js",
                 "matchPackageNames":["/(?:^|/)node$/","!calico/node","!docker.io/calico/node",
                    "!ghcr.io/devcontainers/features/node","!kindest/node","!docker.io/kindest/node"]},
                {"matchDatasources":["npm"],"matchPackageNames":["@types/node"],"groupName":"Node.js"}
            ]}));
        }
        "dotNetCore" => {
            json!({"groupName":".NET Core Docker containers","matchDatasources":["docker"],"matchPackageNames":["mcr.microsoft.com/dotnet/**"]})
        }
        "java" => {
            json!({"groupName":"Java","matchDatasources":["java-version"],"matchPackageNames":["java","java-jdk","java-jre"]})
        }
        "goOpenapi" => {
            json!({"groupName":"go-openapi packages","matchDatasources":["go"],"matchPackageNames":["github.com/go-openapi/**"]})
        }
        "flyway" => {
            json!({"groupName":"flyway","matchPackageNames":["org.flywaydb:*","org.flywaydb.flyway:*"]})
        }
        "hibernateCommons" => {
            json!({"groupName":"hibernate commons","matchPackageNames":["org.hibernate.common:**"]})
        }
        "hibernateCore" => {
            json!({"groupName":"hibernate core","matchPackageNames":["org.hibernate:**"]})
        }
        "hibernateOgm" => {
            json!({"groupName":"hibernate ogm","matchPackageNames":["org.hibernate.ogm:**"]})
        }
        "hibernateValidator" => {
            json!({"groupName":"hibernate validator","matchPackageNames":["org.hibernate.validator:**"]})
        }
        "micrometer" => {
            json!({"groupName":"micrometer","matchPackageNames":["io.micrometer:micrometer-**"]})
        }
        "resilience4j" => {
            json!({"groupName":"resilience4j","matchPackageNames":["io.github.resilience4j:**"]})
        }
        "jekyllEcosystem" => {
            json!({"groupName":"jekyll ecosystem packages","matchSourceUrls":["https://github.com/jekyll/**","https://github.com/github/pages-gem**"]})
        }
        "jestPlusTSJest" => {
            json!({"groupName":"jest monorepo","matchSourceUrls":["https://github.com/kulshekhar/ts-jest"],"matchUpdateTypes":["major"]})
        }
        "illuminate" => {
            json!({"groupName":"illuminate packages","matchPackageNames":["illuminate/**"]})
        }
        "jwtFramework" => {
            json!({"groupName":"JWT Framework packages","matchDatasources":["packagist"],"matchPackageNames":["web-token/**"]})
        }
        "phpstan" => {
            json!({"groupName":"PHPStan packages","matchDatasources":["packagist"],"matchPackageNames":["phpstan/phpstan","//phpstan-/","//larastan/","phpstan/extension-installer"]})
        }
        "apiPlatform" => {
            json!({"groupName":"api-platform packages","matchDatasources":["packagist"],
            "matchPackageNames":["api-platform/*","!api-platform/admin-meta","!api-platform/admin-pack",
                "!api-platform/api-pack","!api-platform/api-platform","!api-platform/parameter-validator",
                "!api-platform/postman-collection-generator","!api-platform/schema-generator"]})
        }
        "symfony" => json!({"groupName":"symfony packages","matchDatasources":["packagist"],
            "matchPackageNames":["symfony/*","!symfony/*contracts","!symfony/*pack","!symfony/flex",
                "!symfony/maker-bundle","!symfony/monolog-bundle","!symfony/panther","!symfony/polyfill*",
                "!symfony/proxy-manager-bridge","!symfony/security-guard","!symfony/stimulus-bundle",
                "!symfony/templating","!symfony/thanks","!symfony/ux*","!symfony/webpack-encore-bundle"]}),
        _ => return None,
    };
    Some(json!({"packageRules":[rule]}))
}

#[cfg(test)]
mod tests {
    use crate::{Dependency, planner::plan_with_sources};
    use std::collections::BTreeMap;

    #[test]
    fn pinned_minor_group_labels_and_exclusions() -> Result<(), String> {
        // Labels observed with the pinned resolveConfigPresets and
        // applyPackageRules functions on synthetic minor candidates.
        let cases = [
            ("node-version", "node", "Node.js"),
            ("node-version", "npm", "unmatched"),
            ("docker", "node", "Node.js"),
            ("docker", "docker.io/library/node", "Node.js"),
            ("docker", "calico/node", "unmatched"),
            ("docker", "docker.io/calico/node", "unmatched"),
            ("docker", "kindest/node", "unmatched"),
            ("docker", "docker.io/kindest/node", "unmatched"),
            ("docker", "ghcr.io/devcontainers/features/node", "unmatched"),
            (
                "docker",
                "mcr.microsoft.com/dotnet/sdk",
                ".NET Core Docker containers",
            ),
            ("npm", "@types/node", "Node.js"),
            ("npm", "node", "unmatched"),
            ("npm", "github.com/go-openapi/loads", "unmatched"),
            ("go", "github.com/go-openapi/loads", "go-openapi packages"),
            ("java-version", "java", "Java"),
            ("java-version", "java-jdk", "Java"),
            ("java-version", "java-jre", "Java"),
            ("maven", "org.springframework.boot", "spring boot"),
            (
                "maven",
                "org.springframework.boot:spring-boot",
                "spring boot",
            ),
            ("maven", "org.springframework:spring-core", "spring core"),
            (
                "maven",
                "org.springframework.security:web",
                "spring security",
            ),
            (
                "maven",
                "org.springframework.restdocs:api",
                "spring restdocs",
            ),
            ("maven", "org.hibernate:orm", "hibernate core"),
            (
                "maven",
                "org.hibernate.validator:foo",
                "hibernate validator",
            ),
            ("maven", "io.micrometer:micrometer-test", "micrometer"),
            ("maven", "org.flywaydb:core", "flyway"),
            ("maven", "io.github.resilience4j:test", "resilience4j"),
            ("packagist", "symfony/console", "symfony packages"),
            ("packagist", "symfony/flex", "unmatched"),
            ("packagist", "symfony/http-contracts", "unmatched"),
            ("packagist", "symfony/ux-map", "unmatched"),
            ("packagist", "api-platform/core", "api-platform packages"),
            ("packagist", "api-platform/api-pack", "unmatched"),
            ("packagist", "phpstan/phpstan", "PHPStan packages"),
            ("packagist", "larastan/larastan", "PHPStan packages"),
            ("packagist", "web-token/jwt", "JWT Framework packages"),
            ("packagist", "illuminate/test", "illuminate packages"),
        ];
        let names = "apiPlatform dotNetCore flyway goOpenapi hibernateCommons hibernateCore hibernateOgm hibernateValidator illuminate java jekyllEcosystem jestPlusTSJest jwtFramework micrometer nodeJsWithTypes phpstan resilience4j springAmqp springAndroid springBatch springBoot springCloud springCore springData springHateoas springIntegration springKafka springLdap springMobile springOsgi springRestDocs springRoo springScala springSecurity springSession springShell springSocial springStatemachine springWebflow springWs symfony";
        let presets = names
            .split_whitespace()
            .map(|s| format!("group:{s}"))
            .collect::<Vec<_>>();
        let cfg = serde_json::json!({"extends":presets,"groupName":"unmatched"}).to_string();
        let mut deps = Vec::new();
        let mut releases = BTreeMap::new();
        let mut expected = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for (datasource, name, label) in cases {
            deps.push(Dependency {
                name: name.into(),
                datasource: datasource.into(),
                current: "1.0.0".into(),
                manager: "custom.regex".into(),
                file: "versions".into(),
            });
            let key = format!("{datasource}:{name}");
            releases.insert(key.clone(), vec!["1.1.0".into()]);
            sources.insert(key.clone(), None);
            expected.insert(key, label);
        }
        let (groups, warnings) = plan_with_sources(
            &[&cfg],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            Some(&sources),
        )?;
        assert!(warnings.is_empty());
        for group in groups {
            for update in group.updates {
                let dep = update.dep;
                let key = format!("{}:{}", dep.datasource, dep.name);
                assert_eq!(expected.remove(&key), Some(group.name.as_str()), "{key}");
            }
        }
        assert!(expected.is_empty());
        assert!(super::lookup("springUnknown").is_none());
        Ok(())
    }
}
