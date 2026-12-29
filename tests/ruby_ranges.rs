#![forbid(unsafe_code)]
use renovo::{Update, planner::plan_with_diagnostics, providers};
use std::collections::BTreeMap;

#[test]
fn pessimistic_ranges_keep_precision_and_literal_spacing() -> Result<(), String> {
    for (current, release, replace, bump) in [
        ("~> 5", "6.0.0", "~> 6", "~> 6"),
        ("~>3.11", "3.12.0", "~>3.11", "~>3.12"),
        ("~>  3.11", "4.7.0", "~>  4.0", "~>  4.7"),
        ("~>\t0.4", "0.8.0", "~>\t0.4", "~>\t0.8"),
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
            ("{}", replace),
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

// Derived from the pinned ruby.getNewValue API on synthetic constraints.
// A compatible release updates a lock independently of the manifest.
#[test]
fn minimum_only_changes_under_a_requested_bump() -> Result<(), String> {
    for operator in [">= ", ">=", ">=\t"] {
        let source = format!("gem 'demo', '{operator}1.2.3' # comment\n");
        let deps = providers::extract("Gemfile", &source)?;
        assert_eq!(deps.len(), 1);
        for release in ["1.2.4", "1.4.7", "3.0.0"] {
            let catalog = BTreeMap::from([("rubygems:demo".to_owned(), vec![release.to_owned()])]);
            for cfg in ["{}", "{rangeStrategy:'replace'}"] {
                let (groups, warnings) = plan_with_diagnostics(cfg, &deps, &catalog)?;
                assert!(groups.is_empty() && warnings.is_empty());
            }
            let cfg = "{packageRules:[{matchManagers:['bundler'],rangeStrategy:'bump'}]}";
            let (groups, warnings) = plan_with_diagnostics(cfg, &deps, &catalog)?;
            assert_eq!(groups.len(), 1);
            assert!(warnings.is_empty());
            let edited = providers::edit(&source, &groups[0].updates[0])?;
            assert_eq!(edited, source.replace("1.2.3", release));
            let after = providers::extract("Gemfile", &edited)?;
            assert_eq!(after.len(), 1);
            let (again, warnings) = plan_with_diagnostics(cfg, &after, &catalog)?;
            assert!(again.is_empty() && warnings.is_empty());
        }
    }
    Ok(())
}

#[test]
fn never_drop_a_required_second_comparator() -> Result<(), String> {
    for (current, release, expected) in [
        ("~> 3.11", "4.7.3", "~> 4.0"),
        ("~> 5", "6.2.4", "~> 6"),
        ("~> 3.11", "3.11.9", "~> 3.11"),
    ] {
        let source = format!("gem 'demo', '{current}'");
        let deps = providers::extract("Gemfile", &source)?;
        let catalog = BTreeMap::from([("rubygems:demo".to_owned(), vec![release.to_owned()])]);
        let (groups, warnings) = plan_with_diagnostics("{}", &deps, &catalog)?;
        assert!(warnings.is_empty());
        if current == expected {
            assert!(groups.is_empty());
        } else {
            assert_eq!(groups[0].updates[0].next, expected);
        }
        assert!(plan_with_diagnostics("{rangeStrategy:'bump'}", &deps, &catalog).is_err());
    }
    Ok(())
}

#[test]
fn literal_minimum_excludes_multi_bounds_sources_and_noncanonical_versions() -> Result<(), String> {
    for suffix in [
        "'>= 1.2.3', '< 2'",
        "'>= 1.2.3', git: 'example'",
        "'>= 1.2.3-rc'",
        "'>= 01.2.3'",
        "'>= 1.2.3.4'",
    ] {
        assert!(providers::extract("Gemfile", &format!("gem 'demo', {suffix}"))?.is_empty());
    }
    let source = "gem 'demo', '>= 1.2.3'";
    let dep = providers::extract("Gemfile", source)?.remove(0);
    for next in ["2.0.0", "~> 2.0.0", ">= 2.0", ">= 2.0.0-beta"] {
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
    Ok(())
}
