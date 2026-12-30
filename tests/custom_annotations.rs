use renovo::{Update, custom::CustomManagers};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    preset: String,
    file: String,
    text: String,
    expected: [String; 3],
}

#[test]
fn pinned_annotations_replace_one_literal_and_preserve_the_rest() -> Result<(), String> {
    let samples: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/oracle/annotations.json")).unwrap();
    assert_eq!(samples.len(), 14);
    for Case {
        preset,
        file,
        text,
        expected,
    } in samples
    {
        let source = serde_json::json!({"extends":[preset]}).to_string();
        let manager = CustomManagers::parse(&source)?;
        let mut deps = manager.extract(&file, &text)?;
        assert_eq!(deps.len(), 1, "{preset} {file}");
        let dep = deps.remove(0);
        assert_eq!(dep.manager, "custom.regex");
        assert_eq!(
            [&dep.name, &dep.datasource, &dep.current],
            expected.each_ref()
        );
        assert!(manager.extract("elsewhere.txt", &text)?.is_empty());
        let next = dep.current.replace("1.2.3", "1.3.0");
        let update = Update { dep, next };
        let result = manager.edit(&text, &update)?;
        assert_eq!(result, text.replace("1.2.3", "1.3.0"));
        assert!(manager.edit(&result, &update).is_err());
    }
    Ok(())
}

#[test]
fn maven_annotation_requires_a_literal_and_paired_tags() -> Result<(), String> {
    let manager = CustomManagers::parse(r#"{"extends":["customManagers:mavenPropertyVersions"]}"#)?;
    let body = "<!-- renovate: depName=org.demo:tool -->\n<tool.version>1.2.3</tool.version>";
    for invalid in [
        body.replace("</tool.", "</other."),
        body.replace(" -->", " registryUrl=https://mirror.invalid -->"),
        body.replace(" -->", " packageName=other -->"),
    ] {
        assert!(manager.extract("pom.xml", &invalid).is_err());
    }
    assert!(
        manager
            .extract("pom.xml", &body.replace("1.2.3", "${parent.version}"))?
            .is_empty()
    );
    Ok(())
}

#[test]
fn annotation_presets_do_not_route_requests_or_evaluate_scripts() -> Result<(), String> {
    let manager = CustomManagers::parse(r#"{"extends":["customManagers:makefileVersions"]}"#)?;
    for extra in [
        "registryUrl=https://mirror.invalid",
        "extractVersion=foo",
        "versioning=loose",
        "packageName=other",
    ] {
        let body =
            format!("# renovate: datasource=npm depName=demo {extra}\nDEMO_VERSION = 1.2.3\n");
        assert!(manager.extract("Makefile", &body).is_err(), "{extra}");
    }
    for value in ["$(command)", "${OTHER_VERSION}", "'1.2.3\""] {
        let body = format!("# renovate: datasource=npm depName=demo\nDEMO_VERSION := {value}\n");
        assert!(manager.extract("Makefile", &body)?.is_empty());
    }
    Ok(())
}
