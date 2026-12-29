//! Full trusted-catalog comparison runs in scripts/recommended_groups_oracle.py.
//! No catalog is bundled in this repository.
use renovo::planner::{plan_layers, recommended::inspect};
use std::collections::BTreeMap;

#[test]
fn an_untrusted_manifest_cannot_activate_the_projection_or_the_full_preset() {
    for preset in ["config:recommended", "config:best-practices"] {
        let input = serde_json::json!({
            "schema":1,"preset":preset,"catalog":"{}",
            "updates":[{"manager":"npm","datasource":"npm","name":"private-name","source_url":null,"update_type":"major"}]
        });
        let error = inspect(input.to_string().as_bytes()).unwrap_err();
        assert!(!error.contains("private-name"));
        let cfg = format!("{{extends:['{preset}']}}");
        let catalog = BTreeMap::from([(preset.to_owned(), input.to_string())]);
        assert!(plan_layers(&[&cfg], &catalog, &[], &BTreeMap::new()).is_err());
    }
}

#[test]
fn unsupported_inspection_shapes_are_rejected() {
    for input in [
        r#"{"schema":1,"preset":"config:recommended","catalog":"{}","updates":[]}"#,
        r#"{"schema":1,"preset":"config:recommended","catalog":"{}","updates":[{"manager":"npm","datasource":"npm","name":"x","update_type":"minor"}]}"#,
        r#"{"schema":1,"preset":"config:recommended","catalog":"{}","updates":[],"automerge":true}"#,
        r#"{"schema":1,"preset":"config:recommended","catalog":"{}","updates":[],"updates":[]}"#,
    ] {
        assert!(inspect(input.as_bytes()).is_err());
    }
    assert!(inspect(std::io::repeat(b' ')).is_err());
}
