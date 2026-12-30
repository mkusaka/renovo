//! Virtual root with bounded directories and inherited registry dependencies.
use super::{Files, Graph, MANIFEST, SECTIONS, declarations, field, parse, valid, version};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{Item, Table};

pub(super) type Roots = BTreeMap<String, (String, BTreeSet<String>)>;

fn edition(value: &str) -> Option<()> {
    matches!(value, "2015" | "2018" | "2021" | "2024").then_some(())
}

fn package_field<'a>(item: &'a Item, defaults: Option<&'a Table>, key: &str) -> Option<&'a str> {
    if let Some(value) = item.as_str() {
        return Some(value);
    }
    let inheritance = item.as_table_like()?;
    if inheritance.len() != 1 || !inheritance.get("workspace")?.as_bool()? {
        return None;
    }
    field(defaults?, key).ok()
}

// Target sections contribute lock edges on every host. Recognize a small
// literal grammar without interpreting cfg expressions or running rustc.
fn target_key(key: &str) -> bool {
    if matches!(key, "cfg(unix)" | "cfg(windows)") {
        return true;
    }
    for prefix in ["cfg(target_os = \"", "cfg(target_arch = \""] {
        if let Some(value) = key.strip_prefix(prefix).and_then(|v| v.strip_suffix("\")")) {
            return valid(value);
        }
    }
    key.len() <= 128 && (3..=5).contains(&key.split('-').count()) && key.split('-').all(valid)
}

// SECTIONS visits normal, dev and build declarations in that order.
// The first declaration owns the lock edge. Windows can
// precede Unix in the document, so consult the complete target table.
fn shares_plain_edge(
    parent: &Table,
    section: &str,
    target: Option<(&str, &Table)>,
    dep: &str,
) -> bool {
    let declaration = |role: &str| parent.get(role).and_then(|deps| deps.get(dep));
    let owner = match (section, target) {
        ("dev-dependencies", None) => declaration("dependencies"),
        // If both exist, the dev declaration already passed the same
        // plain-inheritance check against the normal declaration.
        ("build-dependencies", None) => {
            declaration("dependencies").or_else(|| declaration("dev-dependencies"))
        }
        ("dependencies", Some(("cfg(windows)", targets))) => targets
            .get("cfg(unix)")
            .and_then(Item::as_table)
            .and_then(|fields| fields.get("dependencies"))
            .and_then(|deps| deps.get(dep)),
        _ => None,
    };
    owner.and_then(Item::as_table_like).is_some_and(|fields| {
        fields.len() == 1 && fields.get("workspace").and_then(Item::as_bool) == Some(true)
    })
}

fn inherited(
    parent: &Table,
    shared: &Table,
    target: Option<(&str, &Table)>,
    graph: &mut Graph<'_>,
    edges: &mut BTreeSet<String>,
    used: &mut BTreeSet<String>,
    remaining: &mut usize,
) -> Option<()> {
    if target.is_some() && (parent.is_empty() || parent.iter().any(|(k, _)| !SECTIONS.contains(&k)))
    {
        return None;
    }
    for section in SECTIONS {
        let Some(deps) = parent.get(section) else {
            continue;
        };
        for (dep, spec) in deps.as_table()?.iter() {
            *remaining = remaining.checked_sub(1)?;
            let fields = spec.as_table_like()?;
            // Resolve only the declared local key. A member cannot inherit
            // the registry name in place of the workspace alias.
            let declaration = shared.get(dep)?;
            let package = match declaration.get("package") {
                Some(value) => value.as_str()?,
                None => dep,
            };
            if !fields.get("workspace")?.as_bool()? || !graph.direct.contains_key(package) {
                return None;
            }
            graph.report.target_specific += usize::from(target.is_some());
            // Only a dev declaration paired with a plain normal owner
            // may add features. Validate the list below, just like any
            // other inherited dependency, even when sharing an edge.
            let dev_features = section == "dev-dependencies"
                && fields.len() == 2
                && fields.get("features").is_some()
                && parent
                    .get("build-dependencies")
                    .and_then(|deps| deps.get(dep))
                    .is_none();
            if (fields.len() == 1 || dev_features)
                && shares_plain_edge(parent, section, target, dep)
            {
                graph.binding_required = true;
            } else {
                if !edges.insert(package.to_owned()) {
                    return None;
                }
                used.insert(package.to_owned());
            }
            for (key, value) in fields.iter() {
                match key {
                    "workspace" => continue,
                    "features" => {
                        let items = value.as_array()?;
                        if !(1..=128).contains(&items.len()) {
                            return None;
                        }
                        let mut seen = BTreeSet::new();
                        for feature in items {
                            let name = feature.as_str()?;
                            if !valid(name) || !seen.insert(name) {
                                return None;
                            }
                        }
                    }
                    "default-features" => {
                        // Never infer an effective override across Cargo editions.
                        // Only admit a repetition of a disabled workspace default.
                        if value.as_bool()? || declaration.get(key)?.as_bool()? {
                            return None;
                        }
                    }
                    "optional" if section == "dependencies" => {
                        graph.report.optional += usize::from(value.as_bool()?);
                    }
                    _ => return None,
                }
                graph.binding_required = true;
            }
            graph.report.development += usize::from(section == "dev-dependencies");
        }
    }
    Some(())
}

// Expand only supplied manifests. A repository check below independently
// verifies every tracked directory directly inside a wildcard parent.
fn expand<'a>(
    list: &toml_edit::Array,
    files: &'a Files,
    graph: &mut Graph<'_>,
) -> Option<BTreeSet<&'a str>> {
    if !(1..=64).contains(&list.len()) {
        return None;
    }
    let mut selected = BTreeSet::new();
    for entry in list {
        let pattern = entry.as_str()?;
        if pattern.len() > 256 {
            return None;
        }
        let prefix = pattern.strip_suffix("/*");
        graph.binding_required |= prefix.is_some();
        let before = selected.len();
        for dir in files
            .keys()
            .filter_map(|path| path.strip_suffix("/Cargo.toml"))
        {
            let matches = match prefix {
                Some(parent) => match dir
                    .strip_prefix(parent)
                    .and_then(|rest| rest.strip_prefix('/'))
                {
                    Some(child) if child.contains('/') => return None,
                    Some(_) => true,
                    None => false,
                },
                None => dir == pattern,
            };
            if matches && !selected.insert(dir) {
                return None;
            }
        }
        if selected.len() == before {
            return None;
        }
    }
    (selected.len() + 2 == files.len()).then_some(selected)
}

#[derive(Default)]
pub(crate) struct Inventory {
    pub(crate) prefixes: Vec<String>,
    pub(crate) excluded: BTreeMap<String, bool>,
}

fn directory(dir: &str) -> bool {
    dir.len() <= 256
        && dir
            .split('/')
            .all(|s| valid(s) && s.as_bytes()[0].is_ascii_alphanumeric())
}

fn inventory(ws: &Table) -> Option<Inventory> {
    let list = ws.get("members")?.as_array()?;
    if !(1..=64).contains(&list.len()) {
        return None;
    }
    let mut result = Inventory::default();
    for item in list {
        if let Some(prefix) = item.as_str()?.strip_suffix("/*") {
            if !directory(prefix) {
                return None;
            }
            result.prefixes.push(format!("{prefix}/"));
        }
    }
    if let Some(item) = ws.get("exclude") {
        let exclusions = item.as_array()?;
        if !(1..=64).contains(&exclusions.len()) {
            return None;
        }
        for exclusion in exclusions {
            let dir = exclusion.as_str()?;
            if !directory(dir)
                || !result
                    .prefixes
                    .iter()
                    .any(|p| dir.strip_prefix(p).is_some_and(|tail| !tail.contains('/')))
                || result.excluded.insert(dir.to_owned(), false).is_some()
            {
                return None;
            }
        }
    }
    Some(result)
}

pub(crate) fn wildcard_inventory(files: &Files) -> Option<Inventory> {
    let doc = parse(files.get(MANIFEST)?).ok()?;
    match doc.get("workspace") {
        None => Some(Inventory::default()),
        Some(ws) => inventory(ws.as_table()?),
    }
}

pub(super) fn members(manifest: &Table, files: &Files, graph: &mut Graph<'_>) -> Option<Roots> {
    if manifest.len() != 1 || !(3..=66).contains(&files.len()) {
        return None;
    }
    let ws = manifest.get("workspace")?.as_table()?;
    if ws.iter().any(|(k, _)| {
        !matches!(
            k,
            "resolver" | "members" | "default-members" | "dependencies" | "package" | "exclude"
        )
    }) || !matches!(ws.get("resolver")?.as_str()?, "2" | "3")
    {
        return None;
    }
    let defaults = if let Some(item) = ws.get("package") {
        let fields = item.as_table()?;
        if fields.is_empty() {
            return None;
        }
        for (key, value) in fields.iter() {
            match key {
                "version" => {
                    version(value.as_str()?).ok()?;
                }
                "edition" => edition(value.as_str()?)?,
                _ => return None,
            }
        }
        Some(fields)
    } else {
        None
    };
    declarations(ws, super::Scope::Workspace, graph)?;
    if graph.direct.is_empty() || graph.report.optional > 0 {
        return None;
    }
    let list = ws.get("members")?.as_array()?;
    let shared = ws.get("dependencies")?.as_table()?;
    if shared.iter().any(|(_, item)| item.get("package").is_some()) {
        // Cargo normalizes hyphens in Rust crate identifiers. Keep distinct
        // local keys from collapsing onto a single import name.
        let mut imports = BTreeSet::new();
        for (name, _) in shared.iter() {
            if !imports.insert(name.replace('-', "_")) {
                return None;
            }
        }
    }

    let mut roots = Roots::new();
    let mut paths = BTreeSet::new();
    for dir in inventory(ws)?.excluded.keys() {
        if !paths.insert(dir.to_ascii_lowercase()) {
            return None;
        }
    }
    let members = expand(list, files, graph)?;
    // Cargo defaults select root commands. They never reduce the audited
    // member set or the inputs bound to each independent approval.
    if let Some(item) = ws.get("default-members") {
        let defaults = item.as_array()?;
        if !(1..=members.len()).contains(&defaults.len()) {
            return None;
        }
        let mut seen = BTreeSet::new();
        for value in defaults {
            let dir = value.as_str()?;
            if !members.contains(dir) || !seen.insert(dir) {
                return None;
            }
        }
        graph.binding_required = true;
    }
    let mut used = BTreeSet::new();
    let mut remaining = 65536usize;
    for dir in members {
        if !directory(dir) || !paths.insert(dir.to_ascii_lowercase()) {
            return None;
        }
        let path = format!("{dir}/{MANIFEST}");
        let source = files.get(&path)?;
        if source.len() > 256 * 1024 {
            return None;
        }
        let doc = parse(source).ok()?;
        if doc
            .iter()
            .any(|(k, _)| !matches!(k, "package" | "target") && !SECTIONS.contains(&k))
        {
            return None;
        }
        let package = doc.get("package")?.as_table()?;
        let name = field(package, "name").ok()?;
        let v = package_field(package.get("version")?, defaults, "version")?;
        if let Some(item) = package.get("edition") {
            edition(package_field(item, defaults, "edition")?)?;
        }
        if package.iter().any(|(key, value)| {
            !matches!(key, "version" | "edition") && value.get("workspace").is_some()
        }) {
            return None;
        }
        version(v).ok()?;
        if let Some(owner) = package.get("workspace") {
            // The member is already selected by this virtual root. An
            // explicit owner can only confirm that same root, never add
            // another member or redirect discovery to another manifest.
            if !owner.as_str()?.split('/').eq(dir.split('/').map(|_| "..")) {
                return None;
            }
            graph.binding_required = true;
        }
        if !valid(name) || graph.direct.contains_key(name) || shared.contains_key(name) {
            return None;
        }
        let mut edges = BTreeSet::new();
        inherited(
            doc.as_table(),
            shared,
            None,
            graph,
            &mut edges,
            &mut used,
            &mut remaining,
        )?;
        if let Some(item) = doc.get("target") {
            let targets = item.as_table()?;
            if !(1..=128).contains(&targets.len()) {
                return None;
            }
            for (key, fields) in targets.iter() {
                if !target_key(key) {
                    return None;
                }
                inherited(
                    fields.as_table()?,
                    shared,
                    Some((key, targets)),
                    graph,
                    &mut edges,
                    &mut used,
                    &mut remaining,
                )?;
            }
        }
        if edges.is_empty() {
            // A package-only manifest is still a lock root. Do not
            // silently discard an unrecognized dependency declaration.
            if doc.as_table().len() != 1 {
                return None;
            }
            graph.binding_required = true;
        }
        if roots
            .insert(name.to_owned(), (v.to_owned(), edges))
            .is_some()
        {
            return None;
        }
    }
    if used.len() != graph.direct.len()
        || paths
            .iter()
            .any(|p| p.match_indices('/').any(|(i, _)| paths.contains(&p[..i])))
    {
        return None;
    }
    Some(roots)
}
