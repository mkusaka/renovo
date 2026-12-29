//! One selector byte followed by a field value or complete JSON document.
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

pub fn check(input: &[u8]) {
    if input.len() > 8192 {
        return;
    }
    let Some((&selector, data)) = input.split_first() else {
        return;
    };
    let Ok(value) = std::str::from_utf8(data) else {
        return;
    };
    let value = value.strip_suffix('\n').unwrap_or(value);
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
