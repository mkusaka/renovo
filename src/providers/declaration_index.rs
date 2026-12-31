//! Lazy source-backed declarations outside the npm range policy.
use crate::Dependency;
use std::collections::{BTreeMap, btree_map::Entry};

pub(crate) fn supports(dep: &Dependency) -> bool {
    matches!(
        dep.manager.as_str(),
        "pep621"
            | "poetry"
            | "pipenv"
            | "cargo"
            | "github-actions"
            | "gitlabci-include"
            | "pre-commit"
            | "mise"
            | "composer"
            | "deno"
            | "gomod"
            | "dockerfile"
            | "terraform"
            | "nuget"
            | "maven"
            | "elm"
    )
}

#[derive(Default)]
pub(crate) struct Index<'a>(BTreeMap<&'a str, Vec<Occurrence<'a>>>);

pub(super) struct Occurrence<'a> {
    pub(super) source: &'static str,
    pub(super) name: String,
    pub(super) current: &'a str,
    pub(super) kind: Option<&'a str>,
    pub(super) alias: Option<String>,
    pub(super) promoted: bool,
}

impl Occurrence<'_> {
    pub(super) fn key(&self) -> (&str, &str, &str) {
        (self.source, &self.name, self.current)
    }
}

impl<'a> Index<'a> {
    fn indexed(&self, dep: &Dependency) -> Option<&Occurrence<'_>> {
        let items = self.0.get(dep.file.as_str())?;
        let key = (
            dep.datasource.as_str(),
            dep.name.as_str(),
            dep.current.as_str(),
        );
        let position = items.binary_search_by(|item| item.key().cmp(&key)).ok()?;
        items.get(position)
    }

    pub(crate) fn alias(&self, dep: &Dependency) -> Option<&str> {
        self.indexed(dep)?.alias.as_deref()
    }

    pub(crate) fn promoted(&self, dep: &Dependency) -> bool {
        self.indexed(dep).is_some_and(|item| item.promoted)
    }

    pub(crate) fn lookup(
        &mut self,
        dep: &'a Dependency,
        files: Option<&'a BTreeMap<String, String>>,
    ) -> Result<&'a str, String> {
        let name = dep.file.rsplit('/').next();
        let supported = match (dep.manager.as_str(), dep.datasource.as_str()) {
            ("pep621" | "poetry", "pypi") => name == Some("pyproject.toml"),
            ("pipenv", "pypi") => name == Some("Pipfile"),
            ("maven", "maven") => name == Some("pom.xml"),
            ("elm", "elm-package" | "github-tags") => name == Some("elm.json"),
            ("nuget", "nuget") => {
                name.is_some_and(|n| n != "packages.config" && super::xml::nuget_file(n))
            }
            ("gomod", "go" | "golang-version") => name == Some("go.mod"),
            ("terraform", "terraform-module" | "terraform-provider") => {
                name.is_some_and(|n| n.ends_with(".tf") || n.ends_with(".tofu"))
            }
            ("terraform", "github-releases") => {
                dep.name == "hashicorp/terraform" && name.is_some_and(|n| n.ends_with(".tf"))
            }
            ("dockerfile", "docker") => name.is_some_and(super::dockerfile::matches),
            ("cargo", "crate") => name == Some("Cargo.toml"),
            ("mise", "node-version") => {
                dep.name == "node" && matches!(name, Some("mise.toml" | ".mise.toml"))
            }
            ("pre-commit", "github-tags" | "gitlab-tags") => {
                matches!(
                    name,
                    Some(".pre-commit-config.yml" | ".pre-commit-config.yaml")
                )
            }
            ("gitlabci-include", "gitlab-tags") => {
                matches!(name, Some(".gitlab-ci.yml" | ".gitlab-ci.yaml"))
            }
            ("composer", "packagist") => name == Some("composer.json"),
            ("deno", "npm" | "jsr") => name == Some("deno.json"),
            ("github-actions", _) => {
                super::workflow(&dep.file) || super::actions_manifest::matches(&dep.file)
            }
            _ => false,
        };
        if !supported {
            return Err("unsupported declaration scope".into());
        }
        let index = match self.0.entry(&dep.file) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => {
                let content = files
                    .and_then(|all| all.get(&dep.file))
                    .ok_or("dependency type requires the original file")?;
                slot.insert(match dep.manager.as_str() {
                    "github-actions" => super::actions_types::scan(&dep.file, content)?,
                    "pipenv" | "pep621" | "poetry" => {
                        super::catalog::python_declarations(dep, content)?
                    }
                    "nuget" | "maven" => super::xml::declarations(&dep.file, content)?,
                    "elm" => super::elm::declarations(&dep.file, content)?,
                    "terraform" => terraform(&dep.file, content)?,
                    "gitlabci-include" => repository_refs(
                        content,
                        super::text::dependencies(&dep.file, content, "gitlab")?,
                    )?,
                    "mise" => {
                        let items = super::runtime::tools(&dep.file, content, "mise")?;
                        items
                            .into_iter()
                            .filter(|item| {
                                item.dep.datasource == "node-version" && item.dep.name == "node"
                            })
                            .map(|item| Occurrence {
                                source: "node-version",
                                name: item.dep.name,
                                current: &content[item.span],
                                kind: Some("tools"),
                                alias: None,
                                promoted: false,
                            })
                            .collect()
                    }
                    "pre-commit" => {
                        repository_refs(content, super::text::precommit(&dep.file, content))?
                    }
                    "dockerfile" => super::dockerfile::types::scan(content)?,
                    "cargo" => cargo(content)?,
                    "gomod" => go(content)?,
                    "composer" | "deno" => json(dep, content)?,
                    _ => return Err("unsupported declaration scope".into()),
                })
            }
        };
        let key = (
            dep.datasource.as_str(),
            dep.name.as_str(),
            dep.current.as_str(),
        );
        let start = index.partition_point(|item| item.key() < key);
        let mut matches = index[start..].iter().take_while(|item| item.key() == key);
        let first = matches
            .next()
            .ok_or("dependency type unavailable for this declaration")?;
        if matches.any(|item| dep.manager != "github-actions" || item.kind != first.kind) {
            return Err("ambiguous dependency type".into());
        }
        first
            .kind
            .ok_or_else(|| "unsupported declaration type".into())
    }
}

fn repository_refs(content: &str, hits: Vec<super::Hit>) -> Result<Vec<Occurrence<'_>>, String> {
    let mut items = Vec::with_capacity(hits.len());
    for hit in hits {
        let source = match hit.dep.datasource.as_str() {
            "github-tags" => "github-tags",
            "gitlab-tags" => "gitlab-tags",
            _ => return Err("unsupported repository datasource".into()),
        };
        items.push(Occurrence {
            source,
            name: hit.dep.name,
            current: &content[hit.span],
            kind: Some("repository"),
            alias: None,
            promoted: false,
        });
    }
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}

fn cargo(content: &str) -> Result<Vec<Occurrence<'_>>, String> {
    let mut items = Vec::new();
    super::walk_cargo(content, |name, alias, kind, span| {
        items.push(Occurrence {
            source: "crate",
            name: name.into(),
            current: &content[span],
            kind,
            alias: alias.map(str::to_owned),
            promoted: false,
        });
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}

// Read only location-changing fields. The literal scanner below retains the
// original spans and rejects duplicate or malformed declaration sections.
#[derive(serde::Deserialize)]
struct Locations {
    repositories: Option<serde::de::IgnoredAny>,
    #[serde(rename = "importMap")]
    import_map: Option<serde::de::IgnoredAny>,
    scopes: Option<serde::de::IgnoredAny>,
}

fn json<'a>(dep: &Dependency, content: &'a str) -> Result<Vec<Occurrence<'a>>, String> {
    let locations: Locations =
        serde_json::from_str(content).map_err(|_| "invalid JSON declaration context")?;
    let (provider, sections): (_, &[&'static str]) = match dep.manager.as_str() {
        "composer" if locations.repositories.is_none() => {
            (("composer", "packagist"), &["require", "require-dev"])
        }
        "deno" if locations.import_map.is_none() && locations.scopes.is_none() => {
            (("deno", "npm"), &["imports"])
        }
        _ => return Err("unsupported JSON declaration context".into()),
    };
    let mut items = Vec::new();
    super::scan_json(&dep.file, content, provider, sections, |hit, kind, _| {
        let source = match hit.dep.datasource.as_str() {
            "npm" => "npm",
            "jsr" => "jsr",
            "packagist" => "packagist",
            _ => return Err("unsupported JSON declaration datasource".into()),
        };
        items.push(Occurrence {
            source,
            name: hit.dep.name,
            current: &content[hit.span],
            kind: Some(kind),
            alias: None,
            promoted: false,
        });
        Ok(())
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}

fn go(content: &str) -> Result<Vec<Occurrence<'_>>, String> {
    let mut items = Vec::new();
    super::text::walk_go(content, |source, name, kind, span| {
        items.push(Occurrence {
            source,
            name: name.into(),
            kind,
            current: &content[span],
            alias: None,
            promoted: false,
        });
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    super::go_tools::apply(content, &mut items)?;
    Ok(items)
}

fn terraform<'a>(file: &str, content: &'a str) -> Result<Vec<Occurrence<'a>>, String> {
    let mut items = Vec::new();
    let mut keys = std::collections::BTreeSet::new();
    super::text::walk_terraform(file, content, |source, name, local, span| {
        let (kind, alias) = match (source, local) {
            ("terraform-module", None) => ("module", None),
            ("github-releases", None) if name == "hashicorp/terraform" => {
                ("required_version", None)
            }
            ("terraform-provider", Some(key)) => {
                let key = key
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .unwrap_or(key);
                if !key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                    || !keys.insert(key)
                {
                    return Err("unsupported Terraform provider key".into());
                }
                ("required_provider", Some(key.to_owned()))
            }
            _ => return Err("unsupported Terraform declaration".into()),
        };
        items.push(Occurrence {
            source,
            name: name.into(),
            current: &content[span],
            kind: Some(kind),
            alias,
            promoted: false,
        });
        Ok(())
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}
