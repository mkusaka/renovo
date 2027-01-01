//! Finite attested graph transition shared by central and ordinary projects.
use super::{Kind, Records, Row, constraint_matches, validate};
use crate::lockfile::nuget::Project;
use std::collections::{BTreeMap, BTreeSet};
const BAD: &str = "invalid finite attested NuGet graph";
pub(in crate::lockfile::nuget) type PackageKey = (String, String);
type Metadata = (String, BTreeMap<String, String>);
pub(in crate::lockfile::nuget) type Catalog = BTreeMap<PackageKey, Metadata>;

fn resolve_edge(
    model: &Project,
    catalog: &Catalog,
    name: &str,
    range: &str,
) -> Result<PackageKey, &'static str> {
    if let Some(direct) = model.packages.get(&name.to_ascii_lowercase()) {
        if direct.name != name || !constraint_matches(range, &direct.version)? {
            return Err(BAD);
        }
        return Ok((direct.name.clone(), direct.version.clone()));
    }
    let mut result = None;
    for key in catalog.keys().filter(|key| key.0 == name) {
        if constraint_matches(range, &key.1)? && result.replace(key.clone()).is_some() {
            return Err(BAD);
        }
    }
    result.ok_or(BAD)
}
pub(in crate::lockfile::nuget) fn target_rows(
    model: &Project,
    catalog: &Catalog,
    used: &mut BTreeSet<PackageKey>,
) -> Result<Records, &'static str> {
    let mut rows = Records::new();
    let mut pending: Vec<_> = model
        .packages
        .values()
        .map(|p| (p.name.clone(), p.version.clone()))
        .collect();
    while let Some(key) = pending.pop() {
        let folded = key.0.to_ascii_lowercase();
        if let Some((name, row)) = rows.get(&folded) {
            if name != &key.0 || row.resolved != key.1 {
                return Err(BAD);
            }
            continue;
        }
        let (hash, edges) = catalog.get(&key).ok_or(BAD)?;
        for (name, range) in edges {
            pending.push(resolve_edge(model, catalog, name, range)?);
        }
        let direct = model.packages.contains_key(&folded);
        let row = Row {
            kind: if direct {
                Kind::Direct
            } else {
                Kind::Transitive
            },
            requested: direct.then(|| format!("[{}, )", key.1)),
            resolved: key.1.clone(),
            content_hash: hash.clone(),
            dependencies: edges.clone(),
        };
        rows.insert(folded, (key.0.clone(), row));
        used.insert(key);
    }
    validate(model, &rows)?;
    Ok(rows)
}
