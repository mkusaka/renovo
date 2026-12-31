//! The local name and role must satisfy the same alternative.
use renovo::{Group, planner::plan_with_files, providers};
use serde_json::json;
use std::collections::BTreeMap;

fn run(path: &str, body: &str, clauses: &[&str]) -> Result<Vec<Group>, String> {
    let deps = providers::extract(path, body)?;
    assert_eq!(deps.len(), 1);
    let config=json!({"groupName":"default","packageRules":[{"matchJsonata":clauses,"groupName":"selected"}]}).to_string();
    let files = BTreeMap::from([(path.into(), body.into())]);
    let releases = BTreeMap::from([(
        format!("{}:{}", deps[0].datasource, deps[0].name),
        vec!["1.1.0".into()],
    )]);
    let (groups, warnings) = plan_with_files(
        &[&config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    Ok(groups)
}

#[test]
fn terms_cannot_cross_alternatives_or_confuse_aliases_and_packages() -> Result<(), String> {
    for (path, body) in [
        (
            "Cargo.toml",
            "[dependencies]\nlocal={package='library',version='1.0.0'}",
        ),
        (
            "package.json",
            r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#,
        ),
    ] {
        let matching = run(
            path,
            body,
            &[
                "depType='peerDependencies'",
                "depName='local' and depType='dependencies' and packageName='library'",
            ],
        )?;
        assert_eq!(matching[0].name, "selected");
        assert_eq!(matching[0].updates[0].dep.name, "library");
        let miss = run(
            path,
            body,
            &[
                "depName='library' and depType='dependencies'",
                "depName='local' and depType='devDependencies'",
            ],
        )?;
        assert_eq!(miss[0].name, "default");
        assert_eq!(run(path, body, &["depName='local'"])?[0].name, "selected");
    }
    Ok(())
}

#[test]
fn unresolved_roles_only_block_when_they_can_affect_the_result() -> Result<(), String> {
    let path = "requirements.txt";
    let body = "widget==1.0.0\n";
    let exact = "manager in ['npm', 'pip_requirements'] and depName in ['a','widget']";
    assert_eq!(run(path, body, &[exact])?[0].name, "selected");
    let miss = "depType in ['dependencies'] and depName in ['Widget', 'wid']";
    assert_eq!(run(path, body, &[miss])?[0].name, "default");
    for clauses in [
        ["depType='dependencies'", "manager='pip_requirements'"],
        ["packageName='widget'", "depType='dependencies'"],
    ] {
        assert_eq!(run(path, body, &clauses)?[0].name, "selected");
    }
    assert_eq!(
        run(path, body, &["depType='dependencies' and manager='cargo'"])?[0].name,
        "default"
    );
    assert!(
        run(
            path,
            body,
            &["depType='dependencies' and manager='pip_requirements'"]
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn azure_suffix_and_bitbucket_cloud_hosts_precede_self_hosted_patterns() -> Result<(), String> {
    let body = r#"{"dependencies":{"library":"1.0.0"}}"#;
    let deps = providers::extract("package.json", body)?;
    let files = BTreeMap::from([("package.json".into(), body.into())]);
    let releases = BTreeMap::from([("npm:library".into(), vec!["1.1.0".into()])]);
    let config = r#"{groupName:'other',packageRules:[
        {matchJsonata:["$detectPlatform(sourceUrl) = 'azure'"],groupName:'azure'},
        {matchJsonata:["$detectPlatform(sourceUrl) = 'bitbucket'"],groupName:'cloud'},
        {matchJsonata:["$detectPlatform(sourceUrl) = 'bitbucket-server'"],groupName:'server'},
    ]}"#;
    for (host, expected) in [
        ("dev.azure.com", "azure"),
        ("bitbucket.visualstudio.com", "azure"),
        ("visualstudio.com", "other"),
        ("dev.azure.com.example.org", "other"),
        ("bitbucket.org", "cloud"),
        ("bitbucket.com:8443", "cloud"),
        ("gitlab.bitbucket.org", "server"),
        ("bitbucket.example.org", "server"),
        ("example.org", "other"),
    ] {
        let sources = BTreeMap::from([(
            "npm:library".into(),
            Some(format!("https://{host}/bitbucket/repo")),
        )]);
        let (groups, warnings) = plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            Some(&sources),
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, expected);
    }
    Ok(())
}

#[test]
fn or_preserves_conjunctions_and_the_global_alternative_budget() -> Result<(), String> {
    let body = r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#;
    for (condition, expected) in [
        (
            "depName='local' or manager='cargo' and depType='devDependencies'",
            "selected",
        ),
        (
            "manager='cargo' and depType='dependencies' or packageName='library'",
            "selected",
        ),
        (
            "manager='cargo' and depType='dependencies' or packageName='local'",
            "default",
        ),
    ] {
        let groups = run("package.json", body, &[condition; 16])?;
        assert_eq!(groups[0].name, expected);
    }
    Ok(())
}

#[test]
fn current_value_matches_the_extracted_pin_before_release_selection() -> Result<(), String> {
    let body = r#"{"dependencies":{"demo":"1.0.0"}}"#;
    for (expr, name) in [
        ("currentValue='1.0.0'", "selected"),
        ("currentValue='1.1.0'", "default"),
        ("currentValue='v1.0.0'", "default"),
        (
            "currentValue in ['0.9.0','1.0.0'] and depType='dependencies'",
            "selected",
        ),
        (
            "currentValue='1.0.0' and depType='devDependencies'",
            "default",
        ),
    ] {
        assert_eq!(run("package.json", body, &[expr])?[0].name, name);
    }
    assert!(
        run(
            "package.json",
            body,
            &["currentValue='1' and currentValue='2'"]
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn contains_distinguishes_literal_substrings_roles_and_alias_targets() -> Result<(), String> {
    let body = r#"{"devDependencies":{"client":"npm:@acme/api@1.0.0"}}"#;
    for (expr, name) in [
        (
            "$contains(packageName, '@acme/') and $contains(depName, 'lie')",
            "selected",
        ),
        ("$contains(depName, 'acme')", "default"),
        ("$contains(depType, 'Dev')", "default"),
        (
            "$contains(depType, 'dev') and $contains(currentValue, '.0.')",
            "selected",
        ),
        (
            "$contains(packageFile, 'web/') and $contains(datasource, 'pm')",
            "selected",
        ),
        ("$contains(packageName, 'ACME')", "default"),
    ] {
        assert_eq!(run("web/package.json", body, &[expr])?[0].name, name);
    }
    Ok(())
}

#[test]
fn inequality_compares_extracted_values_and_local_aliases() -> Result<(), String> {
    let body = r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#;
    for (expression, wanted) in [
        ("packageName!='local' and depName!='library'", "selected"),
        ("packageName != 'library' or depName != 'local'", "default"),
        ("manager != 'NPM' and datasource != 'crate'", "selected"),
        ("depType != 'dependencies' and manager = 'npm'", "default"),
        (
            "depType != 'devDependencies' and currentValue != '1.1.0'",
            "selected",
        ),
        (
            "packageFile!='package.json' or currentValue!='1.0.0'",
            "default",
        ),
    ] {
        let groups = run("package.json", body, &[expression])?;
        assert_eq!(groups[0].name, wanted, "{expression}");
    }
    Ok(())
}

#[test]
fn not_is_local_to_one_resolved_string_comparison() -> Result<(), String> {
    let path = "package.json";
    let body = r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#;
    for (clause, label) in [
        (
            "$not($contains(depName, 'lib')) and packageName='library'",
            "selected",
        ),
        ("$not($contains(packageName, 'lib'))", "default"),
        (
            "$not(depType in ['devDependencies','peerDependencies'])",
            "selected",
        ),
        (
            "$not(depType in ['dependencies']) or depName='absent'",
            "default",
        ),
        ("$not(depName!='local')", "selected"),
        ("$not(currentValue='1.0.0')", "default"),
    ] {
        assert_eq!(run(path, body, &[clause])?[0].name, label, "{clause}");
    }
    Ok(())
}

#[test]
fn indexed_strings_use_the_selected_field_and_skip_absent_positions() -> Result<(), String> {
    let body = r#"{"dependencies":{"local":"npm:library@1.0.0"}}"#;
    for (clause, label) in [
        ("$substringBefore(packageFile, '/') = 'web'", "selected"),
        (
            "$substringAfter(packageFile, '/') = 'package.json'",
            "selected",
        ),
        ("$substringAfter(currentValue, '.') = '0.0'", "selected"),
        ("$substringAfter(depName, '/') = 'local'", "selected"),
        ("$substringBefore(packageName, '/') = 'local'", "default"),
        ("$substringAfter(depType, 'pend') = 'encies'", "selected"),
        ("$split(packageFile, '/')[0] = 'web'", "selected"),
        ("$split(packageFile, '/')[2] = 'package.json'", "default"),
        ("$split(packageFile, '/')[-1] = 'package.json'", "selected"),
        ("$split(packageFile, '/')[-2] = 'web'", "selected"),
        ("$split(packageFile, '/')[-3] = 'web'", "default"),
        ("$split(depName, '/')[-1] = 'local'", "selected"),
        ("$split(packageName, '/')[-1] = 'local'", "default"),
        ("$split(depType, 'pend')[-1] = 'encies'", "selected"),
        (
            "$split(depName, 'c')[1] = 'al' and $split(packageName, 'r')[0] = 'lib'",
            "selected",
        ),
        ("$split(packageName, 'c')[1] = 'al'", "default"),
        ("$split(currentValue, '.')[1] = '0'", "selected"),
        ("$split(depType, 'pend')[0] = 'de'", "selected"),
    ] {
        assert_eq!(
            run("web/package.json", body, &[clause])?[0].name,
            label,
            "{clause}"
        );
    }
    for clause in [
        "$substringBefore(depName, '') = 'foo'",
        "$substringAfter(depName, /x/) = 'foo'",
        "$substringAfter(depName, packageName) = 'foo'",
        "$substringAfter(depName,'-') != 'foo'",
        "$substringBefore($detectPlatform(sourceUrl),'-')='git'",
        "$substringAfter(depName,'-')='foo' and depName='foo'",
        "$split(depName, '')[0] = 'foo'",
        "$split(depName, /x/)[0] = 'foo'",
        "$split(depName, '-')[01] = 'foo'",
        "$split(depName, '-')[256] = 'foo'",
        "$split(depName, '-')[-0] = 'foo'",
        "$split(depName, '-')[-01] = 'foo'",
        "$split(depName, '-')[-256] = 'foo'",
        "$split(depName, '-')[--1] = 'foo'",
        "$split(depName, '-')[depType] = 'foo'",
        "$split(depName, '-')[0] != 'foo'",
        "$split($detectPlatform(sourceUrl), '-')[0]='github'",
        "$not($split(packageFile,'/')[0]='web')",
    ] {
        assert!(run("web/package.json", body, &[clause]).is_err());
    }
    Ok(())
}

#[test]
fn negative_index_uses_forward_nonoverlapping_delimiters() -> Result<(), String> {
    let body = r#"{"dependencies":{"bookkkit":"1.0.0"}}"#;
    for (clause, label) in [
        ("$split(packageName,'kk')[-1]='kit'", "selected"),
        ("$split(packageName,'kk')[-2]='boo'", "selected"),
        ("$split(packageName,'kk')[-1]='it'", "default"),
    ] {
        assert_eq!(run("package.json", body, &[clause])?[0].name, label);
    }
    Ok(())
}

#[test]
fn field_functions_keep_alias_role_and_literal_boundaries() -> Result<(), String> {
    let body = r#"{"devDependencies":{"local":"npm:library@1.0.0"}}"#;
    for (clause, label) in [
        (
            "$uppercase(depName)='LOCAL' and $uppercase(packageName)='LIBRARY'",
            "selected",
        ),
        (
            "$uppercase(depName)='LOCAL' and $uppercase(packageName)='LIBraRY'",
            "default",
        ),
        ("$lowercase(depType)='devdependencies'", "selected"),
        ("$lowercase(depType)='devDependencies'", "default"),
        ("$lowercase(depType)!='devdependencies'", "default"),
        ("$lowercase(depType)!='dependencies'", "selected"),
        ("$not($uppercase(manager)='PIPENV')", "selected"),
        ("$not($uppercase(packageName)!='LIBRARY')", "selected"),
        ("$uppercase(packageFile)='WEB/PACKAGE.JSON'", "selected"),
        ("$length(packageFile)=16 and $length(depName)=5", "selected"),
        ("$length(packageName)=5", "default"),
        ("$length(depName) < 6", "selected"),
        ("$length(depName) < 5", "default"),
        ("$length(depName) <= 5", "selected"),
        ("$length(depName) > 5", "default"),
        ("$length(depName) >= 5", "selected"),
        ("$count($split(currentValue,'.'))=3", "selected"),
        ("$count($split(packageFile,'/'))=1", "default"),
        ("$count($split(packageName,'/'))=1", "selected"),
    ] {
        assert_eq!(
            run("web/package.json", body, &[clause])?[0].name,
            label,
            "{clause}"
        );
    }
    for clause in [
        "$uppercase(depName)=$uppercase(packageName)",
        "$lowercase(depName)='local' and depName='local'",
        "$lowercase($uppercase(depName))='local'",
        "$uppercase($detectPlatform(sourceUrl))='GITHUB'",
        "$length(packageFile)='16'",
        "$length(depName)=05",
        "$length(depName)=65536",
        "$length(depName)!=5",
        "$not($length(depName)=5)",
        "$not($length(depName)>5)",
        "$length(depName)>$length(packageName)",
        "$length(depName)>=5.0",
        "depName > 5",
        "$count($split(depName,'a'))>1",
        "$count($split(depName,''))=5",
        "$count($split(depName,packageName))=1",
        "$count($split(depName,'a',1))=1",
        "$count(depName)=1",
    ] {
        assert!(
            run("web/package.json", body, &[clause]).is_err(),
            "{clause}"
        );
    }
    Ok(())
}

#[test]
fn pattern_helper_preserves_alias_and_list_exclusion_semantics() -> Result<(), String> {
    let body = r#"{"devDependencies":{"local":"npm:@team/library@1.0.0"}}"#;
    for (clause, label) in [
        (
            "$matchRegexOrGlob(depName,'LOC*') and $matchRegexOrGlob(packageName,'@team/*')",
            "selected",
        ),
        ("$matchRegexOrGlob(depName,'@team/*')", "default"),
        (
            "$matchRegexOrGlob(packageName,'@(@TEAM|@tools)/@(library|cli)')",
            "selected",
        ),
        (
            "$matchRegexOrGlob(packageName,['@team/*','!@team/@(library|cli)'])",
            "default",
        ),
        (
            "$matchRegexOrGlob(packageFile,'@(web|api)/package.@(json|toml)')",
            "selected",
        ),
        (
            "$matchRegexOrGlob(packageName,['@team/*','!**/library'])",
            "default",
        ),
        (
            "$matchRegexOrGlob(packageFile,['!api/**','!vendor/**'])",
            "selected",
        ),
        ("$matchRegexOrGlob(packageFile,'*.json')", "default"),
        ("$matchRegexOrGlob(depType,'/^DEV/i')", "selected"),
        ("$not($matchRegexOrGlob(depType,'/^DEV/'))", "selected"),
        ("$matchRegexOrGlob(depName,['*','!/^loc/'])", "default"),
    ] {
        assert_eq!(
            run("web/package.json", body, &[clause])?[0].name,
            label,
            "{clause}"
        );
    }
    for clause in [
        "$matchRegexOrGlob(depName,[])",
        "$matchRegexOrGlob(depName,'@(a|)')",
        "$matchRegexOrGlob(depName,'@(a|b)@(c|d)')",
        "$matchRegexOrGlob(packageFile,'@(a|b|c|d|e|f)/@(a|b|c|d|e|f)')",
        "$matchRegexOrGlob(packageName,'@(a|b)/@(x|@(y|z))')",
        "$matchRegexOrGlob(depName,['local',])",
        "$matchRegexOrGlob(depName,'local','other')",
        "$matchRegexOrGlob(depName,packageName)",
        "$matchRegexOrGlob(depName,'/local/g')",
        "$matchRegexOrGlob(depName,'!')",
        "$matchRegexOrGlob(depName,'')",
        "$matchRegexOrGlob($lowercase(packageName),'local')",
        "$matchRegexOrGlob(depName,'local') and depName='local'",
        "$matchRegexOrGlob($detectPlatform(sourceUrl),'github')",
        &format!("$matchRegexOrGlob(depName,[{}])", ["'a'"; 33].join(",")),
    ] {
        assert!(
            run("web/package.json", body, &[clause]).is_err(),
            "{clause}"
        );
    }
    Ok(())
}

#[test]
fn substring_offsets_count_characters_and_do_not_expand_missing_values() -> Result<(), String> {
    let body = r#"{"devDependencies":{"local":"npm:library@1.0.0"}}"#;
    for (clause, label) in [
        (
            "$substring(depName,0,3)='loc' and $substring(packageName,0,3)='lib'",
            "selected",
        ),
        ("$substring(depName,-3)='cal'", "selected"),
        ("$substring(depName,-3,2)='ca'", "selected"),
        ("$substring(depName,-99,3)='loc'", "selected"),
        ("$substring(depName,5)='local'", "default"),
        ("$substring(depName,0,0)='local'", "default"),
        ("$substring(depType,3)='Dependencies'", "selected"),
        ("$substring(packageFile,2,7)='package'", "selected"),
    ] {
        assert_eq!(
            run("例/package.json", body, &[clause])?[0].name,
            label,
            "{clause}"
        );
    }
    for clause in [
        "$substring(depName)='local'",
        "$substring(depName,00)='local'",
        "$substring(depName,-0)='local'",
        "$substring(depName,- 1)='l'",
        "$substring(depName,0,-1)='local'",
        "$substring(depName,0,65536)='local'",
        "$substring(depName,0,1,2)='l'",
        "$substring(depName,depType)='local'",
        "$substring($uppercase(depName),0,1)='L'",
        "$substring(depName,0,2)='lo' and depName='local'",
    ] {
        assert!(run("package.json", body, &[clause]).is_err(), "{clause}");
    }
    Ok(())
}

#[test]
fn category_membership_is_exact_and_pattern_negation_wraps_the_array() -> Result<(), String> {
    let body = r#"{"dependencies":{"local":"1.0.0"}}"#;
    for (clause, label) in [
        ("'js' in categories and manager='npm'", "selected"),
        ("'JS' in categories", "default"),
        ("$not('js' in categories)", "default"),
        ("$matchRegexOrGlob(categories,['JS','!rust'])", "selected"),
        ("$not($matchRegexOrGlob(categories,'js'))", "default"),
    ] {
        assert_eq!(
            run("package.json", body, &[clause])?[0].name,
            label,
            "{clause}"
        );
    }
    for clause in [
        "categories = 'js'",
        "categories in ['js']",
        "depName in categories",
        "$contains(categories,'js')",
        "$substring(categories,0)='js'",
        "'js' in categories and $matchRegexOrGlob(categories,'js')",
    ] {
        assert!(run("package.json", body, &[clause]).is_err(), "{clause}");
    }
    Ok(())
}
