//! Offline, diagnostic workspace membership. Never infer authorization or access
//! the filesystem from repository-provided roots, selectors or package metadata.
mod cargo;
mod locks;
mod pnpm;
use globset::{GlobBuilder, GlobMatcher};
pub use locks::{Blocker, SharedLock, discover_for_plan, ensure_independent};
use serde::de::{Error as _, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer, Serialize};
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

const MAX_PATTERNS: usize = 4096;
// Allow the existing optional !, ./ and trailing slash before normalization.
const MAX_RAW_PATTERN: usize = 512 + 4;

#[derive(Deserialize)]
struct Npm {
    #[serde(default, deserialize_with = "member_list")]
    workspaces: Option<Vec<String>>,
}

fn member_list<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    d.deserialize_any(Members).map(Some)
}

fn package_array<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    d.deserialize_seq(Members)
}

// An untagged enum would buffer the entire array (and unrelated fields
// of an object) before trying either shape. Stop at the first excess item.
struct Members;

impl<'de> Visitor<'de> for Members {
    type Value = Vec<String>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an npm workspace array or packages object")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        #[derive(Deserialize)]
        struct Entry<'a>(#[serde(borrow)] Cow<'a, str>);

        let mut paths = Vec::new();
        while let Some(Entry(path)) = seq.next_element()? {
            if paths.len() >= MAX_PATTERNS || path.len() > MAX_RAW_PATTERN {
                return Err(A::Error::custom("workspace declaration limit exceeded"));
            }
            paths.push(path.into_owned());
        }
        Ok(paths)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        #[derive(Deserialize)]
        struct Object {
            #[serde(deserialize_with = "package_array")]
            packages: Vec<String>,
        }

        let value = Object::deserialize(MapAccessDeserializer::new(map))?;
        Ok(value.packages)
    }
}

#[derive(Default)]
struct Declaration {
    members: Vec<String>,
    exclude: Vec<String>,
    defaults: Vec<String>,
    pnpm: bool,
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or(".", |(dir, _)| dir)
}

// Match exact Git directories. Only the companion basename is folded
// to catch conflicting lockfiles on case-insensitive checkouts.
#[derive(Default)]
pub(crate) struct NpmTargets<'a>(BTreeMap<&'a str, Option<&'static str>>);

pub(crate) const PENDING_NODE_LOCK: &str =
    "pending JavaScript manifest requires paired lock verification";

pub(crate) fn node_lock_name(name: &str) -> Option<&'static str> {
    locks::NPM_LOCKS
        .iter()
        .copied()
        .find(|candidate| name.eq_ignore_ascii_case(candidate))
}

// A reviewed member directory cannot double as a manager input. Keep
// this list in sync with discovery even when adding a new lock format.
pub(crate) fn pnpm_member_literal(item: &str) -> Option<&str> {
    if item.trim() != item {
        return None;
    }
    let directory = pnpm::literal(item)?;
    directory
        .split('/')
        .all(|part| {
            !matches!(part, "node_modules" | "package.json")
                && !locks::PNPM_MARKERS.contains(&part)
                && node_lock_name(part).is_none()
        })
        .then_some(directory)
}

pub(crate) enum TrackedInput {
    Unrelated,
    Parent,
    Conflict,
}

impl<'a> NpmTargets<'a> {
    pub(crate) fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        let mut targets = Self::default();
        for path in paths {
            targets.add(path);
        }
        targets
    }

    pub(crate) fn add(&mut self, path: &'a str) {
        let name = path.rsplit('/').next().unwrap_or_default();
        if name.eq_ignore_ascii_case("package.json") {
            self.0.entry(directory(path)).or_default();
        } else if let Some(lock) = node_lock_name(name) {
            self.0.insert(directory(path), Some(lock));
        }
    }

    // Independent npm jobs always generate a package-lock. A generic
    // manifest-only change may instead belong to a sole Yarn or Bun lock.
    pub(crate) fn for_npm(mut self) -> Self {
        for lock in self.0.values_mut() {
            lock.get_or_insert("package-lock.json");
        }
        self
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn has_descendants(&self, path: &str, dir: &str) -> bool {
        if dir == "." {
            return self.0.len() > usize::from(self.0.contains_key("."));
        }
        // Keep the slash when borrowing the lookup key. A key without it
        // could visit "app-legacy" ahead of "app/child" and miss the child.
        let prefix = &path[..=dir.len()];
        self.0
            .range(prefix..)
            .next()
            .is_some_and(|(root, _)| root.starts_with(prefix))
    }

    pub(crate) fn tracked(&mut self, path: &str) -> TrackedInput {
        let name = path.rsplit('/').next().unwrap_or_default();
        if name.eq_ignore_ascii_case("package.json") {
            if !self.has_descendants(path, directory(path)) {
                return TrackedInput::Unrelated;
            }
            return if name == "package.json" {
                TrackedInput::Parent
            } else {
                TrackedInput::Conflict
            };
        }
        if self.lock_conflict(path, name) {
            TrackedInput::Conflict
        } else {
            TrackedInput::Unrelated
        }
    }

    // Evaluate the tracked declarations with the planner's exact selector
    // semantics. Missing siblings are irrelevant to membership of a target.
    pub(crate) fn check_parents(
        &self,
        mut parents: BTreeMap<String, String>,
    ) -> Result<(), String> {
        for root in self.0.keys() {
            parents
                .entry(at(root, "package.json"))
                .or_insert_with(|| "{}".into());
        }
        if discover(&parents)?.workspaces.iter().any(|workspace| {
            workspace
                .members
                .iter()
                .any(|member| self.0.contains_key(directory(member)))
        }) {
            return Err("shared npm workspace requires a reviewed transaction".into());
        }
        Ok(())
    }

    /// Staging/recovery must not treat a manifest-only pending proposal
    /// as complete when the committed tree identified its known lock owner.
    /// This is path coverage only, not receipt or lock graph verification.
    pub(crate) fn require_stage_pairs(
        &self,
        paths: impl Iterator<Item = &'a str> + Clone,
    ) -> Result<(), String> {
        let changed: BTreeSet<_> = paths.clone().collect();
        for path in paths {
            let name = path.rsplit('/').next().unwrap_or_default();
            if name.eq_ignore_ascii_case("package.json")
                && let Some(Some(lock)) = self.0.get(directory(path))
                && !changed.contains(at(directory(path), lock).as_str())
            {
                return Err(PENDING_NODE_LOCK.into());
            }
        }
        Ok(())
    }

    fn conflicts(&mut self, path: &str) -> bool {
        self.lock_conflict(path, path.rsplit('/').next().unwrap_or_default())
    }

    fn lock_conflict(&mut self, path: &str, name: &str) -> bool {
        let Some(lock) = node_lock_name(name) else {
            let marker = locks::PNPM_MARKERS
                .iter()
                .any(|m| name.eq_ignore_ascii_case(m));
            if !marker {
                return false;
            }
            let dir = directory(path);
            return self.0.contains_key(dir) || self.has_descendants(path, dir);
        };
        let Some(owner) = self.0.get_mut(directory(path)) else {
            return false;
        };
        name != lock || lock == "npm-shrinkwrap.json" || *owner.get_or_insert(lock) != lock
    }

    pub(crate) fn check(mut self, files: &BTreeMap<String, String>) -> Result<(), String> {
        if !self.is_empty() && files.keys().any(|path| self.conflicts(path)) {
            return Err("competing JavaScript lock inputs".into());
        }
        Ok(())
    }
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
        .filter(|entries| entries.len() <= MAX_PATTERNS)
        .ok_or("invalid Cargo workspace list")?
        .iter()
        .map(|v| {
            v.as_str()
                .filter(|path| path.len() <= MAX_RAW_PATTERN)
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

// With no owner this locates manifests requiring a workspace. Once
// membership is known, check the exact keys supplied by that owner.
fn missing_inheritance(
    table: &dyn toml_edit::TableLike,
    owner: Option<&dyn toml_edit::TableLike>,
) -> bool {
    let missing = |parent: &dyn toml_edit::TableLike, section: &str, source: &str| {
        let Some(fields) = parent.get(section).and_then(toml_edit::Item::as_table_like) else {
            return false;
        };
        let defaults = owner
            .and_then(|workspace| workspace.get(source))
            .and_then(toml_edit::Item::as_table_like);
        fields.iter().any(|(key, value)| {
            if section == "package" && key == "metadata" {
                return false;
            }
            let inherited = value
                .as_table_like()
                .and_then(|item| item.get("workspace"))
                .and_then(toml_edit::Item::as_bool);
            inherited == Some(true) && !defaults.is_some_and(|items| items.contains_key(key))
        })
    };
    let dependencies = |parent: &dyn toml_edit::TableLike| {
        ["dependencies", "dev-dependencies", "build-dependencies"]
            .iter()
            .any(|section| missing(parent, section, "dependencies"))
    };
    missing(table, "package", "package")
        || dependencies(table)
        || table
            .get("target")
            .and_then(toml_edit::Item::as_table_like)
            .is_some_and(|targets| {
                targets
                    .iter()
                    .filter_map(|(_, item)| item.as_table_like())
                    .any(dependencies)
            })
        || (table
            .get("lints")
            .and_then(|l| l.get("workspace"))
            .and_then(toml_edit::Item::as_bool)
            == Some(true)
            && !owner.is_some_and(|w| w.contains_key("lints")))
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
        if expanded.len() > MAX_PATTERNS {
            return Err("workspace declaration limit exceeded".into());
        }
    }
    Ok(expanded)
}

fn declaration<'a>(
    file: &'a str,
    source: &str,
    references: &mut BTreeMap<&'a str, Option<String>>,
) -> Result<Option<Declaration>, String> {
    if file.ends_with("package.json") {
        let manifest: Npm =
            serde_json::from_str(source).map_err(|_| "invalid npm workspace declaration")?;
        let Some(packages) = manifest.workspaces else {
            return Ok(None);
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
        references.insert(file, Some(parent));
    } else if !table.contains_key("workspace") && missing_inheritance(table, None) {
        references.insert(file, None);
    }
    let Some(workspace) = table.get("workspace") else {
        return Ok(None);
    };
    let workspace = workspace.as_table_like().ok_or("invalid Cargo workspace")?;
    Ok(Some(Declaration {
        members: cargo_list(workspace.get("members"))?,
        exclude: cargo_list(workspace.get("exclude"))?,
        defaults: cargo_list(workspace.get("default-members"))?,
        pnpm: false,
    }))
}

enum Pattern<'a> {
    Literal(&'a str),
    Glob(Box<GlobMatcher>),
}

struct Selector<'a> {
    root: bool,
    include: bool,
    suppressed: bool,
    recursive: bool,
    trailing_slash: bool,
    hidden: usize,
    pattern: Pattern<'a>,
}

impl<'a> Selector<'a> {
    fn matches(&self, candidate: &str) -> bool {
        match &self.pattern {
            Pattern::Literal(text) => *text == candidate,
            Pattern::Glob(pattern) => pattern.is_match(candidate),
        }
    }

    // npm compares the source selectors without appending a directory
    // slash. An explicit slash matters when cancelling a trailing /**.
    fn matches_npm_text(&self, raw: &str, hidden: usize) -> bool {
        if self.hidden != hidden {
            return false;
        }
        let text = raw.strip_prefix("./").unwrap_or(raw);
        if self.trailing_slash && !text.ends_with('/') {
            return false;
        }
        if self.recursive {
            self.matches(text)
        } else {
            self.matches(text.strip_suffix('/').unwrap_or(text))
        }
    }

    fn parse(raw: &'a str, include: bool) -> Result<Self, String> {
        let path = selector_text(raw)?;
        let pattern = if path.contains(['*', '?']) {
            let glob = GlobBuilder::new(path)
                .literal_separator(true)
                .build()
                .map_err(|_| "invalid workspace pattern")?;
            Pattern::Glob(Box::new(glob.compile_matcher()))
        } else {
            Pattern::Literal(path)
        };
        Ok(Self {
            root: path == ".",
            include,
            suppressed: false,
            recursive: path.ends_with("/**"),
            trailing_slash: raw.ends_with('/'),
            hidden: hidden_segments(path),
            pattern,
        })
    }
}

// Each explicit dot segment necessarily consumes a hidden directory.
// Equal counts therefore ensure no wildcard silently entered another
// hidden segment, even with several recursive stars in the same glob.
fn hidden_segments(path: &str) -> usize {
    path.split('/').filter(|part| part.starts_with('.')).count()
}

fn selector_text(raw: &str) -> Result<&str, String> {
    let raw = raw.strip_prefix("./").unwrap_or(raw);
    let path = raw.strip_suffix('/').unwrap_or(raw);
    if path.len() > 512
        || (path != "." && !crate::git::valid_path(path))
        || path.contains(['{', '}', '[', ']'])
        || path.starts_with('!')
    {
        return Err("invalid workspace pattern".into());
    }
    Ok(path)
}

fn selectors(spec: &Declaration, npm: bool) -> Result<Vec<Selector<'_>>, String> {
    use std::collections::btree_map::Entry;
    let members = spec.members.iter().map(|raw| {
        if let Some(path) = raw.strip_prefix('!').filter(|_| npm) {
            (path, false)
        } else {
            (raw.as_str(), true)
        }
    });
    let excludes = spec.exclude.iter().map(|raw| (raw.as_str(), false));
    let mut positives = BTreeMap::new();
    let mut negatives = BTreeMap::new();
    let mut pending = Vec::<&str>::new();
    let mut remaining = 4_000_000usize;
    for (raw, include) in members.chain(excludes) {
        // Reuse matchers but keep repeated events. A second inclusion can
        // cancel a previously skipped exclusion, even with identical text.
        let target = if include {
            &mut positives
        } else {
            &mut negatives
        };
        if let Entry::Vacant(slot) = target.entry(raw) {
            // npm's partial sorting matcher can disagree with the
            // filesystem glob for a dot segment directly after **.
            if npm && include && (raw.starts_with("**/.") || raw.contains("/**/.")) {
                return Err("ambiguous npm workspace glob".into());
            }
            slot.insert(Selector::parse(raw, include)?);
        }
        if !include {
            pending.push(raw);
        } else if npm && !pending.is_empty() {
            remaining = remaining
                .checked_sub(pending.len())
                .ok_or("workspace exclusion budget exceeded")?;
            // map-workspaces 5.0.3 advances its cursor after removing a
            // matching exclusion. The immediate successor stays pending.
            let hidden = positives[raw].hidden;
            let mut skip = false;
            pending.retain(|&key| {
                if std::mem::take(&mut skip) {
                    return true;
                }
                skip = negatives[key].matches_npm_text(raw, hidden);
                !skip
            });
        }
    }
    pending.sort_unstable();
    pending.dedup();
    negatives.retain(|key, _| pending.binary_search(key).is_ok());
    if npm && !negatives.is_empty() {
        if positives.len() * negatives.len() > remaining {
            return Err("workspace exclusion budget exceeded".into());
        }
        for (raw, item) in &mut positives {
            // Keep suppressed positives for missing-member diagnostics.
            item.suppressed = negatives
                .values()
                .any(|rule| rule.matches_npm_text(raw, item.hidden));
        }
    }
    Ok(positives
        .into_values()
        .chain(negatives.into_values())
        .collect())
}

// For positive literal lists a candidate can match at most one normalized
// key. Keep only sorted borrowed paths and one flag per distinct key.
// Input and candidate-pair budgets always apply before indexing.
struct Matcher<'a> {
    literals: Vec<&'a str>,
    rules: Vec<Selector<'a>>,
    matched: Vec<bool>,
    npm: bool,
    recursive: bool,
    directory_path: String,
}

impl<'a> Matcher<'a> {
    fn new(spec: &'a Declaration, npm: bool) -> Result<Self, String> {
        let literal = spec.exclude.is_empty()
            && spec
                .members
                .iter()
                .all(|raw| !raw.starts_with('!') && !raw.contains(['*', '?']));
        let (literals, rules) = if literal {
            let mut paths = Vec::with_capacity(spec.members.len());
            for raw in &spec.members {
                paths.push(selector_text(raw)?);
            }
            paths.sort_unstable();
            paths.dedup();
            (paths, Vec::new())
        } else {
            (Vec::new(), selectors(spec, npm)?)
        };
        Ok(Self {
            matched: vec![false; literals.len() + rules.len()],
            recursive: npm && rules.iter().any(|s| s.recursive),
            literals,
            rules,
            npm,
            directory_path: String::new(),
        })
    }

    fn matches(&mut self, relative: &str, owner: bool) -> bool {
        if self.rules.is_empty() {
            let Ok(index) = self.literals.binary_search(&relative) else {
                return false;
            };
            self.matched[index] = true;
            return true;
        }
        // npm globbing treats a directory itself as a match for its trailing /**.
        if self.recursive {
            self.directory_path.clear();
            self.directory_path.push_str(relative);
            self.directory_path.push('/');
        }
        let hidden = if self.npm {
            hidden_segments(relative)
        } else {
            0
        };
        let mut include = false;
        for (selector, seen) in self.rules.iter().zip(&mut self.matched) {
            // npm's filesystem ignore list also matches dot directories.
            if self.npm && selector.include && selector.hidden != hidden {
                continue;
            }
            let path = if self.npm && selector.recursive {
                self.directory_path.as_str()
            } else {
                relative
            };
            if selector.matches(path) && (!owner || selector.root) {
                *seen = true;
                if !selector.suppressed {
                    include = selector.include;
                }
            }
        }
        include
    }

    fn missing(&self) -> bool {
        if self.rules.is_empty() {
            return self.matched.contains(&false);
        }
        self.rules
            .iter()
            .zip(&self.matched)
            .any(|(rule, &seen)| rule.include && !seen)
    }
}

// Only selected members need an identity. Keep ordinary unescaped names
// borrowed and avoid retaining package metadata for independent manifests.
fn npm_identity<'a>(source: &'a str, dir: &'a str) -> Result<(Cow<'a, str>, bool), String> {
    #[derive(Deserialize)]
    struct Identity<'a> {
        #[serde(default, borrow)]
        name: Cow<'a, str>,
    }

    let Identity { name } =
        serde_json::from_str(source).map_err(|_| "invalid npm workspace identity")?;
    if !name.is_empty() {
        return Ok((name, true));
    }
    // @npmcli/name-from-folder keeps an immediate scope directory.
    let mut parts = dir.rsplit('/');
    let leaf = parts.next().ok_or("invalid npm member directory")?;
    if let Some(scope) = parts.next()
        && scope.starts_with('@')
    {
        return Ok((Cow::Owned(format!("{scope}/{leaf}")), false));
    }
    Ok((Cow::Borrowed(leaf), false))
}

/// Resolve JavaScript and Cargo workspace membership over snapshot paths only.
/// A partial capture can prove observed membership but cannot establish that all
/// members are present. Claims by more than one root are always rejected.
pub fn discover(files: &BTreeMap<String, String>) -> Result<Graph, String> {
    discover_indexed(files, |_, _| {})
}

pub(crate) use locks::{PnpmAgeInputs, attach};

// Move each workspace's validation index directly to the planner. A folder
// fallback can detect duplicate members but never establishes an internal name.
pub(crate) fn discover_indexed<'a>(
    files: &'a BTreeMap<String, String>,
    mut collect: impl FnMut(usize, BTreeMap<Cow<'a, str>, bool>),
) -> Result<Graph, String> {
    let mut warnings = BTreeSet::new();
    let mut declarations = BTreeMap::new();
    let mut references = BTreeMap::new();
    let mut manifests = Vec::new();
    let mut patterns = 0usize;
    let mut inputs = 0usize;
    for (file, source) in files {
        let basename = file.rsplit('/').next().unwrap_or_default();
        let marker = basename == "pnpm-workspace.yaml";
        if !marker && !matches!(basename, "package.json" | "Cargo.toml") {
            continue;
        }
        inputs += 1;
        if !crate::git::valid_path(file) || file.len() > 4096 || inputs > 16384 {
            return Err("invalid or excessive workspace manifests".into());
        }
        let (owner, spec) = if marker {
            // The sorted snapshot visits package.json before its sibling
            // pnpm marker. Keep a competing npm declaration intact. With
            // no package manifest the marker owns a virtual workspace.
            let name = at(directory(file), "package.json");
            let owner = files.get_key_value(&name).map_or(file, |(key, _)| key);
            if declarations.contains_key(owner.as_str()) {
                continue;
            }
            (owner.as_str(), pnpm::read(source)?)
        } else {
            manifests.push((file.as_str(), basename));
            (file.as_str(), declaration(file, source, &mut references)?)
        };
        if let Some(spec) = spec {
            patterns += spec.members.len() + spec.exclude.len() + spec.defaults.len();
            if patterns > MAX_PATTERNS || declarations.len() >= 256 {
                return Err("workspace declaration limit exceeded".into());
            }
            declarations.insert(owner, spec);
        }
    }
    if patterns * manifests.len() > 4_000_000 {
        return Err("workspace matching budget exceeded".into());
    }
    let mut graph = Graph::default();
    let mut owners = BTreeMap::new();
    let mut path_budget = 4_000_000usize;
    for (&file, spec) in &declarations {
        let root = directory(file);
        let npm = spec.pnpm || file.ends_with("package.json");
        let (manager, lock) = if spec.pnpm {
            ("pnpm", "pnpm-lock.yaml")
        } else if npm {
            locks::node_lock(files, root)
        } else {
            ("cargo", "Cargo.lock")
        };
        let mut matcher = Matcher::new(spec, npm)?;
        let mut members = Vec::new();
        let mut names = BTreeMap::new();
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
            if matcher.matches(relative, candidate == file) && candidate != file {
                if declarations.contains_key(candidate) || owners.insert(candidate, file).is_some()
                {
                    return Err("ambiguous workspace membership".into());
                }
                if npm {
                    let (name, explicit) = npm_identity(&files[candidate], dir)?;
                    if names.insert(name, explicit).is_some() {
                        return Err("duplicate npm workspace identity".into());
                    }
                }
                members.push(candidate.to_owned());
            }
        }
        if matcher.missing() {
            warnings.insert(format!("{file}: unmatched workspace member pattern"));
        } else if matches!(manager, "npm" | "yarn") && !names.is_empty() {
            collect(graph.workspaces.len(), names);
        }
        if !npm {
            if cargo::missing_manifest(
                files,
                root,
                &spec.members,
                &matcher.rules,
                &mut path_budget,
            )? {
                warnings.insert(format!("{file}: missing Cargo workspace member manifest"));
            }
            cargo::expand(
                files,
                file,
                &matcher.rules,
                &mut owners,
                &mut members,
                &mut warnings,
                &mut path_budget,
            )?;
            if cargo::invalid_defaults(
                files,
                file,
                &spec.defaults,
                &matcher.rules,
                &members,
                &mut path_budget,
            )? {
                warnings.insert(format!("{file}: unresolved Cargo default member"));
            }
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
        if let Some(owner) = owners.get(file) {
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

#[cfg(test)]
mod tests {
    use super::{MAX_PATTERNS, MAX_RAW_PATTERN, Npm, Pattern, Selector};

    #[test]
    fn tracked_companions_follow_directory_boundaries_and_hold_ambiguous_owners() {
        use super::TrackedInput::{Conflict, Parent, Unrelated};
        let paths = [
            "apps/π/a-legacy/package.json",
            "apps/π/a/web/package.json",
            "site/package.json",
        ];
        let mut targets = super::NpmTargets::new(paths.into_iter());
        for path in [
            "package.json",
            "apps/package.json",
            "apps/π/package.json",
            "apps/π/a/package.json",
        ] {
            assert!(matches!(targets.tracked(path), Parent), "{path}");
        }
        for path in [
            "apps/π/Package.JSON",
            "apps/π/a/pnpm-workspace.yaml",
            "apps/pnpm-workspace.yml",
            "site/PNPM-WORKSPACE.YAML",
            "site/npm-shrinkwrap.json",
        ] {
            assert!(matches!(targets.tracked(path), Conflict), "{path}");
        }
        for path in [
            "apps/π/a-legacy/package.json",
            "apps/π/a/web/package.json",
            "site/package.json",
            "site/pkg/package.json",
            "apps/π/ab/pnpm-workspace.yaml",
            "app/pnpm-workspace.yaml",
            "site/package-lock.json",
        ] {
            assert!(matches!(targets.tracked(path), Unrelated), "{path}");
        }
        assert!(matches!(targets.tracked("site/yarn.lock"), Conflict));
        let mut root = super::NpmTargets::new(["package.json"].into_iter());
        assert!(matches!(root.tracked("package.json"), Unrelated));
        assert!(matches!(root.tracked("pnpm-workspace.yaml"), Conflict));
    }

    #[test]
    fn pending_stage_pairs_require_exact_known_owner_without_confusing_directories() {
        use super::TrackedInput::Unrelated;
        let paths = [
            "apps/a/package.json",
            "apps/ab/package.json",
            "other/package.json",
        ];
        let mut targets = super::NpmTargets::new(paths.into_iter());
        assert!(matches!(targets.tracked("apps/a/yarn.lock"), Unrelated));
        assert!(matches!(targets.tracked("apps/ab/bun.lock"), Unrelated));
        assert!(targets.require_stage_pairs(paths.into_iter()).is_err());
        assert!(
            targets
                .require_stage_pairs(paths.into_iter().chain(["apps/a/yarn.lock"]))
                .is_err()
        );
        assert!(
            targets
                .require_stage_pairs(
                    paths
                        .into_iter()
                        .chain(["apps/a/yarn.lock", "apps/ab/BUN.LOCK"])
                )
                .is_err()
        );
        assert!(
            targets
                .require_stage_pairs(
                    paths
                        .into_iter()
                        .chain(["apps/a/yarn.lock", "apps/ab/bun.lock"])
                )
                .is_ok()
        );
        let shared = ["package-lock.json", "members/app/package.json"];
        let targets = super::NpmTargets::new(shared.into_iter());
        assert!(targets.require_stage_pairs(shared.into_iter()).is_ok());
    }

    #[test]
    fn staged_parent_limit_counts_only_ancestors() {
        use super::TrackedInput::{Parent, Unrelated};
        let manifests = (0..256)
            .map(|n| format!("tree/{n:04}/app/package.json"))
            .collect::<Vec<_>>();
        let mut targets = super::NpmTargets::new(manifests.iter().map(String::as_str));
        for n in 0..1024 {
            for leaf in [
                "package.json",
                "pnpm-workspace.yaml",
                "pnpm-lock.yaml",
                "bun.lockb",
            ] {
                assert!(matches!(
                    targets.tracked(&format!("tree/{n:04}-extra/{leaf}")),
                    Unrelated
                ));
            }
        }
        for n in 0..256 {
            assert!(matches!(
                targets.tracked(&format!("tree/{n:04}/package.json")),
                Parent
            ));
            assert!(matches!(
                targets.tracked(&format!("tree/{n:04}/app/package-lock.json")),
                Unrelated
            ));
        }
    }

    #[test]
    fn paired_javascript_locks_cannot_admit_another_format() {
        let manifest = "site/package.json";
        for approved in [
            "package-lock.json",
            "yarn.lock",
            "bun.lock",
            "pnpm-lock.yaml",
        ] {
            let lock = format!("site/{approved}");
            for name in super::locks::NPM_LOCKS {
                let sibling = format!("site/{name}");
                for paths in [[manifest, lock.as_str()], [lock.as_str(), manifest]] {
                    let mut targets = super::NpmTargets::new(paths.into_iter());
                    assert!(!targets.conflicts(&lock));
                    assert_eq!(targets.conflicts(&sibling), *name != approved);
                    assert!(!targets.conflicts(&format!("site-extra/{name}")));
                }
            }
        }
    }

    #[test]
    fn npm_stops_before_decoding_a_malformed_tail() {
        // Incomplete JSON after the excess item must never be visited.
        for prefix in [r#"{"workspaces":["#, r#"{"workspaces":{"packages":["#] {
            let many = r#""a","#.repeat(MAX_PATTERNS + 1);
            let long = format!(r#""{}","#, "x".repeat(MAX_RAW_PATTERN + 1));
            for entries in [many, long] {
                let raw = format!("{prefix}{entries}not-json");
                let result = serde_json::from_str::<Npm>(&raw);
                assert!(result.is_err_and(|error| {
                    error.to_string().starts_with("workspace declaration limit")
                }));
            }
        }
    }

    #[test]
    fn repeated_globs_compile_once_without_losing_exclusion_events() -> Result<(), String> {
        let mut spec = super::Declaration {
            members: vec!["apps/*".into(); MAX_PATTERNS - 4],
            ..super::Declaration::default()
        };
        spec.members.push("!apps/*".into());
        spec.members.push("!apps/*".into());
        spec.members.push("apps/web".into());
        let reduced = super::selectors(&spec, true)?;
        assert_eq!(reduced.len(), 3);
        assert!(reduced[0].suppressed && reduced[1].suppressed);
        assert!(!reduced[2].include);
        spec.members.push("apps/web".into());
        let restored = super::selectors(&spec, true)?;
        assert_eq!(restored.len(), 2);
        assert!(restored.iter().all(|s| s.include && !s.suppressed));
        Ok(())
    }

    #[test]
    fn repeated_exclusion_scans_are_bounded() {
        let mut spec = super::Declaration {
            members: vec!["!apps/a".into(); MAX_PATTERNS / 2],
            ..super::Declaration::default()
        };
        spec.members.resize(MAX_PATTERNS, "apps/b".into());
        let result = super::selectors(&spec, true);
        assert!(result.is_err_and(|e| e == "workspace exclusion budget exceeded"));
    }

    #[test]
    fn indexed_literals_preserve_matching_and_warnings() -> Result<(), String> {
        let mut spec = super::Declaration::default();
        for i in (0..1024).rev() {
            spec.members.push(format!("./packages/{i}/"));
            spec.members.push(format!("packages/{i}"));
        }
        spec.members.push(".".into());
        spec.members.push(".hidden".into());
        let mut generic = super::Declaration {
            members: spec.members.clone(),
            ..super::Declaration::default()
        };
        generic.members.push("!unrelated".into());
        let mut index = super::Matcher::new(&spec, true)?;
        let mut reference = super::Matcher::new(&generic, true)?;
        assert!(index.rules.is_empty());
        assert_eq!(index.literals.len(), 1026);
        assert!(reference.literals.is_empty());
        for path in [".", ".hidden", "packages", "packages/00"] {
            let root = path == ".";
            assert_eq!(index.matches(path, root), reference.matches(path, root));
        }
        for i in 0..1024 {
            let path = format!("packages/{i}");
            assert!(index.matches(&path, false));
            assert!(reference.matches(&path, false));
            assert_eq!(index.missing(), i < 1023);
            assert_eq!(index.missing(), reference.missing());
        }
        Ok(())
    }

    #[test]
    fn literal_paths_skip_glob_compilation() -> Result<(), String> {
        let path = Selector::parse("./apps/api/", true)?;
        assert!(matches!(path.pattern, Pattern::Literal("apps/api")));
        assert!(path.matches("apps/api"));
        assert!(!path.matches("apps/API"));
        let glob = Selector::parse("apps/a?i", true)?;
        assert!(matches!(glob.pattern, Pattern::Glob(_)));
        assert!(glob.matches("apps/api"));
        Ok(())
    }
}
