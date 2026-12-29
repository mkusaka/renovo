#![forbid(unsafe_code)]
use renovo::{Update, planner::plan_with_diagnostics, providers};
use std::collections::BTreeMap;

#[test]
fn pessimistic_ranges_keep_precision_and_literal_spacing() -> Result<(), String> {
    for (current, release, replace, bump) in [
        ("~> 5", "5.9.8", "~> 5", "~> 5"),
        ("~> 5", "6.9.8", "~> 6", "~> 6"),
        ("~>3.11", "3.11.9", "~>3.11", "~>3.11"),
        ("~>3.11", "3.12.1", "~>3.11", "~>3.12"),
        ("~>  3.11", "4.7.3", "~>  4.0", "~>  4.7"),
        ("~>\t0.4", "0.8.1", "~>\t0.4", "~>\t0.8"),
        ("~> 0.0", "1.1", "~> 1.0", "~> 1.1"),
        ("~> 1.2.3", "1.2.9", "~> 1.2.3", "~> 1.2.9"),
        ("~> 1.2.3", "1.3.9", "~> 1.3.0", "~> 1.3.9"),
    ] {
        let source = format!("  gem 'demo', '{current}' # keep\r\n");
        let deps = providers::extract("Gemfile", &source)?;
        assert_eq!(deps.len(), 1);
        let versions = BTreeMap::from([("rubygems:demo".into(), vec![release.into()])]);
        for (config, expected) in [
            ("{rangeStrategy:'replace'}", replace),
            ("{rangeStrategy:'bump'}", bump),
            (
                "{}",
                if current.matches('.').count() < 2 {
                    replace
                } else {
                    bump
                },
            ),
        ] {
            let (groups, warnings) = plan_with_diagnostics(config, &deps, &versions)?;
            assert!(warnings.is_empty());
            if expected == current {
                assert!(groups.is_empty());
                continue;
            }
            assert_eq!(groups.len(), 1);
            let edited = providers::edit(&source, &groups[0].updates[0])?;
            assert_eq!(edited, source.replace(current, expected));
            let edited_deps = providers::extract("Gemfile", &edited)?;
            let (again, warnings) = plan_with_diagnostics(config, &edited_deps, &versions)?;
            assert_eq!(edited_deps.len(), 1);
            assert!(again.is_empty() && warnings.is_empty());
        }
    }
    Ok(())
}

#[test]
fn short_requirements_never_broaden_other_gem_syntax() -> Result<(), String> {
    for unsupported in [
        "1.2",
        ">= 1.2",
        "~> 1.02",
        "~> 1.x",
        "~> 1.2.3.4",
        "~> 1.2', '< 2.0",
    ] {
        assert!(providers::extract("Gemfile", &format!("gem 'demo', '{unsupported}'"))?.is_empty());
    }
    let source = "gem 'demo', '~> 3.11'\n";
    let dep = providers::extract("Gemfile", source)?.remove(0);
    for next in ["~> 4", "~>4.0", "4.0", "~> 4.0.0"] {
        assert!(
            providers::edit(
                source,
                &Update {
                    dep: dep.clone(),
                    next: next.into()
                }
            )
            .is_err()
        );
    }
    let mut candidates = vec!["4.1.0"; 40];
    candidates.extend(["5.0.0-beta", "v6.1.0", "7.0.0+vendor", "8.1.0.5"]);
    let catalog = BTreeMap::from([(
        "rubygems:demo".into(),
        candidates.into_iter().map(str::to_owned).collect(),
    )]);
    let (groups, warnings) = plan_with_diagnostics("{}", &[dep], &catalog)?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates[0].next, "~> 4.0");
    Ok(())
}
