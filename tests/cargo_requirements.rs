//! Exercise Renovo's own manifests against deterministic release catalogs.
use renovo::{Update, planner, providers};
use std::collections::BTreeMap;

const ROOT: &str = include_str!("../Cargo.toml");
const FUZZ: &str = include_str!("../fuzz/Cargo.toml");

#[test]
fn own_short_requirements_cover_inline_features_and_skip_paths() -> Result<(), String> {
    for (path, source) in [("Cargo.toml", ROOT), ("fuzz/Cargo.toml", FUZZ)] {
        let deps = providers::extract(path, source)?;
        assert!(!deps.is_empty());
        let parsed = toml_edit::ImDocument::parse(source).map_err(|_| "invalid test manifest")?;
        let table = parsed.as_table()["dependencies"]
            .as_table()
            .ok_or("missing dependencies")?;
        for (name, item) in table.iter() {
            if item.get("path").is_some() {
                assert!(!deps.iter().any(|dep| dep.name == name));
                continue;
            }
            let requirement = item.get("version").unwrap_or(item);
            let raw = requirement.as_str().ok_or("missing requirement")?;
            let dep = deps
                .iter()
                .find(|d| d.name == name)
                .ok_or("missing own dependency")?;
            assert_eq!(
                (
                    dep.manager.as_str(),
                    dep.datasource.as_str(),
                    dep.current.as_str()
                ),
                ("cargo", "crate", raw)
            );
            let (_, precision) = planner::numeric_pin(raw).ok_or("expected numeric line")?;
            let next = ["99", "99.9", "99.9.9"][precision - 1];
            let mut update = Update {
                dep: dep.clone(),
                next: next.into(),
            };
            let edited = providers::edit(source, &update)?;
            let raw_span = requirement.span().ok_or("missing TOML source span")?;
            let mut expected = source.to_owned();
            expected.replace_range(raw_span.start + 1..raw_span.end - 1, next);
            assert_eq!(edited, expected);
            assert!(providers::edit(&edited, &update).is_err());
            if precision < 3 {
                update.next = "99.0.0".into();
                assert!(providers::edit(source, &update).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn inline_alias_keeps_optional_fields_and_comments() -> Result<(), String> {
    let source = "[dependencies]\r\nalias = { package = 'widget', version = '0.4', optional = true } # 0.4\r\n";
    let deps = providers::extract("Cargo.toml", source)?;
    let releases = BTreeMap::from([(
        "crate:widget".to_owned(),
        vec!["0.4.9".into(), "0.5.7".into()],
    )]);
    let groups = planner::plan("{}", &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one requirement change".into());
    };
    let edited = providers::edit(source, &group.updates[0])?;
    assert_eq!(edited, source.replace("'0.4'", "'0.5'"));
    assert!(
        planner::plan("{}", &providers::extract("Cargo.toml", &edited)?, &releases)?.is_empty()
    );
    Ok(())
}

#[test]
fn alternate_sources_and_partial_expressions_are_held() -> Result<(), String> {
    let source = r#"[dependencies]
local = { version = "1", path = "../local" }
private = { version = "1", registry = "custom" }
shared = { workspace = true }
alternate = { version = "1", git = "https://example.invalid/project" }
range = ">=1, <2"
wildcard = "1.*"
leading = "0.04"
prefixed = "~0.4"
"#;
    assert!(providers::extract("Cargo.toml", source)?.is_empty());
    Ok(())
}
