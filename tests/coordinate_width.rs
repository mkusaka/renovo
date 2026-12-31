//! Canonical Maven/Gradle labels are actual release and timestamp identities.
use renovo::{
    Group,
    planner::{TimeContext, plan_with_files},
    providers, publish,
};
use std::collections::BTreeMap;

const LOOKUP: &str = "maven:example:fixture";
const NOW: u64 = 1_700_000_000;
type Files = BTreeMap<String, String>;

fn fixtures(current: &str) -> [(String, String, &'static str); 3] {
    [
        (
            "pom.xml".into(),
            format!(
                "<project><dependencies><dependency><groupId>example</groupId><artifactId>fixture</artifactId><version>{current}</version></dependency></dependencies></project>\n"
            ),
            "maven",
        ),
        (
            "build.gradle".into(),
            format!("dependencies {{\n  implementation 'example:fixture:{current}'\n}}\n"),
            "gradle",
        ),
        (
            "gradle/libs.versions.toml".into(),
            format!("[libraries]\nfixture = \"example:fixture:{current}\"\n"),
            "gradle",
        ),
    ]
}

fn plan(
    file: &str,
    body: &str,
    config: &str,
    releases: &[&str],
    time: Option<&TimeContext>,
) -> Result<(Vec<Group>, Vec<String>, Files), String> {
    let deps = providers::extract(file, body)?;
    assert_eq!(deps.len(), 1, "{file}");
    let files = Files::from([(file.to_owned(), body.to_owned())]);
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &BTreeMap::from([(
            LOOKUP.to_owned(),
            releases.iter().map(|item| (*item).to_owned()).collect(),
        )]),
        time,
        None,
        Some(&files),
    )?;
    Ok((groups, warnings, files))
}

#[test]
fn reviewed_coordinate_plan_edits_exact_observed_width_and_preserves_standalone_guard()
-> Result<(), String> {
    for (file, body, manager) in fixtures("1.2") {
        let policy = format!("{{versioning:'{manager}',groupName:'weekly'}}");
        let (groups, warnings, files) = plan(&file, &body, &policy, &["1.3.0", "2"], None)?;
        assert!(warnings.is_empty());
        let mut actual = Vec::new();
        for group in groups {
            let [update] = group.updates.as_slice() else {
                panic!("unexpected group");
            };
            let changed = publish::reconstruct(&group, &files)?;
            assert_eq!(changed[&file], body.replace("1.2", &update.next));
            assert!(
                providers::edit(&body, update).is_err(),
                "standalone edit widened"
            );
            let next = providers::extract(&file, &changed[&file])?;
            assert_eq!(next.len(), 1);
            assert_eq!(next[0].current, update.next);
            actual.push(update.next.clone());
        }
        actual.sort();
        assert_eq!(actual, ["1.3.0", "2"]);
    }
    Ok(())
}

#[test]
fn maven_and_gradle_have_distinct_numeric_ties_and_gradle_equal_advance_holds() -> Result<(), String>
{
    for (file, body, manager) in fixtures("1.1") {
        let config = format!("{{versioning:'{manager}'}}");
        for (releases, maven_expected) in [(["1.2.0", "1.2"], "1.2"), (["1.2", "1.2.0"], "1.2.0")] {
            let (groups, warnings, _) = plan(&file, &body, &config, &releases, None)?;
            assert!(warnings.is_empty());
            assert_eq!(groups.len(), 1);
            assert_eq!(
                groups[0].updates[0].next,
                if manager == "maven" {
                    maven_expected
                } else {
                    "1.2.0"
                }
            );
        }
    }
    for (file, body, manager) in fixtures("1.2") {
        let config = format!("{{versioning:'{manager}'}}");
        let result = plan(&file, &body, &config, &["1.2.0"], None);
        if manager == "maven" {
            let (groups, warnings, _) = result?;
            assert!(groups.is_empty() && warnings.is_empty());
        } else {
            assert!(
                matches!(result,Err(error) if error.contains("precision-specific update review"))
            );
        }
    }
    Ok(())
}

#[test]
fn release_age_does_not_assume_equivalent_coordinate_spellings_share_metadata() -> Result<(), String>
{
    for (file, body, manager) in fixtures("1.2") {
        let config = format!("{{versioning:'{manager}',minimumReleaseAge:'100 seconds'}}");
        for (label, age, expect_update, expect_warning) in [
            ("1.3", 99, false, false),
            ("1.3", 100, true, false),
            ("1.3", 101, true, false),
            ("1.3.0", 100, false, true),
        ] {
            let time = TimeContext {
                now: NOW,
                published: BTreeMap::from([(
                    LOOKUP.to_owned(),
                    BTreeMap::from([(label.to_owned(), NOW - age)]),
                )]),
            };
            let (groups, warnings, _) = plan(&file, &body, &config, &["1.3"], Some(&time))?;
            assert_eq!(!groups.is_empty(), expect_update, "{manager}:{label}:{age}");
            assert_eq!(
                !warnings.is_empty(),
                expect_warning,
                "{manager}:{label}:{age}"
            );
            if expect_update {
                assert_eq!(groups[0].updates[0].next, "1.3");
            }
        }
    }
    Ok(())
}
