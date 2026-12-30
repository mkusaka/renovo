//! Offline, diagnostic workspace membership. Never infer authorization or access
//! the filesystem from repository-provided roots, selectors or package metadata.
mod locks;
use globset::{GlobBuilder, GlobMatcher};
pub use locks::{Blocker, SharedLock, discover_for_plan, ensure_independent};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Graph {
    pub workspaces: Vec<Workspace>,
    pub warnings: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Workspace {
    pub manager: &'static str,
    pub root: String,
    pub manifest: String,
    pub lockfile: String,
    /// Child manifests only. The declaring manifest is recorded separately.
    pub members: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_lock: Option<SharedLock>,
}

#[derive(Deserialize)]
struct Npm {
    #[serde(default, deserialize_with = "member_list")]
    workspaces: Option<NpmMembers>,
}

fn member_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<NpmMembers>, D::Error> {
    NpmMembers::deserialize(d).map(Some)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NpmMembers {
    List(Vec<String>),
    Object { packages: Vec<String> },
}

#[derive(Default)]
struct Declaration {
    members: Vec<String>,
    exclude: Vec<String>,
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(dir, _)| dir)
}

fn at(root: &str, name: &str) -> String {
    if root == "." {
        name.into()
    } else {
        format!("{root}/{name}")
    }
}

fn cargo_list(value: Option<&toml_edit::Item>) -> Result<Vec<String>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .ok_or("invalid Cargo workspace list")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(String::from)
                .ok_or_else(|| "invalid Cargo workspace member".into())
        })
        .collect()
}

// An explicit Cargo package.workspace may name an ancestor, never a location
// outside the supplied snapshot. Check it against the owner's declaration below.
fn cargo_parent(file: &str, reference: &str) -> Result<String, String> {
    let mut dir = directory(file);
    for part in reference.split('/') {
        match part {
            "." => (),
            ".." if dir != "." => dir = directory(dir),
            _ => return Err("invalid Cargo workspace reference".into()),
        }
    }
    Ok(at(dir, "Cargo.toml"))
}

fn inherits(table: &dyn toml_edit::TableLike) -> bool {
    table.iter().any(|(_, value)| {
        value.as_table_like().is_some_and(|fields| {
            fields.get("workspace").and_then(toml_edit::Item::as_bool) == Some(true)
        })
    })
}

fn inherits_from_workspace(table: &dyn toml_edit::TableLike) -> bool {
    [
        "package",
        "dependencies",
        "dev-dependencies",
        "build-dependencies",
    ]
    .iter()
    .any(|section| {
        table
            .get(section)
            .and_then(toml_edit::Item::as_table_like)
            .is_some_and(inherits)
    }) || table
        .get("lints")
        .and_then(|l| l.get("workspace"))
        .and_then(toml_edit::Item::as_bool)
        == Some(true)
}

// Keep unexpanded declarations on their original path. npm can cancel
// entire negated globs when a later positive pattern matches one arm.
// Only literal exclusions are unambiguous in a brace declaration.
fn npm_members(members: Vec<String>) -> Result<Vec<String>, String> {
    if !members.iter().any(|p| p.contains(['{', '}'])) {
        return Ok(members);
    }
    let mut expanded = Vec::new();
    let mut excluded = false;
    for member in members {
        excluded |= member.starts_with('!');
        let path = member.strip_prefix('!').unwrap_or(&member);
        if member.len() > 512
            || member.starts_with('!') && member.ends_with('/')
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-@/{},".contains(&b))
        {
            return Err("unsupported npm workspace alternative".into());
        }
        if let Some((before, tail)) = member.split_once('{') {
            let (arms, after) = tail.split_once('}').ok_or("missing closing brace")?;
            if excluded
                || !(before.is_empty() || before.ends_with('/'))
                || !(after.is_empty() || after.starts_with('/'))
                || !(2..=16).contains(&arms.split(',').count())
            {
                return Err("invalid npm workspace alternatives".into());
            }
            for arm in arms.split(',') {
                if !(1..=128).contains(&arm.len())
                    || !arm
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-@".contains(&b))
                    || !crate::git::valid_path(arm)
                {
                    return Err("invalid npm workspace alternative".into());
                }
                expanded.push(format!("{before}{arm}{after}"));
            }
        } else {
            expanded.push(member);
        }
        if expanded.len() > 4096 {
            return Err("workspace declaration limit exceeded".into());
        }
    }
    Ok(expanded)
}

fn declaration(
    file: &str,
    source: &str,
    references: &mut BTreeMap<String, Option<String>>,
) -> Result<Option<Declaration>, String> {
    if file.ends_with("package.json") {
        let manifest: Npm =
            serde_json::from_str(source).map_err(|_| "invalid npm workspace declaration")?;
        let Some(value) = manifest.workspaces else {
            return Ok(None);
        };
        let packages = match value {
            NpmMembers::Object { packages } | NpmMembers::List(packages) => packages,
        };
        return Ok(Some(Declaration {
            members: npm_members(packages)?,
            ..Declaration::default()
        }));
    }
    let manifest =
        toml_edit::ImDocument::parse(source).map_err(|_| "invalid Cargo workspace declaration")?;
    let table = manifest.as_table();
    if let Some(value) = table.get("package").and_then(|p| p.get("workspace")) {
        let parent = cargo_parent(
            file,
            value.as_str().ok_or("invalid Cargo workspace reference")?,
        )?;
        if table.contains_key("workspace") || parent == file {
            return Err("conflicting Cargo workspace roots".into());
        }
        references.insert(file.into(), Some(parent));
    } else if !table.contains_key("workspace")
        && (inherits_from_workspace(table)
            || table
                .get("target")
                .and_then(toml_edit::Item::as_table_like)
                .is_some_and(|targets| {
                    targets.iter().any(|(_, target)| {
                        target.as_table_like().is_some_and(inherits_from_workspace)
                    })
                }))
    {
        references.insert(file.into(), None);
    }
    let Some(workspace) = table.get("workspace") else {
        return Ok(None);
    };
    let workspace = workspace.as_table_like().ok_or("invalid Cargo workspace")?;
    Ok(Some(Declaration {
        members: cargo_list(workspace.get("members"))?,
        exclude: cargo_list(workspace.get("exclude"))?,
    }))
}

struct Selector {
    root: bool,
    include: bool,
    pattern: GlobMatcher,
}

impl Selector {
    fn parse(raw: &str, include: bool) -> Result<Self, String> {
        let raw = raw.strip_prefix("./").unwrap_or(raw);
        let path = raw.strip_suffix('/').unwrap_or(raw);
        if path.len() > 512
            || (path != "." && !crate::git::valid_path(path))
            || path.contains(['{', '}', '[', ']'])
            || path.starts_with('!')
        {
            return Err("invalid workspace pattern".into());
        }
        let pattern = GlobBuilder::new(path)
            .literal_separator(true)
            .build()
            .map_err(|_| "invalid workspace pattern")?
            .compile_matcher();
        Ok(Self {
            root: path == ".",
            include,
            pattern,
        })
    }
}

// Only selected members need an identity. Keep ordinary unescaped names
// borrowed and avoid retaining package metadata for independent manifests.
fn npm_identity<'a>(source: &'a str, dir: &'a str) -> Result<Cow<'a, str>, String> {
    #[derive(Deserialize)]
    struct Identity<'a> {
        #[serde(default, borrow)]
        name: Cow<'a, str>,
    }

    let Identity { name } =
        serde_json::from_str(source).map_err(|_| "invalid npm workspace identity")?;
    if !name.is_empty() {
        return Ok(name);
    }
    // @npmcli/name-from-folder keeps an immediate scope directory.
    let mut parts = dir.rsplit('/');
    let leaf = parts.next().ok_or("invalid npm member directory")?;
    if let Some(scope) = parts.next()
        && scope.starts_with('@')
    {
        return Ok(Cow::Owned(format!("{scope}/{leaf}")));
    }
    Ok(Cow::Borrowed(leaf))
}

/// Resolve explicit npm and Cargo workspace patterns over manifest paths only.
/// A partial capture can prove observed membership but cannot establish that all
/// members are present. Claims by more than one root are always rejected.
pub fn discover(files: &BTreeMap<String, String>) -> Result<Graph, String> {
    let mut declarations = BTreeMap::new();
    let mut references = BTreeMap::new();
    let mut manifests = Vec::new();
    let mut patterns = 0usize;
    for (file, source) in files {
        let basename = file.rsplit('/').next().unwrap_or_default();
        if !matches!(basename, "package.json" | "Cargo.toml") {
            continue;
        }
        if !crate::git::valid_path(file) || file.len() > 4096 || manifests.len() >= 16384 {
            return Err("invalid or excessive workspace manifests".into());
        }
        manifests.push((file.as_str(), basename));
        if let Some(spec) = declaration(file, source, &mut references)? {
            patterns += spec.members.len() + spec.exclude.len();
            if patterns > 4096 || declarations.len() >= 256 {
                return Err("workspace declaration limit exceeded".into());
            }
            declarations.insert(file.as_str(), spec);
        }
    }
    if patterns * manifests.len() > 4_000_000 {
        return Err("workspace matching budget exceeded".into());
    }
    let mut graph = Graph::default();
    let mut owners = BTreeMap::new();
    let mut warnings = BTreeSet::new();
    for (&file, spec) in &declarations {
        let root = directory(file);
        let npm = file.ends_with("package.json");
        let (manager, lock) = if npm {
            ("npm", "package-lock.json")
        } else {
            ("cargo", "Cargo.lock")
        };
        let mut selectors = Vec::new();
        for raw in &spec.members {
            let negated = npm && raw.starts_with('!');
            selectors.push(Selector::parse(
                if negated { &raw[1..] } else { raw },
                !negated,
            )?);
        }
        for raw in &spec.exclude {
            selectors.push(Selector::parse(raw, false)?);
        }
        let mut matched = vec![false; selectors.len()];
        let mut members = Vec::new();
        let mut names = BTreeSet::new();
        for &(candidate, basename) in &manifests {
            if npm != (basename == "package.json") {
                continue;
            }
            let dir = directory(candidate);
            let relative = if candidate == file {
                "."
            } else if root == "." {
                dir
            } else if let Some(rest) = dir.strip_prefix(root).and_then(|p| p.strip_prefix('/')) {
                rest
            } else {
                continue;
            };
            if relative.split('/').any(|s| s == "node_modules") {
                continue;
            }
            let mut include = false;
            for (selector, seen) in selectors.iter().zip(&mut matched) {
                if selector.pattern.is_match(relative) {
                    if candidate == file && !selector.root {
                        continue;
                    }
                    *seen = true;
                    include = selector.include;
                }
            }
            if include && candidate != file {
                if declarations.contains_key(candidate) || owners.insert(candidate, file).is_some()
                {
                    return Err("ambiguous workspace membership".into());
                }
                if npm && !names.insert(npm_identity(&files[candidate], dir)?) {
                    return Err("duplicate npm workspace identity".into());
                }
                members.push(candidate.to_owned());
            }
        }
        if selectors.iter().zip(matched).any(|(s, m)| s.include && !m) {
            warnings.insert(format!("{file}: unmatched workspace member pattern"));
        }
        graph.workspaces.push(Workspace {
            manager,
            root: root.into(),
            manifest: file.into(),
            lockfile: at(root, lock),
            members,
            shared_lock: None,
        });
    }
    for (file, parent) in references {
        if let Some(owner) = owners.get(file.as_str()) {
            if parent.is_some_and(|path| *owner != path) {
                return Err("inconsistent Cargo workspace reference".into());
            }
        } else {
            warnings.insert(format!("{file}: unresolved Cargo workspace reference"));
        }
    }
    graph.warnings = warnings.into_iter().collect();
    Ok(graph)
}
