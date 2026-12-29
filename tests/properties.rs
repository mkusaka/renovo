//! Bounded deterministic properties. All permutations run on every invocation.
use renovo::{
    planner::plan_with_diagnostics,
    providers::{edit, extract},
};
use std::collections::BTreeMap;

const CONFIG: &str = "{separateMajorMinor:false,separateMinorPatch:false}";

#[test]
fn maximum_stable_update_is_order_independent_and_idempotent() -> Result<(), String> {
    // Include decimal-width boundaries so lexical ordering cannot pass by accident.
    for major in [0, 1, 9] {
        for minor in [0, 9, 99] {
            for patch in [0, 9, 99] {
                for prefix in ["", "^", "~"] {
                    let current = format!("{major}.{minor}.{patch}");
                    let content = format!(r#"{{"dependencies":{{"widget":"{prefix}{current}"}}}}"#);
                    let deps = extract("package.json", &content)?;
                    assert_eq!(deps.len(), 1);
                    let stable = [
                        (major, minor, patch + 1),
                        (major, minor + 1, 0),
                        (major + 1, 0, 0),
                    ];
                    // Vary the eligible maximum from a patch to a major update.
                    for count in 1..=stable.len() {
                        let (a, b, c) = stable[count - 1];
                        let expected = format!("{prefix}{a}.{b}.{c}");
                        let mut candidates: Vec<_> = stable[..count]
                            .iter()
                            .map(|(a, b, c)| format!("{a}.{b}.{c}"))
                            .collect();
                        candidates.push(format!("{}.0.0-rc.1", major + 2));
                        let mut baseline = None;
                        for order in permutations(&mut candidates) {
                            let mut entries =
                                vec![current.clone(), "invalid".into(), "0.0.0".into()];
                            entries.extend(order);
                            entries.push(format!("v{major}.{minor}.{}", patch + 1));
                            let releases = BTreeMap::from([("npm:widget".to_string(), entries)]);
                            let (groups, warnings) =
                                plan_with_diagnostics(CONFIG, &deps, &releases)?;
                            assert!(warnings.is_empty());
                            assert_eq!(groups.len(), 1);
                            assert_eq!(groups[0].updates.len(), 1);
                            let update = &groups[0].updates[0];
                            assert_eq!(update.next, expected);
                            let output = edit(&content, update)?;
                            let after = extract("package.json", &output)?;
                            assert_eq!(after.len(), 1);
                            assert_eq!(after[0].current, expected);
                            let (second, warnings) =
                                plan_with_diagnostics(CONFIG, &after, &releases)?;
                            assert!(warnings.is_empty() && second.is_empty());
                            if let Some(first) = &baseline {
                                assert_eq!(first, &groups);
                            } else {
                                baseline = Some(groups);
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn permutations(values: &mut [String]) -> Vec<Vec<String>> {
    fn visit(values: &mut [String], from: usize, results: &mut Vec<Vec<String>>) {
        if from == values.len() {
            results.push(values.to_vec());
            return;
        }
        for i in from..values.len() {
            values.swap(from, i);
            visit(values, from + 1, results);
            values.swap(from, i);
        }
    }
    let mut results = Vec::new();
    visit(values, 0, &mut results);
    results
}
