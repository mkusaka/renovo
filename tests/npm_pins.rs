use renovo::lockfile::npm::pins::{
    preview, preview_selected, preview_with_policy, verify_candidate,
};
use serde_json::{Value, json};

#[path = "support/pin_head.rs"]
mod pin_head;

fn inputs() -> (String, String) {
    let fixture: Value = serde_json::from_str(include_str!("support/npm_graph.json")).unwrap();
    let read = |file: &str| {
        serde_json::from_str::<Value>(fixture["request"]["files"][file].as_str().unwrap()).unwrap()
    };
    let mut manifest = read("package.json");
    let mut lock = read("package-lock.json");
    for root in [&mut manifest, &mut lock["packages"][""]] {
        root.as_object_mut().unwrap().remove("dependencies");
        root["devDependencies"] = json!({"alpha":"^1.0.0","extra":"~1.0.0"});
    }
    let mut entry = lock["packages"]
        .as_object_mut()
        .unwrap()
        .remove("node_modules/widget")
        .unwrap();
    entry["resolved"] = entry["resolved"]
        .as_str()
        .unwrap()
        .replace("widget", "extra")
        .into();
    lock["packages"]["node_modules/extra"] = entry;
    (manifest.to_string(), lock.to_string())
}

const POLICY: &str = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";

#[test]
fn exact_node_records_survive_full_and_selected_pin_checks()
-> Result<(), Box<dyn std::error::Error>> {
    let (manifest, lock) = inputs();
    let mut request = json!({"schema":1,"manifest":manifest,"lock":lock});
    let result = preview(request.to_string().as_bytes())?;
    assert_eq!(result.pins, 2);
    assert_eq!(
        result.lock,
        lock.replacen("^1.0.0", "1.0.1", 1)
            .replace("~1.0.0", "1.0.1")
    );
    request["config"] = POLICY.into();
    assert!(preview_with_policy(request.to_string().as_bytes()).is_err());
    let subset = preview_selected(request.to_string().as_bytes())?;
    assert_eq!(subset.excluded_declarations, Some(1));
    assert_eq!(subset.preview.pins, 1);
    assert_eq!(subset.preview.manifest, manifest.replace("^1.0.0", "1.0.1"));
    assert_eq!(subset.preview.lock, lock.replacen("^1.0.0", "1.0.1", 1));
    pin_head::check(
        "verify-npm-dev-pins",
        "package-lock.json",
        &manifest,
        &lock,
        &subset.preview.manifest,
        &subset.preview.lock,
    )?;
    request["candidate_manifest"] = subset.preview.manifest.into();
    request["candidate_lock"] = subset.preview.lock.into();
    assert_eq!(
        verify_candidate(request.to_string().as_bytes(), true)?.repeat_pins,
        0
    );
    request["candidate_lock"] = result.lock.into();
    assert!(verify_candidate(request.to_string().as_bytes(), true).is_err());
    Ok(())
}

#[test]
fn holds_stale_sibling_requirements_and_invalid_installations() {
    let (manifest, lock) = inputs();
    for changed in [
        lock.replace("~1.0.0", "~2.0.0"),
        lock.replace("node_modules/extra", "node_modules/missing"),
        lock.replace("sha512-", "invalid-"),
    ] {
        let input = json!({"schema":1,"manifest":manifest,"lock":changed,"config":POLICY});
        assert!(preview_selected(input.to_string().as_bytes()).is_err());
    }
    for invalid in ["*", "1.x", "^2.0.0", "1.0.0 || 1.0.1"] {
        let input = json!({"schema":1,"manifest":manifest.replace("^1.0.0",invalid),"lock":lock.replace("^1.0.0",invalid)});
        assert!(preview(input.to_string().as_bytes()).is_err());
    }
}

#[test]
fn optional_siblings_are_never_pin_targets() -> Result<(), Box<dyn std::error::Error>> {
    preserved_siblings("optionalDependencies")
}

#[test]
fn disjoint_root_peers_survive_pins_and_approved_local_retry()
-> Result<(), Box<dyn std::error::Error>> {
    preserved_siblings("peerDependencies")
}

fn preserved_siblings(section: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (manifest, lock) = inputs();
    let mut manifest: Value = serde_json::from_str(&manifest)?;
    let mut lock: Value = serde_json::from_str(&lock)?;
    for root in [&mut manifest, &mut lock["packages"][""]] {
        root[section] = json!({"absent":"^1.0.0","middle":"^1.0.0"});
        if section == "peerDependencies" {
            root["peerDependenciesMeta"] = json!({"absent":{"optional":true}});
        }
    }
    let mut request =
        json!({"schema":1,"manifest":manifest.to_string(),"lock":lock.to_string(),"config":POLICY});
    let result = preview_selected(request.to_string().as_bytes())?.preview;
    assert_eq!(result.pins, 1);
    let expected = |doc: &Value| {
        doc.to_string()
            .replace(r#""alpha":"^1.0.0""#, r#""alpha":"1.0.1""#)
    };
    assert_eq!(result.manifest, expected(&manifest));
    assert_eq!(result.lock, expected(&lock));
    request["candidate_manifest"] = result.manifest.clone().into();
    request["candidate_lock"] = result.lock.clone().into();
    assert_eq!(
        verify_candidate(request.to_string().as_bytes(), true)?.repeat_pins,
        0
    );
    if section == "peerDependencies" {
        pin_head::check(
            "verify-npm-dev-pins",
            "package-lock.json",
            &manifest.to_string(),
            &lock.to_string(),
            &result.manifest,
            &result.lock,
        )?;
    }
    let tamper = |source: &str| source.replace(r#""absent":"^1.0.0""#, r#""absent":"1.0.1""#);
    request["candidate_manifest"] = tamper(&result.manifest).into();
    request["candidate_lock"] = tamper(&result.lock).into();
    assert!(verify_candidate(request.to_string().as_bytes(), true).is_err());
    Ok(())
}

#[test]
fn overlapping_siblings_hold_even_when_excluded() {
    let (manifest, lock) = inputs();
    for (name, section) in [
        ("alpha", "optionalDependencies"),
        ("extra", "optionalDependencies"),
        ("alpha", "peerDependencies"),
        ("extra", "peerDependencies"),
    ] {
        let mut manifest: Value = serde_json::from_str(&manifest).unwrap();
        let mut lock: Value = serde_json::from_str(&lock).unwrap();
        for root in [&mut manifest, &mut lock["packages"][""]] {
            root[section] = json!({(name):"^1.0.0"});
        }
        let input = json!({"schema":1,"manifest":manifest.to_string(),"lock":lock.to_string(),"config":POLICY});
        assert!(preview_selected(input.to_string().as_bytes()).is_err());
    }
}
