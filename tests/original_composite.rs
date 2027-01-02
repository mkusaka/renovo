//! Exercise the finite-catalog CLI on the two original npm roots.
//! Versions and publication times above the locks are the synthetic scenarios
//! from scripts/best_practices_composite_oracle.py, not registry observations.
#[path = "support/ordinary_review_cli.rs"]
mod cli;

use serde_json::{Value, json};
use std::collections::BTreeMap;

const ORIGINAL: &[u8] = include_bytes!("support/original_complete_tree_cases.json");
const OBSERVED: &[u8] = include_bytes!("support/original_joint_source_cases.json");
const NOW: u64 = 1_798_761_600;

struct Profile {
    name: &'static str,
    age: u64,
    group: &'static str,
    slug: &'static str,
    automerge: bool,
    prefix: &'static str,
    ordinary_count: usize,
    targets: [Target; 2],
}

struct Target {
    name: &'static str,
    patch: &'static str,
    higher_patch: &'static str,
    minor: &'static str,
    major: &'static str,
    major_branch: &'static str,
}

const ESLINT: Profile = Profile {
    name: "eslint-plugin-with-tsc-error",
    age: 3 * 86_400 + 1_800,
    group: "all non-major dependencies",
    slug: "all-minor-patch",
    automerge: false,
    prefix: "^",
    ordinary_count: 14,
    targets: [
        Target {
            name: "compare-versions",
            patch: "3.6.1",
            higher_patch: "3.6.2",
            minor: "3.7.0",
            major: "4.0.0",
            major_branch: "renovate/compare-versions-4.x",
        },
        Target {
            name: "tslib",
            patch: "2.2.1",
            higher_patch: "2.2.2",
            minor: "2.3.0",
            major: "3.0.0",
            major_branch: "renovate/tslib-3.x",
        },
    ],
};
const PI: Profile = Profile {
    name: "pi-speed-mode",
    age: 7 * 86_400 + 1_800,
    group: "npm non-major development dependencies",
    slug: "npm-non-major-development-dependencies",
    automerge: true,
    prefix: "",
    ordinary_count: 5,
    targets: [
        Target {
            name: "oxfmt",
            patch: "0.81.1",
            higher_patch: "0.81.2",
            minor: "0.82.0",
            major: "1.0.0",
            major_branch: "renovate/oxfmt-1.x",
        },
        Target {
            name: "oxlint",
            patch: "1.96.1",
            higher_patch: "1.96.2",
            minor: "1.97.0",
            major: "2.0.0",
            major_branch: "renovate/major-oxlint-monorepo",
        },
    ],
};

// Each entry fixes both the age of the release and its expected outcome in
// its own bucket. In particular, the boundary winner is still eligible if
// superseded, and a missing time is distinct from a known, too-recent one.
#[derive(Clone, Copy)]
enum Mark {
    Winner,
    Superseded,
    OlderWinner,
    Pending,
    Missing,
}
use Mark::{Missing, OlderWinner, Pending, Superseded, Winner};

impl Mark {
    fn published(self, boundary: u64) -> Option<u64> {
        match self {
            Winner | Superseded => Some(boundary),
            OlderWinner => Some(boundary - 1),
            Pending => Some(boundary + 1),
            Missing => None,
        }
    }
}

struct Case {
    name: &'static str,
    first: [Mark; 2],
    higher: [Mark; 2],
    major: Option<Mark>,
}

impl Case {
    const fn new(
        name: &'static str,
        first: [Mark; 2],
        higher: [Mark; 2],
        major: Option<Mark>,
    ) -> Self {
        Self {
            name,
            first,
            higher,
            major,
        }
    }

    fn advances(&self, i: usize, target: &Target) -> Vec<(&'static str, &'static str, Mark)> {
        let mut rows = vec![("patch", target.patch, self.first[i])];
        if let Some(mark) = self.major {
            rows.push(("minor", target.minor, self.higher[i]));
            rows.push(("major", target.major, mark));
        } else {
            rows.push(("patch", target.higher_patch, self.higher[i]));
        }
        rows
    }
}

const PATCH_CASES: [Case; 5] = [
    Case::new("at_boundary", [Winner; 2], [Pending; 2], None),
    Case::new("higher_eligible", [Superseded; 2], [OlderWinner; 2], None),
    Case::new("missing_higher", [Winner; 2], [Missing; 2], None),
    Case::new("all_pending", [Pending; 2], [Missing; 2], None),
    Case::new("one_pending", [Winner, Pending], [Pending; 2], None),
];

const MIXED_CASES: [Case; 5] = [
    Case::new("mixed_patch_wins", [Winner; 2], [Pending; 2], Some(Winner)),
    Case::new(
        "mixed_minor_wins",
        [Superseded; 2],
        [OlderWinner; 2],
        Some(Winner),
    ),
    Case::new(
        "mixed_split",
        [Superseded, Winner],
        [OlderWinner, Pending],
        Some(Winner),
    ),
    Case::new(
        "mixed_major_pending",
        [Superseded; 2],
        [OlderWinner; 2],
        Some(Pending),
    ),
    Case::new(
        "mixed_nonmajor_pending",
        [Pending; 2],
        [Pending; 2],
        Some(Winner),
    ),
];

const PATCH: &str = "ordinary_patch";
const NON_MAJOR: &str = "ordinary_non_major";
const MAJOR: &str = "ordinary_major";
const SEPARATE: &str = "ordinary_separate_buckets";

fn base_request(profile: &Profile, scope: &str) -> (Value, Vec<Value>) {
    assert_eq!(
        cli::sha(ORIGINAL),
        "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
    );
    assert_eq!(
        cli::sha(OBSERVED),
        "820b47f286f98765eb9532a2c1238ea04536394d46325fef0cd0d928f54024e8"
    );
    let fixed: Value = serde_json::from_slice(ORIGINAL).unwrap();
    let joint: Value = serde_json::from_slice(OBSERVED).unwrap();
    let source = &fixed["projects"][profile.name];
    let observed = &joint["projects"][profile.name];
    let current = &observed["cases"][0];
    assert_eq!(current["scenario"], "current_only");
    let mut inventory = Vec::new();
    let mut declarations = Vec::new();
    for row in observed["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["lane"] == "ordinary")
    {
        let response = current["responses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"]["datasource"] == "npm" && r["key"]["package_name"] == row["name"])
            .unwrap();
        let release = &response["response"]["response"]["raw_releases"][0];
        assert_eq!(release["version"], row["locked"]);
        assert_eq!(release["published"], NOW - 1_000_000);
        inventory.push(row.clone());
        declarations.push(json!({
            "dep_name": row["name"], "dep_type": row["dep_type"], "current_version": row["locked"],
            "source": response["source"],
            "releases": [{"version": release["version"], "published": release["published"]}]
        }));
    }
    assert_eq!(inventory.len(), profile.ordinary_count);
    let mut q = json!({
        "schema": 1, "profile": source["profile"], "trusted": source["trusted"]["policy"],
        "observed": {"basis": source["profile"]["basis"], "origin":"synthetic_finite",
            "now": NOW, "declarations": declarations}
    });
    q["profile"]["recommended_groups"] = fixed["recommended_groups"].clone();
    q["trusted"]["allowed_options"] = json!(["yarnDedupeHighest"]);
    if scope != PATCH {
        q["scope"] = json!(scope);
    }
    (q, inventory)
}

fn inspect(profile: &Profile, scope: &str, case: &Case, mut q: Value) -> Value {
    for (i, target) in profile.targets.iter().enumerate() {
        let row = q["observed"]["declarations"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r["dep_name"] == target.name)
            .unwrap();
        for (_, version, mark) in case.advances(i, target) {
            row["releases"].as_array_mut().unwrap().push(json!({
                "version": version, "published": mark.published(NOW - profile.age)
            }));
        }
    }
    let r = cli::inspect("inspect-best-practices-composite", &q);
    assert_eq!(r["basis"], q["profile"]["basis"]);
    assert_eq!(r["origin"], "synthetic_finite");
    assert_eq!(r["now"], NOW);
    assert_eq!(r["scope"], scope);
    assert_eq!(r["finite_scope_complete"], true);
    for (name, field) in [
        (PATCH, "finite_ordinary_patch_scope_complete"),
        (NON_MAJOR, "finite_ordinary_non_major_scope_complete"),
        (MAJOR, "finite_ordinary_major_scope_complete"),
        (SEPARATE, "finite_separate_buckets_scope_complete"),
    ] {
        assert_eq!(r[field], scope == name, "{field}");
    }
    for flag in [
        "executable",
        "registry_availability_verified",
        "full_config_supported",
        "full_repository_plan",
        "artifact_complete",
    ] {
        assert_eq!(r[flag], false, "{flag}");
    }
    r
}

type Expected = BTreeMap<String, Vec<Value>>;

fn selection_status(scope: &str) -> &'static str {
    match scope {
        PATCH => "selected_in_finite_patch_scope",
        NON_MAJOR => "selected_in_finite_non_major_scope",
        MAJOR => "selected_in_finite_major_scope",
        SEPARATE => "selected_in_finite_separate_buckets_scope",
        _ => unreachable!(),
    }
}

fn check_advances(
    profile: &Profile,
    scope: &str,
    case: &Case,
    source: &Value,
    row: &Value,
    groups: &mut Expected,
) {
    let candidates = row["candidates"].as_array().unwrap();
    let Some((i, target)) = profile
        .targets
        .iter()
        .enumerate()
        .find(|(_, t)| source["name"] == t.name)
    else {
        assert_eq!(candidates.len(), 1);
        return;
    };
    let advances = case.advances(i, target);
    assert_eq!(candidates.len(), 1 + advances.len());
    let mut has_winner = false;
    for (kind, version, mark) in advances {
        let major = kind == "major";
        let c = candidates
            .iter()
            .find(|c| c["key"]["target"] == version)
            .unwrap();
        assert_eq!(c["kind"], kind);
        assert_eq!(c["key"]["declaration"], row["key"]);
        assert_eq!(c["key"]["locked_version"], source["locked"]);
        assert_eq!(
            c["key"]["publication_timestamp"],
            json!(mark.published(NOW - profile.age))
        );
        let bucket = if major {
            "major"
        } else if scope == PATCH {
            "patch-only"
        } else {
            "non-major"
        };
        assert_eq!(c["review_bucket"], bucket);
        if (scope == NON_MAJOR && major) || (scope == MAJOR && !major) {
            let outside = if major {
                "outside_independent_major_scope"
            } else {
                "outside_independent_non_major_scope"
            };
            assert_eq!(c["status"], outside);
            for field in [
                "next_value",
                "group_name",
                "branch",
                "effective_age_seconds",
            ] {
                assert_eq!(c.get(field), Some(&Value::Null));
            }
            continue;
        }
        let next = format!("{}{version}", profile.prefix);
        let label = if !major {
            Some(profile.group)
        } else if target.name == "oxlint" {
            Some("oxlint monorepo")
        } else {
            None
        };
        assert_eq!(c["cover"]["candidate_complete"], true);
        assert_eq!(c["effective_age_seconds"], profile.age);
        assert_eq!(c["group_name"], json!(label));
        assert_eq!(c["next_value"], next);
        let name = if matches!(scope, MAJOR | SEPARATE) {
            let branch = if major {
                target.major_branch.to_owned()
            } else {
                format!("renovate/{}", profile.slug)
            };
            assert_eq!(c["branch"]["branch_name"], branch);
            assert_eq!(c["branch"]["candidate_group_name"], json!(label));
            branch
        } else {
            assert_eq!(c.get("branch"), Some(&Value::Null));
            profile.group.to_owned()
        };
        match mark {
            Pending | Missing => assert_eq!(c["status"], "age_pending"),
            Superseded => assert_eq!(c["status"], "eligible"),
            Winner | OlderWinner => {
                assert_eq!(c["status"], selection_status(scope));
                has_winner = true;
                groups.entry(name).or_default().push(json!([
                    target.name,
                    source["current_value"],
                    source["locked"],
                    version,
                    next
                ]));
            }
        }
    }
    assert_eq!(
        row["status"],
        if has_winner {
            selection_status(scope)
        } else {
            "pending_only"
        }
    );
}

fn check_declarations(
    profile: &Profile,
    scope: &str,
    case: &Case,
    input: &[Value],
    r: &Value,
) -> Expected {
    let mut groups = Expected::new();
    let mut remaining: BTreeMap<_, _> = input
        .iter()
        .map(|row| (row["name"].as_str().unwrap(), row))
        .collect();
    assert_eq!(remaining.len(), profile.ordinary_count);
    for row in r["declarations"].as_array().unwrap() {
        let key = &row["key"];
        if !matches!(
            key["dep_type"].as_str(),
            Some("dependencies" | "devDependencies")
        ) {
            assert_eq!(row["status"], "outside_ordinary_direct_scope");
            assert_eq!(row["candidates"], json!([]));
            continue;
        }
        let source = remaining.remove(key["dep_name"].as_str().unwrap()).unwrap();
        assert_eq!(key["dep_type"], source["dep_type"]);
        assert_eq!(key["dependency"]["current"], source["current_value"]);
        assert_eq!(row["locked_version"], source["locked"]);
        let locked = row["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["key"]["target"] == source["locked"])
            .unwrap();
        assert_eq!(locked["status"], "current_or_older");
        assert_eq!(locked["key"]["publication_timestamp"], NOW - 1_000_000);
        check_advances(profile, scope, case, source, row, &mut groups);
    }
    assert!(remaining.is_empty());
    groups
}

fn check_identity(profile: &Profile, scope: &str, g: &Value, members: &[Value]) {
    if !matches!(scope, MAJOR | SEPARATE) {
        assert!(g.get("branch_review").is_none());
        assert_eq!(g["effective_group_slug"], profile.slug);
        return;
    }
    let b = &g["branch_review"];
    let first = &members[0][0];
    let (label, slug, display) = if members.len() > 1 {
        (Some(profile.group), Some(profile.slug), Some(profile.group))
    } else if first == "oxlint" {
        (Some("oxlint monorepo"), Some("major-oxlint-monorepo"), None)
    } else {
        (None, None, None)
    };
    assert_eq!(b["branch_name"], g["group"]["name"]);
    assert_eq!(b["finite_branch_identity_complete"], true);
    assert_eq!(&b["first_member"], first);
    assert_eq!(b["minimum_group_size"], 1);
    assert_eq!(b["source_dashboard_approval"], false);
    assert_eq!(b["source_dashboard_pr_approval"], false);
    assert_eq!(b["source_automerge_all_members"], profile.automerge);
    assert_eq!(
        b["source_first_member_platform_automerge"],
        !profile.automerge
    );
    assert_eq!(b["candidate_group_name"], json!(label));
    assert_eq!(b["presentation_group_name"], json!(display));
    assert_eq!(b["source_group_slug"], json!(slug));
    assert_eq!(g["effective_group_slug"], json!(slug));
}

fn check_previews(profile: &Profile, scope: &str, g: &Value, members: &[Value]) {
    let complete = members.len() > 1 || matches!(scope, MAJOR | SEPARATE);
    assert_eq!(g["finite_membership_complete"], complete);
    for flag in [
        "artifact_complete",
        "branch_identity_complete",
        "executable",
    ] {
        assert_eq!(g[flag], false, "{flag}");
    }
    let table = &g["known_members_commit_table"];
    let post = &g["known_members_post_update"];
    assert_eq!(post["executable"], false);
    if profile.name == ESLINT.name {
        assert_eq!(post["branch_options"], json!(["yarnDedupeHighest"]));
        assert_eq!(table["rows"], members.len());
        let mut lines = table["table"].as_str().unwrap().lines().skip(2);
        for row in members {
            let fields: Vec<_> = lines
                .next()
                .unwrap()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            assert_eq!(json!(fields), json!(["npm", row[0], row[2], row[3]]));
        }
        assert_eq!(lines.next(), None);
    } else {
        assert_eq!(post["branch_options"], json!([]));
        assert_eq!(table["rows"], 0);
        assert_eq!(table["table"], Value::Null);
    }
    let merge = &g["merge_preview"];
    if !complete {
        assert!(merge.is_null());
    } else if profile.automerge {
        assert_eq!(merge["status"], "requested");
        assert_eq!(merge["mode"], "renovo_managed_pr");
    } else {
        assert_eq!(merge["status"], "member_opt_out");
        assert_eq!(merge["mode"], Value::Null);
    }
}

fn check_groups(profile: &Profile, scope: &str, mut expected: Expected, r: &Value) {
    for g in r["groups"].as_array().unwrap() {
        let name = g["group"]["name"].as_str().unwrap();
        let members = expected
            .remove(name)
            .unwrap_or_else(|| panic!("unexpected group {name}"));
        let actual = g["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                let key = &m["key"];
                json!([
                    key["declaration"]["dep_name"],
                    m["update"]["dep"]["current"],
                    key["locked_version"],
                    key["target"],
                    m["update"]["next"]
                ])
            })
            .collect::<Vec<_>>();
        assert_eq!(actual, members, "{name}");
        check_identity(profile, scope, g, &members);
        check_previews(profile, scope, g, &members);
    }
    assert!(expected.is_empty(), "missing groups: {expected:?}");
}

fn review(profile: &Profile, scope: &str, totals: (usize, usize)) {
    let (request, inventory) = base_request(profile, scope);
    let cases = if scope == PATCH {
        &PATCH_CASES
    } else {
        &MIXED_CASES
    };
    let mut counts = (0, 0);
    for case in cases {
        eprintln!("{} {scope} {}", profile.name, case.name);
        let r = inspect(profile, scope, case, request.clone());
        let groups = check_declarations(profile, scope, case, &inventory, &r);
        counts.0 += groups.values().map(Vec::len).sum::<usize>();
        counts.1 += groups.len();
        check_groups(profile, scope, groups, &r);
    }
    assert_eq!(counts, totals);
}

#[test]
fn yarn_default_patch_age_and_singleton() {
    review(&ESLINT, PATCH, (7, 4));
}
#[test]
fn pnpm_default_patch_age_and_singleton() {
    review(&PI, PATCH, (7, 4));
}
#[test]
fn yarn_shared_non_major_winners() {
    review(&ESLINT, NON_MAJOR, (8, 4));
}
#[test]
fn pnpm_shared_non_major_winners() {
    review(&PI, NON_MAJOR, (8, 4));
}
#[test]
fn yarn_major_singletons() {
    review(&ESLINT, MAJOR, (8, 8));
}
#[test]
fn pnpm_oxlint_major_branch_without_display_label() {
    review(&PI, MAJOR, (8, 8));
}
#[test]
fn yarn_independent_major_and_non_major_updates() {
    review(&ESLINT, SEPARATE, (16, 12));
}
#[test]
fn pnpm_independent_major_and_non_major_updates() {
    review(&PI, SEPARATE, (16, 12));
}
