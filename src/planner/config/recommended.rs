//! Offline grouping projection. Message topics are outside the planner contract.
use serde_json::{Value, json};

// Pinned order after omitting the two message-only presets, nodeJs and gradle.
const MEMBERS: &[&str] = &[
    "group:allApollographql",
    "group:apiPlatform",
    "group:boto",
    "group:codemirror",
    "group:flyway",
    "group:fortawesome",
    "group:fusionjs",
    "group:githubArtifactActions",
    "group:glimmer",
    "group:goOpenapi",
    "group:hibernateCore",
    "group:hibernateValidator",
    "group:hibernateOgm",
    "group:hibernateCommons",
    "group:illuminate",
    "group:java",
    "group:jekyllEcosystem",
    "group:jestPlusTSJest",
    "group:jestPlusTypes",
    "group:jwtFramework",
    "group:micrometer",
    "group:phpstan",
    "group:polymer",
    "group:puppeteer",
    "group:react",
    "group:remark",
    "group:resilience4j",
    "group:rubyOnRails",
    "group:rubyOmniauth",
    "group:socketio",
    "group:springAmqp",
    "group:springAndroid",
    "group:springBatch",
    "group:springBoot",
    "group:springCloud",
    "group:springCore",
    "group:springData",
    "group:springHateoas",
    "group:springIntegration",
    "group:springKafka",
    "group:springLdap",
    "group:springMobile",
    "group:springOsgi",
    "group:springRestDocs",
    "group:springRoo",
    "group:springScala",
    "group:springSecurity",
    "group:springSession",
    "group:springShell",
    "group:springSocial",
    "group:springStatemachine",
    "group:springWebflow",
    "group:springWs",
    "group:symfony",
];

pub(super) fn projection() -> Option<Value> {
    let mut rules = Vec::with_capacity(MEMBERS.len() + 1);
    for &name in MEMBERS {
        let mut preset = super::preset(name)?;
        let entries = preset.get_mut("packageRules")?.as_array_mut()?;
        // Older standalone presets use unsuffixed local labels. Preserve
        // those labels while honoring the bundle's explicit slug identities.
        let slug = match name {
            "group:apiPlatform" => Some("api-platform"),
            "group:glimmer" => Some("glimmer"),
            "group:goOpenapi" => Some("go-openapi"),
            "group:illuminate" => Some("illuminate"),
            "group:symfony" => Some("symfony"),
            _ => None,
        };
        for mut rule in entries.drain(..) {
            if let Some(slug) = slug {
                rule["groupSlug"] = json!(slug);
            }
            if name == "group:jestPlusTypes" {
                rule["matchUpdateTypes"] = json!(["digest", "patch", "minor", "major"]);
            }
            rules.push(rule);
        }
    }
    Some(Value::Object(serde_json::Map::from_iter([(
        "packageRules".to_owned(),
        Value::Array(rules),
    )])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Dependency,
        planner::{config::Resolver, plan_with_sources},
    };
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;

    #[test]
    fn pinned_selector_projection_includes_order_and_slugs() -> Result<(), String> {
        let mut resolver = Resolver {
            inventory: None,
            recommended_groups: false,
            catalog: &BTreeMap::new(),
            active: vec![],
            remaining: 128,
            budget: 1024 * 1024,
        };
        let mut rules = projection().ok_or("missing projection")?;
        let resolved = rules["packageRules"]
            .as_array_mut()
            .ok_or("missing rules")?;
        for entry in resolved.iter_mut() {
            *entry = Value::Object(resolver.resolve(entry.take())?);
        }
        assert_eq!(resolved.len(), 55);
        // SHA-256 of canonical JSON from resolveConfigPresets(group:recommended):
        // retain groupName rules, remove description, recursively sort object keys.
        let bytes = serde_json::to_vec(resolved).map_err(|_| "invalid projection")?;
        assert_eq!(
            format!("{:x}", Sha256::digest(bytes)),
            "c643433635fe51c8c0c00c0e10fc5dfadfc5433d02f54f9c1e7de8cf8848a7fe"
        );
        Ok(())
    }

    #[test]
    fn source_and_manager_rules_preserve_precedence() -> Result<(), String> {
        let inputs = [
            (
                "npm",
                "npm",
                "@glimmer/component",
                None,
                "1.1.0",
                "Glimmer.js packages [glimmer]",
            ),
            (
                "npm",
                "npm",
                "remark-parse",
                Some("https://github.com/remarkjs/remark"),
                "1.1.0",
                "remark",
            ),
            (
                "npm",
                "npm",
                "ts-jest",
                Some("https://github.com/kulshekhar/ts-jest"),
                "2.0.0",
                "jest monorepo (major)",
            ),
            (
                "npm",
                "npm",
                "@types/jest",
                None,
                "2.0.0",
                "jest monorepo (major)",
            ),
            (
                "github-actions",
                "github-tags",
                "actions/download-artifact",
                None,
                "2.0.0",
                "GitHub Artifact Actions (major)",
            ),
            (
                "github-actions",
                "github-tags",
                "actions/upload-artifact",
                None,
                "1.1.0",
                "github-tags:actions/upload-artifact",
            ),
            (
                "composer",
                "packagist",
                "symfony/flex",
                None,
                "1.1.0",
                "packagist:symfony/flex",
            ),
            (
                "composer",
                "packagist",
                "symfony/console",
                None,
                "1.1.0",
                "symfony packages [symfony]",
            ),
            ("dockerfile", "docker", "node", None, "1.1.0", "docker:node"),
        ];
        let mut deps = Vec::new();
        let mut releases = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for (manager, datasource, name, source, next, _) in inputs {
            deps.push(Dependency {
                manager: manager.into(),
                datasource: datasource.into(),
                name: name.into(),
                file: "manifest".into(),
                current: "1.0.0".into(),
            });
            let key = format!("{datasource}:{name}");
            releases.insert(key.clone(), vec![next.to_owned()]);
            sources.insert(key, source.map(String::from));
        }
        let config = "{extends:['renovo:recommendedGroups']}";
        let run = |cfg: &str, metadata| {
            plan_with_sources(&[cfg], &BTreeMap::new(), &deps, &releases, None, metadata)
        };
        assert!(run(config, None).is_err());
        let (groups, warnings) = run(config, Some(&sources))?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), inputs.len() - 1);
        for (_, _, name, _, _, expected) in inputs {
            let group = groups
                .iter()
                .find(|g| g.updates.iter().any(|u| u.dep.name == name))
                .ok_or("missing update")?;
            assert_eq!(group.name, expected);
        }
        let after = "{extends:['renovo:recommendedGroups'],packageRules:[{matchPackageNames:['symfony/console'],groupName:'local'}]}";
        assert!(
            run(after, Some(&sources))?
                .0
                .iter()
                .any(|g| g.name == "local")
        );
        Ok(())
    }
}
