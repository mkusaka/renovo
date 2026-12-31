//! Compare the exact installed release with the trusted snapshot clock.
//! Candidate release stability uses its own timestamp in the upgrade loop.
use super::{Age, TimeContext};
use crate::{Dependency, lockfile::npm::DirectRanges, workspace};
use serde::{
    Deserialize, Deserializer,
    de::{Error, value::StrDeserializer},
};
use std::collections::{BTreeMap, BTreeSet};

const MAX_SECONDS: u64 = 8_640_000_000_000;

enum Operator {
    Less,
    AtMost,
    Greater,
    AtLeast,
}
pub(super) struct CurrentAge(Operator, u64);

impl<'de> Deserialize<'de> for CurrentAge {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let input = String::deserialize(deserializer)?;
        let text = input.trim();
        let (operator, rest) = [
            ("<=", Operator::AtMost),
            (">=", Operator::AtLeast),
            ("<", Operator::Less),
            (">", Operator::Greater),
        ]
        .into_iter()
        .find_map(|(prefix, op)| text.strip_prefix(prefix).map(|tail| (op, tail)))
        .ok_or_else(|| D::Error::custom("invalid age comparison"))?;
        let Age(seconds) = Age::deserialize(StrDeserializer::<D::Error>::new(rest))?;
        if seconds > MAX_SECONDS {
            return Err(D::Error::custom("unsupported age duration"));
        }
        Ok(Self(operator, seconds))
    }
}

impl CurrentAge {
    pub(super) fn matches(&self, seconds: i128) -> bool {
        let threshold = i128::from(self.1);
        match self.0 {
            Operator::Less => seconds < threshold,
            Operator::AtMost => seconds <= threshold,
            Operator::Greater => seconds > threshold,
            Operator::AtLeast => seconds >= threshold,
        }
    }
}

fn stable_tag(raw: &str, prefixed: bool) -> bool {
    if raw.starts_with('v') != prefixed {
        return false;
    }
    let value = raw.strip_prefix('v').unwrap_or(raw);
    const JS_MAX: u64 = 9_007_199_254_740_991;
    semver::Version::parse(value).is_ok_and(|version| {
        version.pre.is_empty()
            && version.build.is_empty()
            && version.major <= JS_MAX
            && version.minor <= JS_MAX
            && version.patch <= JS_MAX
    })
}

type WorkspaceRanges = BTreeMap<String, DirectRanges>;

fn owned_npm_paths<'a>(
    graph: &workspace::Graph,
    files: &'a BTreeMap<String, String>,
) -> BTreeSet<&'a str> {
    graph
        .workspaces
        .iter()
        .filter(|owner| owner.manager != "cargo")
        .flat_map(|owner| std::iter::once(&owner.manifest).chain(&owner.members))
        .filter_map(|path| files.get_key_value(path).map(|(path, _)| path.as_str()))
        .collect()
}

// Each cache is scoped to a single immutable planning snapshot.
#[derive(Default)]
pub(super) struct Index<'a> {
    tags: BTreeSet<(&'a str, &'a str, bool)>,
    npm: BTreeMap<&'a str, DirectRanges>,
    pnpm_inputs: Option<workspace::PnpmAgeInputs<'a>>,
    pnpm_graph: Option<Result<workspace::Graph, String>>,
    pnpm_ranges: BTreeMap<&'a str, Option<WorkspaceRanges>>,
    npm_workspace_paths: Option<BTreeSet<&'a str>>,
}
impl<'a> Index<'a> {
    pub(super) fn npm_label(
        &mut self,
        dep: &'a Dependency,
        files: Option<&'a BTreeMap<String, String>>,
    ) -> Option<&str> {
        let files = files?;
        let inputs = self
            .pnpm_inputs
            .get_or_insert_with(|| workspace::PnpmAgeInputs::new(files));
        if let Some(root) = inputs.root(&dep.file) {
            let ranges = self.pnpm_ranges.entry(root).or_insert_with(|| {
                let graph = self
                    .pnpm_graph
                    .get_or_insert_with(|| workspace::discover(files));
                let graph = graph.as_ref().ok()?;
                if !graph.warnings.is_empty() {
                    return None;
                }
                let owner = graph
                    .workspaces
                    .iter()
                    .find(|owner| owner.manager == "pnpm" && owner.root == root)?;
                if !inputs.verified(owner) {
                    return None;
                }
                DirectRanges::pnpm_workspace(owner, files)
            });
            return ranges
                .as_ref()?
                .get(&dep.file)?
                .label(&dep.name, &dep.current);
        }
        use std::collections::btree_map::Entry;
        let index = match self.npm.entry(&dep.file) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let dir = dep.file.strip_suffix("package.json")?;
                if (!dir.is_empty() && !dir.ends_with('/'))
                    || [
                        "npm-shrinkwrap.json",
                        "pnpm-workspace.yaml",
                        "bun.lock",
                        "bun.lockb",
                    ]
                    .iter()
                    .any(|name| files.contains_key(&format!("{dir}{name}")))
                {
                    return None;
                }
                let manifest = files.get(&dep.file)?;
                let pnpm_lock = format!("{dir}pnpm-lock.yaml");
                let labels = match (
                    files.get(&format!("{dir}package-lock.json")),
                    files.get(&format!("{dir}yarn.lock")),
                    files.get(&pnpm_lock),
                ) {
                    (Some(lock), None, None) => DirectRanges::checked(manifest, lock)?,
                    (None, Some(lock), None) if dir.is_empty() => {
                        DirectRanges::yarn(manifest, lock)?
                    }
                    (None, None, Some(lock)) => {
                        if !dir.is_empty() {
                            let graph = self
                                .pnpm_graph
                                .get_or_insert_with(|| workspace::discover(files))
                                .as_ref()
                                .ok()?;
                            if !graph.warnings.is_empty()
                                || !inputs.nested_standalone_inputs(&dep.file, &pnpm_lock)
                                || self
                                    .npm_workspace_paths
                                    .get_or_insert_with(|| owned_npm_paths(graph, files))
                                    .contains(dep.file.as_str())
                            {
                                return None;
                            }
                        }
                        DirectRanges::pnpm(manifest, lock)?
                    }
                    _ => return None,
                };
                entry.insert(labels)
            }
        };
        index.label(&dep.name, &dep.current)
    }

    pub(super) fn elapsed(
        &mut self,
        dep: &'a Dependency,
        key: &str,
        time: Option<&TimeContext>,
        releases: &BTreeMap<String, Vec<String>>,
        files: Option<&'a BTreeMap<String, String>>,
    ) -> Result<Option<i128>, String> {
        let time = time.ok_or("matchCurrentAge requires a trusted time context")?;
        let mut raw = dep.current.as_str();
        match (dep.manager.as_str(), dep.datasource.as_str()) {
            ("npm", "npm") if raw.starts_with(['^', '~']) => {
                raw = self
                    .npm_label(dep, files)
                    .ok_or("current age requires a verified direct npm range")?;
            }
            // Require one spelling family across release and timestamp catalogs.
            ("github-actions", "github-tags") | ("gomod", "go") => {
                let prefixed = dep.current.starts_with('v');
                if (dep.manager == "gomod" && !prefixed) || !stable_tag(&dep.current, prefixed) {
                    return Err("unsupported current release tag".into());
                }
                if self.tags.insert((&dep.datasource, &dep.name, prefixed)) {
                    let candidates = releases.get(key).into_iter().flatten();
                    let timestamps = time.published.get(key).into_iter().flat_map(BTreeMap::keys);
                    if !candidates
                        .chain(timestamps)
                        .all(|tag| stable_tag(tag, prefixed))
                    {
                        return Err("ambiguous release tag metadata".into());
                    }
                }
            }
            ("npm", "npm") if semver::Version::parse(&dep.current).is_ok() => {}
            ("bun", "npm") if stable_tag(&dep.current, false) => {}
            ("pep621" | "pipenv" | "pip_requirements", "pypi")
                if semver::Version::parse(&dep.current)
                    .is_ok_and(|v| v.pre.is_empty() && v.build.is_empty())
                    && dep.name.split('-').all(|word| {
                        !word.is_empty()
                            && word
                                .bytes()
                                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                    }) => {}
            _ => return Err("unsupported current release identity".into()),
        }
        let published = time
            .published
            .get(key)
            .and_then(|releases| releases.get(raw))
            .copied();
        if time.now > MAX_SECONDS || published.is_some_and(|value| value > MAX_SECONDS) {
            return Err("unsupported current release timestamp".into());
        }
        Ok(published.map(|stamp| i128::from(time.now) - i128::from(stamp)))
    }
}
