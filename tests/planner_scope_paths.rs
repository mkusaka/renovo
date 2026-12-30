//! Manager filters apply before release lookup and do not alter package rules.
use renovo::{Dependency, planner::plan_layers};
use std::collections::BTreeMap;

fn retained(layers: &[&str], manager: &str, file: &str) -> Result<bool, String> {
    let dep = Dependency {
        manager: manager.into(),
        datasource: if manager == "nuget" { "nuget" } else { "npm" }.into(),
        name: "widget".into(),
        current: "1.0.0".into(),
        file: file.into(),
    };
    let (groups, warnings) = plan_layers(layers, &BTreeMap::new(), &[dep], &BTreeMap::new())?;
    assert!(groups.is_empty());
    Ok(!warnings.is_empty())
}

#[test]
fn manager_filter_replacement_is_local_and_independent() -> Result<(), String> {
    for manager in ["npm", "bun", "nuget"] {
        let root = "{ignorePaths:['vendor/'],includePaths:['apps/**']}";
        let allow = format!("{{{manager}:{{ignorePaths:[]}}}}");
        let clear = format!("{{{manager}:{{includePaths:[]}}}}");
        let reset = format!("{{{manager}:{{ignorePaths:['.cache/']}}}}");
        let file = "apps/vendor/package.json";
        assert!(!retained(&[root], manager, file)?);
        assert!(retained(&[root, &allow], manager, file)?);
        assert!(!retained(&[root, &allow], manager, "other/package.json")?);
        assert!(!retained(&[root, &clear], manager, file)?);
        let layers = [root, &allow, &clear, &reset];
        assert!(retained(&layers, manager, "vendor/package.json")?);
        assert!(!retained(&layers, manager, ".cache/package.json")?);
        for sibling in ["npm", "bun", "nuget"] {
            if manager != sibling {
                assert!(!retained(&layers, sibling, file)?);
                assert!(retained(&layers, sibling, "apps/.cache/package.json")?);
            }
        }
    }
    Ok(())
}

#[test]
fn file_filters_preserve_case_and_segment_boundaries() -> Result<(), String> {
    let literal = ["{ignorePaths:['vendor/']}"];
    assert!(!retained(&literal, "npm", "notvendor/package.json")?);
    assert!(retained(&literal, "npm", "Vendor/package.json")?);
    let segment = ["{ignorePaths:['vendor/*']}"];
    assert!(!retained(&segment, "npm", "vendor/.hidden")?);
    assert!(retained(&segment, "npm", "vendor/src/package.json")?);
    let recursive = ["{ignorePaths:['**/vendor/**']}"];
    assert!(!retained(&recursive, "npm", ".dir/vendor/.nested/file")?);
    let exact = ["{includePaths:['package.json']}"];
    assert!(retained(&exact, "npm", "package.json")?);
    assert!(!retained(&exact, "npm", "Package.json")?);
    assert!(!retained(&exact, "npm", "src/package.json")?);
    Ok(())
}

#[test]
fn invalid_scopes_and_shapes_are_rejected_before_replacement() {
    for bad in [
        "{npm:{includePaths:[false]}}",
        "{bun:{ignorePaths:'vendor/'}}",
        "{nuget:{rangeStrategy:'auto'}}",
        "{nuget:{ignoreDeps:'widget'}}",
        "{packageRules:[{matchManagers:['npm'],npm:{ignorePaths:[]}}]}",
    ] {
        let reset = "{npm:{includePaths:[]},bun:{ignorePaths:[]}}";
        assert!(retained(&[bad, reset], "npm", "package.json").is_err());
    }
}

#[test]
fn literal_brackets_in_an_included_path_retain_the_file() -> Result<(), String> {
    let layers = ["{includePaths:['apps/[x]/package.json']}"];
    assert!(retained(&layers, "npm", "apps/[x]/package.json")?);
    assert!(retained(&layers, "npm", "apps/x/package.json")?);
    assert!(!retained(&layers, "npm", "apps/y/package.json")?);
    Ok(())
}
