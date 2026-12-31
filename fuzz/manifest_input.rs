use renovo::{
    Dependency, Group, Update,
    providers::{edit, extract},
    publish,
};

const FILES: [&str; 5] = [
    "package.json",
    "Cargo.toml",
    "Gemfile",
    "Dockerfile",
    ".github/workflows/check.yml",
];

pub fn check(bytes: &[u8]) {
    if let Some(body) = bytes.strip_prefix(b"@lifecycle\n") {
        check_lifecycle(body);
        return;
    }
    if let [flags, rest @ ..] = bytes
        && flags & 15 == 9
    {
        check_snapshot(*flags, rest);
    }
    if let [flags, rest @ ..] = bytes
        && flags & 15 == 6
    {
        check_series(flags >> 4, rest);
    }
    if let [flags, rest @ ..] = bytes
        && flags & 31 == 12
        && rest.len() >= 2
    {
        check_numeric_tags(rest);
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    if let [flags, rest @ ..] = bytes
        && flags & 15 == 5
    {
        check_scope(*flags, rest);
    }
    // Exercise multi-edit paths even when the engine has not yet produced
    // a second syntactically valid declaration in the raw JSON corpus.
    if let [a, b, rest @ ..] = bytes
        && a & 7 == 3
    {
        let sep = if b & 1 == 0 { "\r\n" } else { " " };
        let prefix = if b & 2 == 0 { "" } else { "npm:@scope/widget@" };
        let source = format!(r#"{{"dependencies":{{"a":"{prefix}1.0.{a}",{sep}"b":"2.0.{b}"}}}}"#);
        let deps = extract("package.json", &source).unwrap();
        assert_eq!(deps.len(), 2);
        compare_edits(&source, &deps, rest);
    }
    for file in FILES {
        let Ok(deps) = extract(file, text) else {
            continue;
        };
        if file == "package.json" && deps.len() > 1 && bytes.len() <= 65536 {
            compare_edits(text, &deps, bytes);
        }
        // Bound repeated rescans, even when a fuzzer generates a very large manifest.
        for dep in deps.into_iter().take(4) {
            let update = Update {
                dep,
                next: "1.2.3".into(),
            };
            if let Ok(edited) = edit(text, &update) {
                // Ambiguous references may be rejected. A successful edit must still parse.
                assert!(extract(file, &edited).is_ok());
            }
            let arbitrary = Update {
                dep: update.dep,
                next: text.chars().take(128).collect(),
            };
            let _ = edit(text, &arbitrary);
        }
    }
}

// Keep arbitrary bytes inside a quoted key. The two spellings differ on
// the wire and represent the same decoded key, even with escaped suffixes.
fn check_snapshot(flags: u8, bytes: &[u8]) {
    use renovo::snapshot::{Input, decode};
    let name = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    let key = serde_json::to_string(&format!("x{name}")).unwrap();
    let alias = key.replacen('x', r"\u0078", 1);
    for duplicate in [false, true] {
        let map = |value: &str| {
            if duplicate {
                format!("{{{key}:{value},{alias}:{value}}}")
            } else {
                format!("{{{alias}:{value}}}")
            }
        };
        let body = match (flags >> 4) % 6 {
            0 => format!(r#""files":{},"releases":{{}}"#, map(r#""value""#)),
            1 => format!(r#""files":{{}},"releases":{}"#, map("[]")),
            n => {
                let extra = match n {
                    2 => format!(r#""sources":{}"#, map("null")),
                    3 => format!(r#""presets":{}"#, map(r#""value""#)),
                    4 => format!(r#""time":{{"now":3,"published":{}}}"#, map("{}")),
                    _ => format!(r#""time":{{"now":3,"published":{{"p":{}}}}}"#, map("1")),
                };
                format!(r#""files":{{}},"releases":{{}},{extra}"#)
            }
        };
        let wire = format!(r#"{{"config":"{{}}",{body}}}"#);
        let parsed = decode::<Input>(wire.as_bytes(), "invalid");
        assert_eq!(parsed.is_err(), duplicate);
    }
}

// Compare the optimized single-manifest path with the public single-edit
// implementation, including refusal. The caller supplies distinct targets.
fn compare_edits(text: &str, deps: &[Dependency], controls: &[u8]) {
    let mut updates = Vec::with_capacity(4);
    for (i, dep) in deps.iter().take(4).enumerate() {
        if dep.manager != "npm"
            || dep.datasource != "npm"
            || updates.iter().any(|u: &Update| u.dep.name == dep.name)
        {
            continue;
        }
        let byte = controls.get(i).copied().unwrap_or_default();
        let next = format!("{}.{}.{}", byte, i, u16::from(byte) * 100);
        if next != dep.current {
            updates.push(Update {
                dep: dep.clone(),
                next,
            });
        }
    }
    if updates.len() < 2 {
        return;
    }
    if controls.last().is_some_and(|b| b & 1 != 0) {
        updates.reverse();
    }
    let sequential = updates.iter().try_fold(text.to_owned(), |current, update| {
        edit(&current, update)
            .ok()
            .filter(|changed| changed != &current)
    });
    let group = Group {
        name: "sample".into(),
        updates,
    };
    let files = std::collections::BTreeMap::from([("package.json".to_owned(), text.to_owned())]);
    let batch = publish::reconstruct(&group, &files).ok();
    let expected = sequential
        .map(|content| std::collections::BTreeMap::from([("package.json".to_owned(), content)]));
    assert!(batch == expected);
}

// An independent path oracle for the default policy and explicit resets.
// No registry response is supplied, so only eligible files produce a warning.
fn check_scope(flags: u8, bytes: &[u8]) {
    use std::collections::BTreeMap;
    let mut file = String::new();
    let mut excluded = false;
    for byte in bytes.iter().take(16) {
        let segment = match byte & 7 {
            0 => "node_modules",
            1 => "bower_components",
            2 => ".hidden",
            3 => "Node_Modules",
            4 => "notnode_modules",
            5 => "bower_components_",
            _ => "app",
        };
        excluded |= byte & 7 <= 1;
        file.push_str(segment);
        file.push('/');
    }
    file.push_str("package.json");
    let dep = Dependency {
        file,
        manager: "npm".into(),
        datasource: "npm".into(),
        name: "widget".into(),
        current: "1.0.0".into(),
    };
    let root = if flags & 16 == 0 {
        "{}"
    } else {
        "{ignorePaths:[]}"
    };
    let scope = match (flags >> 5) & 3 {
        0 => "{}",
        1 => "{npm:{ignorePaths:[]}}",
        2 => "{bun:{ignorePaths:[]}}",
        _ => "{npm:{ignorePaths:['**']}}",
    };
    let allowed = match (flags >> 5) & 3 {
        1 => true,
        3 => false,
        _ => !excluded || flags & 16 != 0,
    };
    let presets = BTreeMap::new();
    let releases = BTreeMap::new();
    let layers = [root, scope];
    let result = renovo::planner::plan_layers(&layers, &presets, &[dep], &releases);
    let (groups, warnings) = result.unwrap();
    assert!(groups.is_empty());
    assert_eq!(!warnings.is_empty(), allowed);
}

// Each byte denotes one number. Lexicographic byte ordering is independent
// of the decimal representation and the planner's revision comparator.
fn check_numeric_tags(input: &[u8]) {
    use std::fmt::Write;
    fn tag(parts: &[u8], width: usize) -> String {
        let mut value = String::from("1.2.3");
        for part in parts {
            write!(value, ".{part:0width$}").unwrap();
        }
        value.push_str("-prod");
        value
    }
    let count = (input.len() / 2).min(29);
    let (before, rest) = input.split_at(count);
    let after = &rest[..count];
    let old = tag(before, 3);
    let next = tag(after, 1);
    let text = format!("FROM org/image:{old} AS base\r\nFROM org/image:{old}\r\n");
    let mut deps = extract("Dockerfile", &text).unwrap();
    assert_eq!(deps.len(), 1);
    let dep = deps.pop().unwrap();
    assert_eq!(dep.current, old);
    let expected = (after > before).then(|| text.replace(&old, &next));
    assert_eq!(edit(&text, &Update { dep, next }).ok(), expected);
}

// Use the byte order as an independent rank. Selecting from largest to
// smallest avoids reimplementing the planner's running winner algorithm.
fn check_series(flags: u8, bytes: &[u8]) {
    use std::collections::{BTreeMap, BTreeSet};
    let separate = flags & 1 != 0;
    let majors = flags & 2 != 0;
    let patch = flags & 4 != 0;
    let minors = flags & 8 != 0;
    let config = format!(
        "{{groupName:'all',separateMajorMinor:{separate},separateMultipleMajor:{majors},separateMinorPatch:{patch},separateMultipleMinor:{minors}}}"
    );
    let tag = |n: u8| format!("{}.{}.{}", 1 + (n >> 6), (n >> 3) & 7, n & 7);
    let input = &bytes[..bytes.len().min(64)];
    let releases = BTreeMap::from([(
        "npm:widget".to_owned(),
        input.iter().copied().map(tag).collect(),
    )]);
    let deps = extract("package.json", r#"{"dependencies":{"widget":"1.0.0"}}"#).unwrap();
    let groups = renovo::planner::plan(&config, &deps, &releases).unwrap();
    let mut candidates = input.to_vec();
    candidates.sort_unstable();
    let mut seen = BTreeSet::new();
    let mut expected = BTreeSet::new();
    for n in candidates.into_iter().rev().filter(|&n| n != 0) {
        let bucket = if !separate {
            0
        } else if n >= 64 {
            if majors { n >> 6 } else { 1 }
        } else if n >= 8 && minors {
            4 + (n >> 3)
        } else if n < 8 && patch {
            4
        } else {
            0
        };
        if seen.insert(bucket) {
            expected.insert(tag(n));
        }
    }
    assert_eq!(groups.len(), expected.len());
    for group in groups {
        assert_eq!(group.updates.len(), 1);
        assert_eq!(group.updates[0].dep, deps[0]);
        assert!(expected.remove(&group.updates[0].next));
    }
}

// The lifecycle entry point returns intent only, never a Git or SCM write.
fn check_lifecycle(body: &[u8]) {
    use renovo::reconcile::lifecycle::evaluate;
    if body.len() > 65536 {
        return;
    }
    let Ok(report) = evaluate(body) else { return };
    let input: serde_json::Value = serde_json::from_slice(body).expect("accepted named record");
    assert!(input.is_object());
    assert_eq!(input["base"].as_str().unwrap(), report.expected_base);
    assert_eq!(evaluate(body).unwrap(), report);
    if input["complete"] == false {
        assert!(report.dashboard_update.is_none());
    }
    let start = body.iter().position(|&value| value == b'{').unwrap() + 1;
    let duplicate = [&body[..start], br#""b\u0061se":"stale","#, &body[start..]].concat();
    assert!(evaluate(&duplicate).is_err());
    assert!(evaluate(&[body, b"{}"].concat()).is_err());
}
