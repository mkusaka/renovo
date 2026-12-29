//! ignoreDeps uses the exact declaration name. Source, release and patch
//! validation continue to use the actual package identity.
use renovo::{planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

const NPM: &str = r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#;
const CARGO: &str = "[dependencies]\nlocal = { package = 'library', version = '1.0.0' }\n";
const CASES: [(&str, &str, &str); 2] =
    [("package.json", NPM, "npm"), ("Cargo.toml", CARGO, "crate")];

#[test]
fn excludes_exact_local_names_and_never_rewrites_authority() -> Result<(), String> {
    for (file, body, source) in CASES {
        for bun in [false, true] {
            if bun && source != "npm" {
                continue;
            }
            let mut files = BTreeMap::from([(file.into(), body.into())]);
            if bun {
                files.insert("bun.lock".into(), "{}".into());
            }
            let deps = providers::extract_in_snapshot(file, &files)?;
            assert_eq!(deps.len(), 1);
            for config in [
                "{ignoreDeps:['local']}",
                "{packageRules:[{matchPackageNames:['library'],ignoreDeps:['local']},{matchDepNames:['local'],enabled:true}]}",
                "{ignoreDeps:['irrelevant'],packageRules:[{matchDepNames:['local'],ignoreDeps:['local']}]}",
            ] {
                let (groups, warnings) = plan_with_files(
                    &[config],
                    &BTreeMap::new(),
                    &deps,
                    &BTreeMap::new(),
                    None,
                    None,
                    Some(&files),
                )?;
                assert!(groups.is_empty() && warnings.is_empty());
            }
            for config in [
                "{ignoreDeps:['library']}",
                "{ignoreDeps:['LOCAL','loc*']}",
                "{packageRules:[{matchPackageNames:['library'],ignoreDeps:['library']}]}",
            ] {
                let releases = BTreeMap::from([
                    (format!("{source}:local"), vec!["7.0.0".into()]),
                    (format!("{source}:library"), vec!["1.1.0".into()]),
                ]);
                let (groups, warnings) = plan_with_files(
                    &[config],
                    &BTreeMap::new(),
                    &deps,
                    &releases,
                    None,
                    None,
                    Some(&files),
                )?;
                assert!(warnings.is_empty());
                assert_eq!(groups.len(), 1);
                assert_eq!(groups[0].updates[0].dep.name, "library");
                assert_eq!(
                    publish::reconstruct(&groups[0], &files)?[file],
                    body.replace("1.0.0", "1.1.0")
                );
            }
        }
    }
    Ok(())
}

#[test]
fn scoped_exclusion_requires_trusted_registry_source() -> Result<(), String> {
    let config =
        "{packageRules:[{matchSourceUrls:['https://example.org/team/**'],ignoreDeps:['local']}]}";
    for (file, body, source) in CASES {
        let files = BTreeMap::from([(file.into(), body.into())]);
        let deps = providers::extract(file, body)?;
        let run = |key: &str, url: &str| {
            plan_with_files(
                &[config],
                &BTreeMap::new(),
                &deps,
                &BTreeMap::new(),
                None,
                Some(&BTreeMap::from([(
                    format!("{source}:{key}"),
                    Some(url.into()),
                )])),
                Some(&files),
            )
        };
        assert!(run("local", "https://example.org/team/lib").is_err());
        assert!(run("library", "http://example.org/team/lib").is_err());
        let (groups, warnings) = run("library", "https://example.org/team/lib")?;
        assert!(groups.is_empty() && warnings.is_empty());
        let (groups, warnings) = run("library", "https://example.org/other/lib")?;
        assert!(groups.is_empty());
        assert_eq!(warnings, [format!("{source}:library: missing releases")]);
    }
    Ok(())
}

#[test]
fn ambiguous_alias_context_does_not_bypass_exclusions() -> Result<(), String> {
    let body = r#"{"dependencies":{"local":"npm:library@1.0.0","other":"npm:library@1.0.0"}}"#;
    let deps = providers::extract("package.json", NPM)?;
    let files = BTreeMap::from([("package.json".into(), body.into())]);
    assert!(
        plan_with_files(
            &["{ignoreDeps:['local']}"],
            &BTreeMap::new(),
            &deps,
            &BTreeMap::new(),
            None,
            None,
            Some(&files)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn manager_ignores_accumulate_only_inside_their_own_scope() -> Result<(), String> {
    let files = BTreeMap::from([
        ("package.json".into(), NPM.into()),
        ("app/package.json".into(), NPM.into()),
        ("app/bun.lock".into(), "{}".into()),
    ]);
    let mut deps = providers::extract_in_snapshot("package.json", &files)?;
    deps.extend(providers::extract_in_snapshot("app/package.json", &files)?);
    assert_eq!(deps.len(), 2);
    let releases = BTreeMap::from([("npm:library".into(), vec!["1.1.0".into()])]);
    let check = |layers: &[&str]| {
        plan_with_files(
            layers,
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )
    };
    for (manager, other, file) in [
        ("npm", "bun", "app/package.json"),
        ("bun", "npm", "package.json"),
    ] {
        let base =
            format!("{{{manager}:{{ignoreDeps:['local']}},{other}:{{ignoreDeps:['library']}}}}");
        for child in ["[]", "['extra']"] {
            let next = format!(
                "{{{manager}:{{ignoreDeps:{child}}},packageRules:[{{matchPackageNames:['library'],enabled:true}}]}}"
            );
            let (groups, warnings) = check(&[&base, &next])?;
            assert!(warnings.is_empty());
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].updates.len(), 1);
            assert_eq!(groups[0].updates[0].dep.manager, other);
            assert_eq!(
                publish::reconstruct(&groups[0], &files)?[file],
                NPM.replace("1.0.0", "1.1.0")
            );
        }
        assert!(check(&[&base, "{ignoreDeps:['local']}"])?.0.is_empty());
    }
    for input in [
        "{npm:{ignoreDeps:'local'}}",
        "{bun:{ignoreDeps:[false]}}",
        "{packageRules:[{matchManagers:['npm'],npm:{ignoreDeps:['local']}}]}",
    ] {
        assert!(check(&[input]).is_err());
    }
    Ok(())
}
