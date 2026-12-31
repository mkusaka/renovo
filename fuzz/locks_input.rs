//! One selector byte followed by a field value, manifest or lockfile.
//! Only synthetic data and in-memory verification are used here.
use renovo::{
    Dependency, Group, Update,
    lockfile::{
        batch::{self, Payload, Release},
        shared::{self, Review},
    },
    publish,
};
use std::collections::{BTreeMap, BTreeSet};

#[path = "receipt_inputs.rs"]
mod receipt_inputs;

type Files = BTreeMap<String, String>;
const FILE: &str = "web/package.json";
const MEMBER: &str = "api/package.json";
const REV: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH: &str = "sha512-cVEuCCl7XipQJG+ived8cCVf31cSmb5XZ4R16Kd+8Y8OSxfqy6YZ4zN6O5cHKa9+t7yFksgiurR3yXus+pysHA==";
const URL: &str = "https://registry.npmjs.org/demo/-/demo-1.1.0.tgz";
const DATA: &str = "H4sIc3ludGhldGljIHNhbXBsZQ==";

fn document(seed: &'static str) -> &'static str {
    seed[1..].trim_end()
}

fn update(file: &str) -> Update {
    Update {
        dep: Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            file: file.into(),
            name: "demo".into(),
            current: "1.0.0".into(),
        },
        next: "1.1.0".into(),
    }
}

fn grant(file: &str) -> Release {
    Release::Npm {
        file: file.into(),
        package: "demo".into(),
        version: "1.1.0".into(),
        resolved: URL.into(),
        integrity: HASH.into(),
    }
}

fn patch(group: &Group, files: &Files) -> publish::VerifiedPatch {
    let changes = publish::reconstruct(group, files).expect("fixed synthetic manifest edit");
    publish::validate(group, files, &changes, REV, REV).expect("fixed synthetic patch")
}

fn graph(selector: u8, value: &str) {
    use renovo::lockfile::{bun, yarn};
    let fixed = document(include_str!("seeds/locks/graph_manifest"));
    let manifest = if selector == b'G' { value } else { fixed };
    if selector != b'B' {
        let seed = document(include_str!("seeds/locks/yarn"));
        let lock = if selector == b'Y' { value } else { seed };
        let result = yarn::verify(manifest, lock);
        if lock == seed && manifest == fixed {
            let r = result.as_ref().expect("synthetic Yarn cycle");
            assert_eq!((r.direct, r.records, r.selectors, r.edges), (1, 2, 3, 2));
        }
        if let Ok(r) = result {
            assert_eq!(r.schema, 1);
            assert_eq!(r.records, r.sha512_fields + r.legacy_sha1_fields);
            assert!(r.records <= r.selectors && r.selectors <= r.direct + r.edges);
            assert!(r.wildcard_peers <= r.direct);
        }
    }
    if selector != b'Y' {
        let seed = document(include_str!("seeds/locks/bun"));
        let lock = if selector == b'B' { value } else { seed };
        let result = bun::verify(manifest, lock);
        if lock == seed && manifest == fixed {
            let r = result.as_ref().expect("synthetic Bun cycle");
            assert_eq!(
                (r.direct, r.records, r.nested, r.absent_optional_peers),
                (1, 2, 1, 1)
            );
        }
        if let Ok(r) = result {
            assert_eq!(r.schema, 1);
            assert_eq!(r.records, r.sha512_fields);
            assert!(r.direct + r.nested <= r.records);
            assert!(r.install_script_flags <= r.records);
            assert!(r.absent_optional_peers <= r.peer_edges);
            assert!(
                r.records + r.absent_optional_peers
                    <= r.direct + r.edges + r.optional_edges + r.peer_edges
            );
        }
    }
}

fn pnpm(selector: u8, value: &str) {
    use renovo::lockfile::{pnpm, shared::Archive};
    const MANIFEST: &str = "package.json";
    const LOCK: &str = "pnpm-lock.yaml";
    let manifest = document(include_str!("seeds/locks/graph_manifest"));
    let original = &include_str!("seeds/locks/pnpm")[1..];
    let lock = if selector == b'P' { value } else { original };
    let data = if selector == b'A' {
        value.strip_suffix('\n').unwrap_or(value)
    } else {
        DATA
    };
    let archive = Archive {
        package: "demo".into(),
        tgz_base64: data.into(),
    };
    let group = Group {
        name: "synthetic".into(),
        updates: vec![update(MANIFEST)],
    };
    let files = Files::from([
        (MANIFEST.into(), manifest.into()),
        (LOCK.into(), lock.into()),
    ]);
    let result = pnpm::propose(&group, &files, &[grant(MANIFEST)], &[archive]);
    if lock == original {
        assert_eq!(result.is_ok(), data == DATA);
    }
    if let Ok(patch) = result {
        let dedupe = "  dedupePeers: true\n";
        let mut expected = original
            .replace("1.0.0", "1.1.0")
            .replace(&format!("sha512-{}==", "A".repeat(86)), HASH);
        assert_eq!(patch.len(), 2);
        assert_eq!(patch[MANIFEST], manifest.replace("1.0.0", "1.1.0"));
        if lock.contains(dedupe) {
            expected = expected.replace("  excludeLinks", &format!("{dedupe}  excludeLinks"));
        }
        assert_eq!(patch[LOCK], expected);
        assert!(pnpm::propose(&group, &files, &[grant(MANIFEST)], &[]).is_err());
    }
}

fn preview_pins(yarn: bool, input: &[u8]) {
    use renovo::lockfile::{pnpm, yarn};
    let project = |request: &[u8]| {
        if yarn {
            yarn::pins::preview(request)
        } else {
            pnpm::pins::preview(request)
        }
    };
    let Ok(first) = project(input) else {
        return;
    };
    assert_eq!(first.schema, 1);
    let replay = serde_json::to_vec(&serde_json::json!({
        "schema": 1,
        "manifest": first.manifest,
        "lock": first.lock,
    }))
    .unwrap();
    let second = project(&replay).expect("a successful pin preview must remain valid");
    assert_eq!(second.pins, 0);
    assert_eq!(first.manifest, second.manifest);
    assert_eq!(first.lock, second.lock);
}

pub fn check(input: &[u8]) {
    if input.len() > 8192 {
        return;
    }
    let Some((&selector, data)) = input.split_first() else {
        return;
    };
    if matches!(selector, b'S' | b'T' | b'F') {
        return receipt_inputs::check(selector, data);
    }
    if matches!(selector, b'N' | b'C') {
        return nuget(data);
    }
    if matches!(selector, b'J' | b'K') {
        return preview_pins(selector == b'J', data);
    }
    let Ok(value) = std::str::from_utf8(data) else {
        return;
    };
    // The pnpm grammar requires the exact original trailing newline.
    if matches!(selector, b'P' | b'A') {
        return pnpm(selector, value);
    }
    let value = value.strip_suffix('\n').unwrap_or(value);
    if matches!(selector, b'G' | b'Y' | b'B') {
        return graph(selector, value);
    }
    let mut group = Group {
        name: "synthetic".into(),
        updates: vec![update(FILE)],
    };
    let mut web = Files::from([(
        FILE.into(),
        r#"{"name":"web","version":"0.1.0","dependencies":{"demo":"1.0.0"}}"#.into(),
    )]);
    match selector {
        b'w' | b'r' | b's' => {
            let lock = "package-lock.json";
            let target = document(include_str!("seeds/locks/workspace"));
            let root = document(include_str!("seeds/locks/root"));
            group.updates.push(update(MEMBER));
            web.insert(MEMBER.into(), web[FILE].replace("web", "api"));
            web.insert(lock.into(), target.replace("1.1.0", "1.0.0"));
            web.insert(
                "package.json".into(),
                if selector == b'r' { value } else { root }.into(),
            );
            let manifests = patch(&group, &web);
            let candidates = Files::from([(
                lock.into(),
                if selector == b'w' { value } else { target }.into(),
            )]);
            let grants = [
                grant(FILE),
                grant(if selector == b's' { value } else { MEMBER }),
            ];
            let members = BTreeSet::from([FILE.into(), MEMBER.into()]);
            let review = Review {
                root: "package.json",
                members: &members,
                snapshot: &web,
                revision: REV,
            };
            let validate = || shared::validate(&review, &group, &candidates, &grants, &manifests);
            let outcome = validate();
            assert_eq!(outcome, validate());
            if selector == b's' {
                assert_eq!(outcome.is_ok(), value == MEMBER);
            }
            if (selector == b'w' && value == target) || (selector == b'r' && value == root) {
                outcome.unwrap();
            }
        }
        _ => {
            let target = document(include_str!("seeds/locks/batch"));
            let lock = "web/package-lock.json";
            web.insert(lock.into(), target.replace("1.1.0", "1.0.0"));
            let manifests = patch(&group, &web);
            let mut payload = Payload {
                manager: "npm".into(),
                file: FILE.into(),
                package: "demo".into(),
                version: "1.1.0".into(),
                data_base64: DATA.into(),
            };
            let mut trusted = grant(FILE);
            let Release::Npm {
                resolved,
                integrity,
                ..
            } = &mut trusted
            else {
                unreachable!()
            };
            let field = match selector {
                b'p' => Some(&mut payload.data_base64),
                b'm' => Some(&mut payload.manager),
                b'n' => Some(&mut payload.package),
                b'f' => Some(&mut payload.file),
                b'v' => Some(&mut payload.version),
                b'i' => Some(integrity),
                b'u' => Some(resolved),
                _ => None,
            };
            let mut expected = true;
            if let Some(slot) = field {
                expected = slot == value;
                *slot = value.into();
            }
            let revision = if selector == b'h' { value } else { REV };
            let candidate = if selector == b'b' { value } else { target };
            let files = Files::from([(lock.into(), candidate.into())]);
            let grants = [trusted];
            let payloads = [payload];
            let result = batch::validate_archived(
                &group, &web, &files, &grants, &manifests, revision, &payloads,
            );
            if candidate == target {
                assert_eq!(result.is_ok(), expected && revision == REV);
            }
            if let Ok(locks) = result {
                assert_eq!(locks.files(), &files);
                assert_eq!(locks.revision(), REV);
                assert_eq!(locks.manifests().files(), manifests.files());
                let incomplete = Files::new();
                assert!(
                    batch::validate_archived(
                        &group,
                        &web,
                        &incomplete,
                        &grants,
                        &manifests,
                        revision,
                        &payloads
                    )
                    .is_err()
                );
            }
        }
    }
}

fn nuget(data: &[u8]) {
    use renovo::lockfile::nuget::verify;
    let Ok(patch) = verify(data, "leaf", REV) else {
        return;
    };
    assert_eq!(verify(data, "leaf", REV).unwrap(), patch);
    assert!(verify(data, "other", REV).is_err());
    assert!(verify(data, "leaf", "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").is_err());
    let mut request: serde_json::Value = serde_json::from_slice(data).unwrap();
    let replacement = patch.as_object().unwrap();
    assert_eq!(replacement.len(), 2);
    for (path, value) in replacement {
        assert!(value.is_string());
        assert!(request["files"].as_object().unwrap().contains_key(path));
        assert!(!path.ends_with("Directory.Build.props"));
        assert_ne!(&request["files"][path.as_str()], value);
    }
    request["trusted"][0]["leaf"] = serde_json::json!(false);
    assert!(verify(&serde_json::to_vec(&request).unwrap(), "leaf", REV).is_err());
    request["trusted"][0]["leaf"] = serde_json::json!(true);
    for (path, value) in replacement {
        request["files"][path.as_str()] = value.clone();
    }
    assert!(verify(&serde_json::to_vec(&request).unwrap(), "leaf", REV).is_err());
}
