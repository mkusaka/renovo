use renovo::{Update, custom::CustomManagers};
const CONFIG: &str = r#"{"extends":["customManagers:biomeVersions"]}"#;
const URL: &str = "https://biomejs.dev/schemas/1.9.4/schema.json";

#[test]
fn schema_edits_are_scoped_to_the_root_literal() -> Result<(), String> {
    let manager = CustomManagers::parse(CONFIG)?;
    for path in [
        "biome.json",
        ".biome.json",
        "nested/biome.jsonc",
        "nested/.biome.jsonc",
    ] {
        let doc = format!(r#"{{"note":"{URL}","$schema":"{URL}","other":{{"$schema":"{URL}"}}}}"#);
        let mut deps = manager.extract(path, &doc)?;
        assert_eq!(deps.len(), 1);
        let dep = deps.remove(0);
        assert_eq!(dep.name, "@biomejs/biome");
        assert_eq!(dep.datasource, "npm");
        assert_eq!(dep.manager, "custom.jsonata");
        assert_eq!(dep.current, "1.9.4");
        let edit = Update {
            dep,
            next: "2.0.0".into(),
        };
        let result = manager.edit(&doc, &edit)?;
        assert_eq!(
            result,
            doc.replacen(
                "1.9.4/schema.json\",\"other",
                "2.0.0/schema.json\",\"other",
                1
            )
        );
        assert!(manager.edit(&result, &edit).is_err());
        assert_eq!(manager.extract(path, &result)?[0].current, "2.0.0");
        assert!(manager.extract("other.json", &doc)?.is_empty());
    }
    Ok(())
}

#[test]
fn jsonc_comments_and_trailing_commas_keep_their_offsets() -> Result<(), String> {
    let manager = CustomManagers::parse(CONFIG)?;
    let text = format!(
        "{{\r\n// 設定 {URL}\r\n\"note\":\"/*literal*/ //\\\"\",\"list\":[1, /*x*/ ],\"$schema\":\"{URL}\", // keep\r\n}}"
    );
    let file = "biome.jsonc";
    let mut deps = manager.extract(file, &text)?;
    assert_eq!(deps.len(), 1);
    let output = manager.edit(
        &text,
        &Update {
            dep: deps.remove(0),
            next: "1.9.5".into(),
        },
    )?;
    assert_eq!(
        output,
        text.replace(
            &format!("\"{URL}\""),
            &format!("\"{}\"", URL.replace("1.9.4", "1.9.5"))
        )
    );
    for invalid in [
        r#"{,}"#,
        r#"{"x":[,]}"#,
        r#"{"x":1,,}"#,
        r#"{"x":/*x*/}"#,
        r#"{"x":1} /*"#,
        r#"{"$schema":"x","$schema":"y"}"#,
        r#"{"$schema":"https://biomejs.dev/schemas/1.9.\u0034/schema.json"}"#,
    ] {
        assert!(manager.extract(file, invalid).is_err(), "{invalid}");
    }
    for version in ["v1.0.0", "1.0", "01.2.3", "1.0.0/extra", "1.0.0?query"] {
        let text = format!(r#"{{"$schema":"{}"}}"#, URL.replace("1.9.4", version));
        assert!(manager.extract(file, &text).is_err());
    }
    assert!(manager.extract(file, &" ".repeat(1024 * 1024 + 1)).is_err());
    for text in [
        r#"{}"#,
        r#"{"$schema":"./node_modules/@biomejs/biome/configuration_schema.json"}"#,
        r#"{"$schema":"https://other.invalid/schemas/1.9.4/schema.json"}"#,
    ] {
        assert!(manager.extract(file, text)?.is_empty());
    }
    Ok(())
}
