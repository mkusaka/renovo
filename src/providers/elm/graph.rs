//! Verify the actual pinned Elm application artifact consistency contract
//! against a complete, independently supplied immutable package manifest set.
//! This is a read-only proposal, not permission to execute or publish it.
use super::{HOLD, package_name, rows, shape};
use crate::{Dependency, Group, unique_json::Unique};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const LIMIT: usize = 4096;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    name: String,
    version: String,
    endpoint: String,
    sha256: String,
    manifest: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    base: String,
    file: String,
    source: String,
    source_sha256: String,
    group: Group,
    receipts: Vec<Receipt>,
}

#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    group: String,
    source_sha256: String,
    target_sha256: String,
    files: BTreeMap<String, String>,
    old_packages: usize,
    target_packages: usize,
    reviewed_package_documents: usize,
    checked_dependency_edges: usize,
    graph_verified: bool,
    executable: bool,
    full_config_supported: bool,
}

fn digest(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}
fn stable(raw: &str) -> Option<Version> {
    let v = Version::parse(raw).ok()?;
    (v.pre.is_empty()
        && v.build.is_empty()
        && v.to_string() == raw
        && v.major.max(v.minor).max(v.patch) < 1u64 << 53)
        .then_some(v)
}
fn matches(ver: &Version, constraint: &str) -> bool {
    if let Some(pin) = stable(constraint) {
        return *ver == pin;
    }
    let Some((lower, upper)) = constraint.split_once(" <= v < ") else {
        return false;
    };
    let (Some(low), Some(high)) = (stable(lower), stable(upper)) else {
        return false;
    };
    low < high && *ver >= low && *ver < high
}

struct App {
    compiler: Version,
    packages: BTreeMap<String, String>,
}

fn app(file: &str, source: &str) -> Result<App, String> {
    let Unique(root) = serde_json::from_str::<Unique<true>>(source).map_err(|_| HOLD)?;
    if !shape(&root).is_some_and(|shape| shape.application && shape.packages <= LIMIT) {
        return Err(HOLD.into());
    }
    let mut compiler = None;
    let mut packages = BTreeMap::new();
    for row in rows(file, source)? {
        let d = row.item.dep;
        let version = stable(&d.current).ok_or(HOLD)?;
        if row.kind == "elm-version" {
            if compiler.replace(version).is_some() {
                return Err(HOLD.into());
            }
        } else if packages.insert(d.name, d.current).is_some() {
            // The pinned source accepts duplicate identical role values, but
            // our current Group identity cannot distinguish their spans.
            return Err(HOLD.into());
        }
    }
    Ok(App {
        compiler: compiler.ok_or(HOLD)?,
        packages,
    })
}

struct Meta<'a> {
    compiler: String,
    deps: BTreeMap<String, String>,
    receipt: &'a Receipt,
}

fn metadata(receipt: &Receipt) -> Result<Meta<'_>, String> {
    if !package_name(&receipt.name)
        || stable(&receipt.version).is_none()
        || receipt.endpoint
            != format!(
                "https://package.elm-lang.org/packages/{}/{}/elm.json",
                receipt.name, receipt.version
            )
        || receipt.manifest.len() > 256 * 1024
        || digest(&receipt.manifest) != receipt.sha256
    {
        return Err(HOLD.into());
    }
    let Unique(value) =
        serde_json::from_str::<Unique<true>>(&receipt.manifest).map_err(|_| HOLD)?;
    if !shape(&value).is_some_and(|s| !s.application && s.packages <= LIMIT)
        || value.get("name").and_then(serde_json::Value::as_str) != Some(receipt.name.as_str())
        || value.get("version").and_then(serde_json::Value::as_str)
            != Some(receipt.version.as_str())
    {
        return Err(HOLD.into());
    }
    let compiler = value
        .get("elm-version")
        .and_then(serde_json::Value::as_str)
        .ok_or(HOLD)?
        .to_owned();
    let mut deps = BTreeMap::new();
    if let Some(dependencies) = value.get("dependencies") {
        for (name, value) in dependencies.as_object().ok_or(HOLD)? {
            deps.insert(name.clone(), value.as_str().ok_or(HOLD)?.to_owned());
        }
    }
    // The pinned application consistency check ignores a published
    // package's test-dependencies: tests are not runtime dependencies.
    Ok(Meta {
        compiler,
        deps,
        receipt,
    })
}

fn check_graph<'a>(
    app: &App,
    documents: &BTreeMap<&'a str, BTreeMap<&'a str, Meta<'a>>>,
    used: &mut BTreeSet<(&'a str, &'a str)>,
) -> Result<usize, String> {
    let mut edges = 0_usize;
    for (name, version) in &app.packages {
        // Two exact borrowed-key lookups; the receipt's original identity
        // is stored only after all constraints succeed.
        let meta = documents
            .get(name.as_str())
            .and_then(|versions| versions.get(version.as_str()))
            .ok_or(HOLD)?;
        if !matches(&app.compiler, &meta.compiler) {
            return Err(HOLD.into());
        }
        for (dependency, constraint) in &meta.deps {
            let stated = app
                .packages
                .get(dependency)
                .and_then(|v| stable(v))
                .ok_or(HOLD)?;
            if !matches(&stated, constraint) {
                return Err(HOLD.into());
            }
            edges = edges.checked_add(1).ok_or(HOLD)?;
        }
        used.insert((meta.receipt.name.as_str(), meta.receipt.version.as_str()));
    }
    Ok(edges)
}

pub fn review(request: Request) -> Result<Report, String> {
    if !matches!(request.base.len(), 40 | 64)
        || request.base.bytes().all(|b| b == b'0')
        || !request
            .base
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || !crate::git::valid_path(&request.file)
        || request.file.rsplit('/').next() != Some("elm.json")
        || request.source.len() > 1024 * 1024
        || digest(&request.source) != request.source_sha256
        || !(1..=LIMIT).contains(&request.group.updates.len())
        || request.group.name.is_empty()
        || request.group.name.len() > 512
        || request.group.name.chars().any(char::is_control)
        || request.receipts.len() > LIMIT * 2
    {
        return Err(HOLD.into());
    }
    let original = app(&request.file, &request.source)?;
    let observed = rows(&request.file, &request.source)?;
    let mut selected = BTreeMap::<(&str, &str), &crate::Update>::new();
    for update in &request.group.updates {
        let dep = &update.dep;
        if dep.manager != "elm"
            || dep.file != request.file
            || !matches!(dep.datasource.as_str(), "elm-package" | "github-tags")
            || stable(&dep.current)
                .zip(stable(&update.next))
                .is_none_or(|(old, new)| new <= old)
            || selected
                .insert((&dep.datasource, &dep.name), update)
                .is_some()
        {
            return Err(HOLD.into());
        }
    }
    let mut proposed = request.source.clone();
    let mut edits = Vec::new();
    let mut expected = Vec::<(&Dependency, &str, &str)>::new();
    let mut seen = BTreeSet::new();
    for row in &observed {
        let dep = &row.item.dep;
        let key = (dep.datasource.as_str(), dep.name.as_str());
        if !seen.insert(key) {
            return Err(HOLD.into());
        }
        if let Some(update) = selected.remove(&key) {
            if *dep != update.dep {
                return Err(HOLD.into());
            }
            edits.push((row.item.span.clone(), update.next.as_str()));
            expected.push((dep, update.next.as_str(), row.kind));
        } else {
            expected.push((dep, dep.current.as_str(), row.kind));
        }
    }
    if !selected.is_empty() || edits.len() != request.group.updates.len() {
        return Err(HOLD.into());
    }
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, replacement) in edits {
        proposed.replace_range(span, replacement);
    }
    let target_rows = rows(&request.file, &proposed)?;
    if target_rows.len() != expected.len() {
        return Err(HOLD.into());
    }
    for (row, (dep, value, kind)) in target_rows.iter().zip(expected) {
        if row.kind != kind
            || row.item.dep.manager != dep.manager
            || row.item.dep.name != dep.name
            || row.item.dep.datasource != dep.datasource
            || row.item.dep.file != dep.file
            || row.item.dep.current != value
        {
            return Err(HOLD.into());
        }
    }
    let target = app(&request.file, &proposed)?;
    let mut documents = BTreeMap::<&str, BTreeMap<&str, Meta<'_>>>::new();
    let mut wire_bytes = 0_usize;
    for receipt in &request.receipts {
        wire_bytes = wire_bytes.checked_add(receipt.manifest.len()).ok_or(HOLD)?;
        if wire_bytes > 8 * 1024 * 1024
            || documents
                .entry(receipt.name.as_str())
                .or_default()
                .insert(receipt.version.as_str(), metadata(receipt)?)
                .is_some()
        {
            return Err(HOLD.into());
        }
    }
    let mut used = BTreeSet::new();
    let old_edges = check_graph(&original, &documents, &mut used)?;
    let new_edges = check_graph(&target, &documents, &mut used)?;
    if used.len() != request.receipts.len() {
        return Err(HOLD.into());
    }
    Ok(Report {
        schema: 1,
        base: request.base,
        group: request.group.name,
        source_sha256: request.source_sha256,
        target_sha256: digest(&proposed),
        files: BTreeMap::from([(request.file, proposed)]),
        old_packages: original.packages.len(),
        target_packages: target.packages.len(),
        reviewed_package_documents: used.len(),
        checked_dependency_edges: old_edges.checked_add(new_edges).ok_or(HOLD)?,
        graph_verified: true,
        executable: false,
        full_config_supported: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Update;
    fn receipt(name: &str, version: &str, elm: &str, deps: serde_json::Value) -> Receipt {
        let manifest=serde_json::json!({"type":"package","name":name,"version":version,"elm-version":elm,"dependencies":deps,"test-dependencies":{"org/unused":"1.0.0 <= v < 2.0.0"}}).to_string();
        Receipt {
            name: name.into(),
            version: version.into(),
            endpoint: format!("https://package.elm-lang.org/packages/{name}/{version}/elm.json"),
            sha256: digest(&manifest),
            manifest,
        }
    }
    fn req() -> Request {
        let file = "app/elm.json".to_owned();
        let source=r#"{"type":"application","elm-version":"0.19.1","dependencies":{"direct":{"org/widget":"1.0.0"},"indirect":{"org/other":"2.0.0"}}}"#.to_owned();
        let compiler = "0.19.0 <= v < 0.20.0";
        Request {
            base: "1".repeat(40),
            file: file.clone(),
            source_sha256: digest(&source),
            source,
            group: Group {
                name: "reviewed".into(),
                updates: vec![Update {
                    dep: Dependency {
                        file,
                        manager: "elm".into(),
                        datasource: "elm-package".into(),
                        name: "org/widget".into(),
                        current: "1.0.0".into(),
                    },
                    next: "1.1.0".into(),
                }],
            },
            receipts: vec![
                receipt(
                    "org/widget",
                    "1.0.0",
                    compiler,
                    serde_json::json!({"org/other":"2.0.0 <= v < 3.0.0"}),
                ),
                receipt(
                    "org/widget",
                    "1.1.0",
                    compiler,
                    serde_json::json!({"org/other":"2.0.0 <= v < 3.0.0"}),
                ),
                receipt("org/other", "2.0.0", compiler, serde_json::json!({})),
            ],
        }
    }
    #[test]
    fn exact_old_and_new_graph_checked_without_executing_or_adding_packages() {
        let request = req();
        let expected = request.source.replace("1.0.0", "1.1.0");
        let result = review(request).unwrap();
        assert!(result.graph_verified && !result.executable && !result.full_config_supported);
        assert_eq!(result.files["app/elm.json"], expected);
        assert_eq!(
            (
                result.old_packages,
                result.target_packages,
                result.reviewed_package_documents,
                result.checked_dependency_edges
            ),
            (2, 2, 3, 2)
        );
        let mut bad = req();
        bad.receipts.pop();
        assert!(review(bad).is_err());
        let mut bad = req();
        bad.receipts[1] = receipt(
            "org/widget",
            "1.1.0",
            "0.19.0 <= v < 0.20.0",
            serde_json::json!({"org/other":"3.0.0 <= v < 4.0.0"}),
        );
        assert!(review(bad).is_err());
        let mut bad = req();
        bad.receipts[1].endpoint = bad.receipts[0].endpoint.clone();
        assert!(review(bad).is_err());
        let mut bad = req();
        bad.receipts[1].sha256 = "0".repeat(64);
        assert!(review(bad).is_err());
        let mut bad = req();
        bad.receipts.push(receipt(
            "org/extra",
            "1.0.0",
            "0.19.1",
            serde_json::json!({}),
        ));
        assert!(review(bad).is_err());
        let mut bad = req();
        bad.group.updates[0].dep.current = "1.0.1".into();
        assert!(review(bad).is_err());
    }
    #[test]
    fn canonical_stable_elm_ranges_lower_inclusive_upper_exclusive() {
        let range = "1.2.3 <= v < 1.3.0";
        for (v, ok) in [
            ("1.2.2", false),
            ("1.2.3", true),
            ("1.2.9", true),
            ("1.3.0", false),
            ("2.0.0", false),
        ] {
            assert_eq!(matches(&stable(v).unwrap(), range), ok);
        }
        assert!(matches(&stable("1.2.3").unwrap(), "1.2.3"));
        assert!(!matches(&stable("1.2.3").unwrap(), "1.2.3 <= v < 1.2.3"));
        assert!(!matches(&stable("1.2.3").unwrap(), "1.2.3<=v<1.3.0"));
        assert!(stable("1.2.3-rc.1").is_none());
    }
}
