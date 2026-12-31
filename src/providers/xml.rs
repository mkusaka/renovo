use super::{Hit, hit};
use roxmltree::{Document, Node};
use semver::Version;
use std::ops::Range;

fn literal(node: Node<'_, '_>, content: &str) -> Option<Range<usize>> {
    let text = node.first_child()?;
    if !text.is_text() || text.next_sibling().is_some() {
        return None;
    }
    let span = text.range();
    let raw = content.get(span.clone())?;
    let start = span.start + raw.len() - raw.trim_start().len();
    let end = start + raw.trim().len();
    if raw.trim().is_empty() {
        return None;
    }
    Some(start..end)
}

fn child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    let mut children = node
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == tag);
    let first = children.next()?;
    children.next().is_none().then_some(first)
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(super) fn nuget_file(name: &str) -> bool {
    matches!(
        name,
        "packages.config"
            | "Directory.Packages.props"
            | "Directory.Build.props"
            | "Directory.Build.targets"
    ) || [".csproj", ".fsproj", ".vbproj"]
        .iter()
        .any(|ext| name.ends_with(ext))
}

// Do not guess an effective MSBuild value when several declarations
// compete. Even a dynamic override can shadow an apparently literal version.
fn nuget_version(node: Node<'_, '_>, content: &str) -> Result<Option<Range<usize>>, String> {
    let mut attributes = node
        .attributes()
        .filter(|attr| matches!(attr.name(), "Version" | "version" | "VersionOverride"));
    let mut children = node.children().filter(|child| {
        child.is_element() && matches!(child.tag_name().name(), "Version" | "VersionOverride")
    });
    let attribute = attributes.next();
    let child = children.next();
    if attributes.next().is_some()
        || children.next().is_some()
        || (attribute.is_some() && child.is_some())
    {
        return Err("conflicting NuGet versions".into());
    }
    if let Some(attr) = attribute {
        if attr.namespace().is_some() {
            return Ok(None);
        }
        let span = attr.range_value();
        let raw = &content[span.clone()];
        let start = span.start + raw.len() - raw.trim_start().len();
        return Ok(Some(start..start + raw.trim().len()));
    }
    Ok(child.and_then(|value| literal(value, content)))
}

fn nuget(file: &str, content: &str, root: Node<'_, '_>) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let is_packages = root.tag_name().name() == "packages" && file.ends_with("packages.config");
    if !is_packages && root.tag_name().name() != "Project" {
        return Ok(hits);
    }
    for node in root.descendants().filter(Node::is_element) {
        let (name, version) = match node.tag_name().name() {
            "PackageVersion"
            | "PackageReference"
            | "GlobalPackageReference"
            | "DotNetCliToolReference"
                if !is_packages
                    && node
                        .parent_element()
                        .is_some_and(|p| p.tag_name().name() == "ItemGroup") =>
            {
                if node.has_attribute("Update") && node.has_attribute("Include") {
                    continue;
                }
                let Some(name) = node
                    .attribute("Include")
                    .or_else(|| node.attribute("Update"))
                else {
                    continue;
                };
                let Some(span) = nuget_version(node, content)? else {
                    continue;
                };
                (name, span)
            }
            "package" if is_packages && node.parent_element() == Some(root) => {
                let (Some(name), Some(v)) = (node.attribute("id"), node.attribute_node("version"))
                else {
                    continue;
                };
                (name, v.range_value())
            }
            _ => continue,
        };
        if safe_id(name) && Version::parse(&content[version.clone()]).is_ok() {
            hits.push(hit(file, content, ("nuget", "nuget"), name, version));
        }
    }
    Ok(hits)
}

fn walk_maven(
    content: &str,
    root: Node<'_, '_>,
    mut visit: impl FnMut(Node<'_, '_>, String, Range<usize>),
) {
    if root.tag_name().name() != "project" {
        return;
    }
    for node in root.descendants().filter(Node::is_element) {
        let Some(parent) = node.parent_element() else {
            continue;
        };
        if !matches!(
            (node.tag_name().name(), parent.tag_name().name()),
            ("dependency", "dependencies")
                | ("plugin", "plugins")
                | ("parent", "project")
                | ("extension", "extensions")
        ) {
            continue;
        }
        if node
            .ancestors()
            .any(|n| n.is_element() && n.tag_name().name() == "configuration")
        {
            continue;
        }
        let value = |tag| child(node, tag).and_then(|n| literal(n, content));
        let (Some(group), Some(artifact), Some(version)) =
            (value("groupId"), value("artifactId"), value("version"))
        else {
            continue;
        };
        let group = &content[group];
        let artifact = &content[artifact];
        if safe_id(group)
            && safe_id(artifact)
            && (Version::parse(&content[version.clone()]).is_ok()
                || super::numeric_pin(&content[version.clone()]).is_some())
        {
            visit(node, format!("{group}:{artifact}"), version);
        }
    }
}

fn maven_role(content: &str, node: Node<'_, '_>) -> Option<&'static str> {
    match node.tag_name().name() {
        "plugin" | "extension" => return Some("build"),
        "dependency" => {}
        _ => return None,
    }
    if node
        .ancestors()
        .any(|n| n.is_element() && matches!(n.tag_name().name(), "build" | "reporting"))
    {
        return Some("build");
    }
    let field = |tag: &str, default| {
        if node
            .children()
            .any(|n| n.is_element() && n.tag_name().name() == tag)
        {
            Some(&content[literal(child(node, tag)?, content)?])
        } else {
            Some(default)
        }
    };
    match field("optional", "false")? {
        "true" => return Some("optional"),
        "false" => {}
        _ => return None,
    }
    let scope = field("scope", "compile")?;
    ["compile", "runtime", "test", "provided", "system", "import"]
        .into_iter()
        .find(|role| *role == scope)
}

fn document(content: &str) -> Result<Document<'_>, String> {
    Document::parse_with_options(
        content,
        roxmltree::ParsingOptions {
            nodes_limit: 250_000,
            ..Default::default()
        },
    )
    .map_err(|_| "invalid XML manifest".into())
}

pub(super) fn declarations<'a>(
    file: &str,
    content: &'a str,
) -> Result<Vec<super::declaration_index::Occurrence<'a>>, String> {
    let doc = document(content)?;
    let root = doc.root_element();
    let mut items = Vec::new();
    let mut push = |source, name, span: Range<usize>, kind| {
        items.push(super::declaration_index::Occurrence {
            source,
            name,
            current: &content[span],
            kind,
            alias: None,
            promoted: false,
        });
    };
    if file.rsplit('/').next() == Some("pom.xml") {
        walk_maven(content, root, |node, name, span| {
            push("maven", name, span, maven_role(content, node))
        });
    } else {
        for found in nuget(file, content, root)? {
            push("nuget", found.dep.name, found.span, Some("nuget"));
        }
    }
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}

pub(super) fn parse(file: &str, content: &str, is_maven: bool) -> Result<Vec<Hit>, String> {
    let doc = document(content)?;
    let root = doc.root_element();
    if file.rsplit('/').next() == Some("ivy.xml") {
        Ok(ivy(file, content, root))
    } else if is_maven {
        let mut hits = Vec::new();
        walk_maven(content, root, |_, name, span| {
            hits.push(hit(file, content, ("maven", "maven"), &name, span))
        });
        Ok(hits)
    } else {
        nuget(file, content, root)
    }
}

fn ivy(file: &str, content: &str, root: Node<'_, '_>) -> Vec<Hit> {
    let mut hits = Vec::new();
    if root.tag_name().name() != "ivy-module" {
        return hits;
    }
    for dep in root
        .children()
        .filter(|n| n.has_tag_name("dependencies"))
        .flat_map(|node| node.children())
        .filter(|n| n.has_tag_name("dependency"))
    {
        if let (Some(org), Some(name), Some(version)) = (
            dep.attribute("org"),
            dep.attribute("name"),
            dep.attribute_node("rev"),
        ) && safe_id(org)
            && safe_id(name)
            && !dep.has_attribute("revConstraint")
            && Version::parse(&content[version.range_value()]).is_ok()
        {
            hits.push(hit(
                file,
                content,
                ("ant", "maven"),
                &format!("{org}:{name}"),
                version.range_value(),
            ));
        }
    }
    hits
}
