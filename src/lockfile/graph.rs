//! Shared lock graph inspections and independently approved local review branches.
use serde::Deserialize;
use std::io::Read;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    manifest: String,
    lock: String,
}

fn envelope<T: serde::de::DeserializeOwned>(input: impl Read) -> Option<T> {
    crate::unique_json::read_object(input, 16 * 1024 * 1024)
}

pub(super) fn read(input: impl Read) -> Option<(String, String)> {
    let req: Request = envelope(input)?;
    if req.schema != 1 {
        return None;
    }
    Some((req.manifest, req.lock))
}

/// Bound decoded payload memory independently of the number of approvals.
pub(super) fn archive_sha256(encoded: &str, magic: &[u8], expected: &str) -> bool {
    use base64::{engine::general_purpose::STANDARD, read::DecoderReader};
    use sha2::{Digest, Sha256};
    let mut decoder = DecoderReader::new(encoded.as_bytes(), &STANDARD);
    let mut header = [0; 4];
    let Some(header) = header.get_mut(..magic.len()) else {
        return false;
    };
    if decoder.read_exact(header).is_err() || header != magic {
        return false;
    }
    let mut digest = Sha256::new();
    digest.update(magic);
    let mut len = magic.len();
    let mut buffer = [0u8; 8192];
    loop {
        let Ok(n) = decoder.read(&mut buffer) else {
            return false;
        };
        if n == 0 {
            break;
        }
        len += n;
        if len > 8 * 1024 * 1024 {
            return false;
        }
        digest.update(&buffer[..n]);
    }
    len > magic.len() && format!("{:x}", digest.finalize()) == expected
}

#[derive(serde::Serialize)]
pub struct Preview {
    pub schema: u8,
    pub pins: usize,
    pub manifest: String,
    pub lock: String,
}

/// The old literals must be borrowed directly from the verified input. Bind
/// by byte position so identical values in unrelated fields are untouched.
pub(super) fn rewrite(source: &str, edits: Vec<(&str, &str)>) -> Option<String> {
    rewrite_bounded(source, edits, usize::MAX)
}

pub(super) fn rewrite_bounded(
    source: &str,
    mut edits: Vec<(&str, &str)>,
    limit: usize,
) -> Option<String> {
    edits.sort_unstable_by_key(|(old, _)| old.as_ptr());
    let mut size = source.len();
    for (old, new) in &edits {
        size = size.checked_sub(old.len())?.checked_add(new.len())?;
    }
    if size > limit {
        return None;
    }
    let mut output = String::with_capacity(size);
    let mut cursor = 0;
    for (old, new) in edits {
        let start = (old.as_ptr() as usize).checked_sub(source.as_ptr() as usize)?;
        let end = start.checked_add(old.len())?;
        if source.get(start..end)? != old {
            return None;
        }
        output.push_str(source.get(cursor..start)?);
        output.push_str(new);
        cursor = end;
    }
    output.push_str(source.get(cursor..)?);
    Some(output)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyRequest {
    schema: u8,
    manifest: String,
    lock: String,
    config: String,
}

#[derive(serde::Serialize)]
pub struct PolicyPreview {
    #[serde(flatten)]
    pub preview: Preview,
    pub policy_source: crate::planner::operations::ranges::DevPinSource,
    pub full_config_supported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded_declarations: Option<usize>,
}

type Projection = fn(&str, &str, &std::collections::BTreeSet<String>) -> Option<Preview>;

pub(super) fn policy_preview(
    input: impl Read,
    project: Projection,
    selected: bool,
) -> Option<PolicyPreview> {
    let req: PolicyRequest = envelope(input)?;
    if req.schema != 1 {
        return None;
    }
    project_policy(&req.manifest, &req.lock, &req.config, project, selected)
}

fn project_policy(
    manifest: &str,
    lock: &str,
    config: &str,
    project: Projection,
    selected: bool,
) -> Option<PolicyPreview> {
    let mut excluded = std::collections::BTreeSet::new();
    let policy_source =
        crate::planner::operations::ranges::dev_pin_source(config, manifest, &mut excluded)?;
    if !selected && !excluded.is_empty() {
        return None;
    }
    let preview = project(manifest, lock, &excluded)?;
    Some(PolicyPreview {
        preview,
        policy_source,
        full_config_supported: false,
        excluded_declarations: selected.then_some(excluded.len()),
    })
}

/// Pure exact side of an original source branch's current-only root pins.
/// A trusted internal source evaluator supplies the selected membership
/// and exact literal candidate, not an arbitrary report or user subset.
/// This contains no Git authority or artifact provenance assertion.
pub(crate) struct OriginalPinsProjection {
    preview: Preview,
    repeat_pins: usize,
    projection_sha256: String,
}

impl OriginalPinsProjection {
    pub(crate) fn manifest(&self) -> &str {
        &self.preview.manifest
    }
    pub(crate) fn lock(&self) -> &str {
        &self.preview.lock
    }
    pub(crate) fn pins(&self) -> usize {
        self.preview.pins
    }
    pub(crate) fn repeat_pins(&self) -> usize {
        self.repeat_pins
    }
    pub(crate) fn projection_sha256(&self) -> &str {
        &self.projection_sha256
    }
}

fn stable_pin(value: &str) -> Option<semver::Version> {
    let parsed = semver::Version::parse(value).ok()?;
    (parsed.pre.is_empty() && parsed.build.is_empty() && parsed.to_string() == value)
        .then_some(parsed)
}

/// Verify the original source-selected *branch component*, independently
/// reconstructing the entire existing graph with the canonical pin
/// projector. The evaluator and future committed tree proof separately
/// authenticate the source policy, selected branch and complete roster.
pub(super) fn original_pins(
    manifest: &str,
    lock: &str,
    config: &str,
    selector: &[(String, String, String)],
    exact_candidate_manifest: &str,
    lockfile: &str,
    project: Projection,
) -> Option<OriginalPinsProjection> {
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, BTreeSet};

    if !(1..=256).contains(&selector.len())
        || manifest.len() > 1024 * 1024
        || lock.len() > 8 * 1024 * 1024
        || config.len() > 1024 * 1024
        || exact_candidate_manifest.len() > 1024 * 1024
    {
        return None;
    }
    let mut natural_exclusions = BTreeSet::new();
    crate::planner::operations::ranges::dev_pin_source(config, manifest, &mut natural_exclusions)?;
    let mut expected = super::parse(manifest).ok()?;
    let dev = expected.get_mut("devDependencies")?.as_object_mut()?;
    let mut selected = BTreeMap::<&str, (&str, &str)>::new();
    for (name, current, target) in selector {
        if natural_exclusions.contains(name)
            || dev.get(name)?.as_str()? != current
            || stable_pin(current.strip_prefix(['^', '~'])?).is_none()
            || stable_pin(target).is_none()
            || selected.insert(name, (current, target)).is_some()
        {
            return None;
        }
    }
    let excluded = dev
        .keys()
        .filter(|name| !selected.contains_key(name.as_str()))
        .cloned()
        .collect::<BTreeSet<_>>();
    for (&name, &(_, target)) in &selected {
        *dev.get_mut(name)? = serde_json::Value::String(target.to_owned());
    }
    // Bind complete actual source literal bytes and every unrelated
    // manifest field; the projector separately binds the full lock graph.
    if super::parse(exact_candidate_manifest).ok()? != expected {
        return None;
    }
    let preview = project(manifest, lock, &excluded)?;
    if preview.pins != selector.len() || preview.manifest != exact_candidate_manifest {
        return None;
    }
    let repeat = project(&preview.manifest, &preview.lock, &excluded)?;
    if repeat.pins != 0 || repeat.manifest != preview.manifest || repeat.lock != preview.lock {
        return None;
    }
    // This digest is a component binding, not a branch or publication
    // approval. Future caller binds the complete immutable tree, source
    // identity and branch selection in its own supervisor digest.
    let mut digest = Sha256::new();
    let mut field = |value: &str| {
        digest.update((value.len() as u64).to_be_bytes());
        digest.update(value.as_bytes());
    };
    for value in [
        "renovo-original-node-pins-v1",
        lockfile,
        config,
        manifest,
        lock,
        &preview.manifest,
        &preview.lock,
    ] {
        field(value);
    }
    for (name, (current, target)) in selected {
        field(name);
        field(current);
        field(target);
    }
    Some(OriginalPinsProjection {
        preview,
        repeat_pins: repeat.pins,
        projection_sha256: format!("{:x}", digest.finalize()),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    schema: u8,
    manifest: String,
    lock: String,
    config: String,
    candidate_manifest: String,
    candidate_lock: String,
}

/// Evidence of consistency with the supplied inputs only. No registry trust,
/// release authorization or proof of how the original files were obtained.
#[derive(serde::Serialize)]
pub struct Consistency {
    pub schema: u8,
    pub pins: usize,
    pub excluded_declarations: usize,
    pub repeat_pins: usize,
    pub full_config_supported: bool,
}

pub(super) fn consistency(
    input: impl Read,
    project: Projection,
    selected: bool,
) -> Option<Consistency> {
    check(envelope(input)?, project, selected).map(|(report, _)| report)
}

fn check(
    candidate: Candidate,
    project: Projection,
    selected: bool,
) -> Option<(Consistency, Candidate)> {
    let Candidate {
        schema,
        manifest,
        lock,
        config,
        candidate_manifest,
        candidate_lock,
    } = candidate;
    if schema != 1 {
        return None;
    }
    let (pins, excluded_declarations) = {
        let expected = project_policy(&manifest, &lock, &config, project, selected)?;
        if expected.preview.pins == 0
            || expected.preview.manifest != candidate_manifest
            || expected.preview.lock != candidate_lock
        {
            return None;
        }
        (
            expected.preview.pins,
            expected.excluded_declarations.unwrap_or_default(),
        )
    };
    // Re-evaluate the policy and graph after applying the proposed changes.
    // Exact pins are still checked, including the unmodified sibling records.
    let repeat = project_policy(
        &candidate_manifest,
        &candidate_lock,
        &config,
        project,
        selected,
    )?;
    if repeat.preview.pins != 0
        || repeat.preview.manifest != candidate_manifest
        || repeat.preview.lock != candidate_lock
        || repeat.excluded_declarations.unwrap_or_default() != excluded_declarations
    {
        return None;
    }
    Some((
        Consistency {
            schema,
            pins,
            excluded_declarations,
            repeat_pins: repeat.preview.pins,
            full_config_supported: false,
        },
        Candidate {
            schema,
            manifest,
            lock,
            config,
            candidate_manifest,
            candidate_lock,
        },
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeadCandidate {
    schema: u8,
    candidate_manifest: String,
    candidate_lock: String,
}

pub(super) fn committed(
    input: impl Read,
    project: Projection,
    selected: bool,
    base: &str,
    filename: &str,
) -> Option<Consistency> {
    verified_pair(input, project, selected, base, filename).map(|(report, _)| report)
}

fn verified_pair(
    input: impl Read,
    project: Projection,
    selected: bool,
    base: &str,
    filename: &str,
) -> Option<(Consistency, Candidate)> {
    let HeadCandidate {
        schema,
        candidate_manifest,
        candidate_lock,
    } = envelope(input)?;
    if schema != 1 {
        return None;
    }
    let (manifest, lock, config) = crate::git::pin_inputs(base, filename)?;
    let value = super::parse(&manifest).ok()?;
    let root = value.as_object()?;
    if [
        "renovate",
        "workspaces",
        "catalog",
        "catalogs",
        "devEngines",
    ]
    .iter()
    .any(|key| root.contains_key(*key))
    {
        return None;
    }
    drop(value);
    let verified = check(
        Candidate {
            schema,
            manifest,
            lock,
            config,
            candidate_manifest,
            candidate_lock,
        },
        project,
        selected,
    )?;
    crate::git::pin_head(base)?;
    Some(verified)
}

/// Only this module can construct a review proof. Both filenames are fixed
/// by the trusted manager, and both outputs were independently reconstructed.
pub(crate) struct ReviewedPins {
    base: String,
    originals: std::collections::BTreeMap<String, String>,
    candidates: std::collections::BTreeMap<String, String>,
}

impl ReviewedPins {
    pub(crate) fn base(&self) -> &str {
        &self.base
    }
    pub(crate) fn originals(&self) -> &std::collections::BTreeMap<String, String> {
        &self.originals
    }
    pub(crate) fn candidates(&self) -> &std::collections::BTreeMap<String, String> {
        &self.candidates
    }
}

pub(super) fn review_branch(
    input: impl Read,
    project: Projection,
    selected: bool,
    base: &str,
    filename: &str,
    expected: &str,
) -> Option<crate::git::Published> {
    use sha2::{Digest, Sha256};
    if expected.len() != 64
        || !expected
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    let (_, pair) = verified_pair(input, project, selected, base, filename)?;
    let mut digest = Sha256::new();
    for field in [
        "renovo-dev-pins-v1",
        filename,
        if selected { "selected" } else { "all" },
        base,
        &pair.config,
        &pair.manifest,
        &pair.lock,
        &pair.candidate_manifest,
        &pair.candidate_lock,
    ] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    if format!("{:x}", digest.finalize()) != expected {
        return None;
    }
    let files = |manifest, lock| {
        std::collections::BTreeMap::from([
            ("package.json".to_owned(), manifest),
            (filename.to_owned(), lock),
        ])
    };
    let proof = ReviewedPins {
        base: base.into(),
        originals: files(pair.manifest, pair.lock),
        candidates: files(pair.candidate_manifest, pair.candidate_lock),
    };
    crate::git::create_pin_branch(&proof).ok()
}

#[cfg(test)]
mod tests {
    use super::{Candidate, HeadCandidate, PolicyRequest, Request, envelope, rewrite_bounded};

    #[test]
    fn all_inspection_and_candidate_envelopes_require_named_fields() {
        assert!(envelope::<Request>(br#"[1,"a","b"]"#.as_slice()).is_none());
        assert!(envelope::<PolicyRequest>(br#"[1,"a","b","c"]"#.as_slice()).is_none());
        assert!(envelope::<Candidate>(br#"[1,"a","b","c","d","e"]"#.as_slice()).is_none());
        assert!(envelope::<HeadCandidate>(br#"[1,"a","b"]"#.as_slice()).is_none());
        for invalid in [
            r#"{"schema":1,"manifest":"a","m\u0061nifest":"b","lock":"c"}"#,
            r#"{"schema":1,"manifest":"a","lock":"b"} null"#,
        ] {
            assert!(envelope::<Request>(invalid.as_bytes()).is_none());
        }
    }

    #[test]
    fn wire_budget_includes_trailing_whitespace() {
        use std::io::Read;
        let data = br#"{"schema":1,"manifest":"m","lock":"l"}"#;
        let limit = 16 * 1024 * 1024 - data.len() as u64;
        let stream = |n| data.as_slice().chain(std::io::repeat(b' ').take(n));
        assert!(envelope::<Request>(stream(limit)).is_some());
        assert!(envelope::<Request>(stream(limit + 1)).is_none());
    }

    #[test]
    fn batch_limits_apply_to_final_size_and_original_offsets() {
        let source = "a -- aaa -- a";
        let edits = || vec![(&source[5..8], "b"), (&source[..1], "ccccc")];
        let expected = "ccccc -- b -- a";
        let output = rewrite_bounded(source, edits(), expected.len()).unwrap();
        assert_eq!(output, expected);
        assert!(rewrite_bounded(source, edits(), expected.len() - 1).is_none());
        let overlap = vec![(&source[5..8], "a"), (&source[6..7], "b")];
        assert!(rewrite_bounded(source, overlap, source.len()).is_none());
    }
}

#[cfg(test)]
mod original_source_pin_tests {
    use super::OriginalPinsProjection;
    use base64::{Engine, engine::general_purpose::STANDARD};

    const YARN_MANIFEST: &str =
        r#"{"description":"^1.0.0","devDependencies":{"alpha":"^1.0.0","extra":"~0.1.0"}}"#;
    const PNPM_MANIFEST: &str = r#"{"description":"^1.0.0","devDependencies":{"alpha":"^1.0.0","extra":"~0.1.0"},"packageManager":"pnpm@12.26.0"}"#;
    const CONFIG: &str = r#"{"extends":["config:best-practices"]}"#;
    const EXCLUDED: &str = r#"{"extends":["config:best-practices"],"packageRules":[{"matchDepNames":["alpha"],"rangeStrategy":"bump"}]}"#;
    const TOOL: &str = "---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: 12.26.0\n        version: 12.26.0\n\npackages:\n\n  pnpm@12.26.0:\n    hasBin: true\n\nsnapshots:\n\n  pnpm@12.26.0: {}\n\n---\n";

    fn yarn() -> String {
        let hash = STANDARD.encode([42; 64]);
        let fragment = "ab".repeat(20);
        format!(
            "# Example lockfile\n# yarn lockfile v1\n\nalpha@^1.0.0:\n  version \"1.2.3\"\n  resolved \"https://registry.yarnpkg.com/alpha/-/alpha-1.2.3.tgz#{fragment}\"\n  integrity sha512-{hash}\n\nextra@~0.1.0:\n  version \"0.1.3\"\n  resolved \"https://registry.yarnpkg.com/extra/-/extra-0.1.3.tgz#{fragment}\"\n  integrity sha512-{hash}\n"
        )
    }

    fn pnpm() -> String {
        let hash = STANDARD.encode([42; 64]);
        format!(
            "{TOOL}lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n  .:\n    devDependencies:\n      alpha:\n        specifier: ^1.0.0\n        version: 1.2.3\n      extra:\n        specifier: ~0.1.0\n        version: 0.1.3\n\npackages:\n\n  alpha@1.2.3:\n    resolution: {{integrity: sha512-{hash}}}\n\n  extra@0.1.3:\n    resolution: {{integrity: sha512-{hash}}}\n\nsnapshots:\n\n  alpha@1.2.3: {{}}\n\n  extra@0.1.3: {{}}\n"
        )
    }

    fn check(
        projection: &OriginalPinsProjection,
        manifest: &str,
        expected_lock: &str,
        pins: usize,
    ) {
        assert_eq!(projection.manifest(), manifest);
        assert_eq!(projection.lock(), expected_lock);
        assert_eq!(projection.pins(), pins);
        assert_eq!(projection.repeat_pins(), 0);
        assert_eq!(projection.projection_sha256().len(), 64);
    }

    #[test]
    fn source_selected_members_are_exact_complete_and_bind_raw_graph() {
        let selected = [("alpha".into(), "^1.0.0".into(), "1.2.3".into())];
        type Project = fn(
            &str,
            &str,
            &str,
            &[(String, String, String)],
            &str,
        ) -> Result<OriginalPinsProjection, &'static str>;
        for (manifest, lock, function, expected_lock) in [
            (
                YARN_MANIFEST,
                yarn(),
                crate::lockfile::yarn::pins::reviewed_original_pins as Project,
                yarn().replace("alpha@^1.0.0", "alpha@1.2.3"),
            ),
            (
                PNPM_MANIFEST,
                pnpm(),
                crate::lockfile::pnpm::pins::reviewed_original_pins as Project,
                pnpm().replace("specifier: ^1.0.0", "specifier: 1.2.3"),
            ),
        ] {
            let candidate = manifest.replace(r#""alpha":"^1.0.0""#, r#""alpha":"1.2.3""#);
            let first = function(manifest, &lock, CONFIG, &selected, &candidate).unwrap();
            check(&first, &candidate, &expected_lock, 1);
            let repeat = function(manifest, &lock, CONFIG, &selected, &candidate).unwrap();
            assert_eq!(first.projection_sha256(), repeat.projection_sha256());
            let two = [
                selected[0].clone(),
                ("extra".into(), "~0.1.0".into(), "0.1.3".into()),
            ];
            let both_candidate = candidate.replace("~0.1.0", "0.1.3");
            let both = function(manifest, &lock, CONFIG, &two, &both_candidate).unwrap();
            let reversed = [two[1].clone(), two[0].clone()];
            assert_eq!(
                both.projection_sha256(),
                function(manifest, &lock, CONFIG, &reversed, &both_candidate)
                    .unwrap()
                    .projection_sha256()
            );
            assert_ne!(first.projection_sha256(), both.projection_sha256());
            assert!(function(manifest, &lock, EXCLUDED, &selected, &candidate).is_err());
            assert!(
                function(
                    manifest,
                    &lock,
                    CONFIG,
                    &selected,
                    &format!("{candidate}\n")
                )
                .is_err()
            );
            assert!(function(manifest, &lock, CONFIG, &selected, &both_candidate).is_err());
            assert!(
                function(
                    manifest,
                    &lock,
                    CONFIG,
                    &[selected[0].clone(), selected[0].clone()],
                    &candidate
                )
                .is_err()
            );
            let wrong = [("alpha".into(), "^1.0.0".into(), "1.3.0".into())];
            assert!(
                function(
                    manifest,
                    &lock,
                    CONFIG,
                    &wrong,
                    &candidate.replace("1.2.3", "1.3.0")
                )
                .is_err()
            );
        }
    }
}
