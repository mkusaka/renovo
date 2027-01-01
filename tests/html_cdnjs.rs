//! Frozen HTML text only: no scripts, downloads or publication.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/html-cdnjs.reference.json");

fn request(data: &Value, case: &Value) -> Value {
    let path = case["packageFile"].as_str().unwrap();
    json!({
        "files":{(path):case["manifest"],"README.md":"unchanged\n"},
        "releases":{}, "config":case["config"].to_string(), "time":{"now":data["now"]},
        "html_cdnjs":{
            "observed_at":data["now"],
            "query":data["observed"]["catalog"]["query"],
            "body":data["body"]
        }
    })
}

fn unchanged(q: &Value, dependencies: u64) {
    let report = success(&["plan"], q);
    assert_eq!(report["dependencies"], dependencies);
    assert_eq!(report["warnings"], json!([]));
    assert_eq!(report["groups"], json!([]));
}

#[test]
fn archived_library_preserves_the_exact_script_and_preload_documents() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "78ae908104aa935051d3373c83d97f36458b22fe2badf86d91f060d262d3b98d"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (8, 8));
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let path = case["packageFile"].as_str().unwrap();
        let mut q = request(&data, case);
        if case["manifest"] != row["after"] {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([path]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "html");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({
                    "manager":"html","file":path,"datasource":"cdnjs",
                    "name":row["first"]["packageName"],"current":case["current"]
                })
            );
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(path):row["after"]}));
            q["files"][path] = patch[path].clone();
            edits += 1;
        }
        unchanged(&q, 1);
    }
    assert_eq!(edits, 6);
}

#[test]
fn ordinary_html_without_the_supplied_page_keeps_its_original_extraction() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    for case in data["cases"].as_array().unwrap() {
        let mut q = request(&data, case);
        q.as_object_mut().unwrap().remove("html_cdnjs");
        assert_eq!(success(&["extract"], &q), json!([]));
        unchanged(&q, 0);
    }
}

#[test]
fn existing_unadorned_html_and_javascript_imports_keep_their_npm_labels() {
    for (file, manager, source) in [
        (
            "index.html",
            "html",
            "<script src=\"https://cdn.jsdelivr.net/npm/widget@1.2.3/app.js\"></script>\n",
        ),
        (
            "docs/index.html",
            "html",
            "<script src=\"https://unpkg.com/widget@1.2.3/app.js\"></script>\r\n",
        ),
        (
            "lib.mjs",
            "cdnurl",
            "import widget from \"https://cdn.jsdelivr.net/npm/widget@1.2.3/app.js\";\n",
        ),
    ] {
        let mut q = json!({"config":"{}", "files":{(file):source},"releases":{"npm:widget":["1.2.3","1.2.4"]}});
        let group = single(&q);
        let job = &group["jobs"][0];
        assert_eq!(job["manager"], manager);
        assert_eq!(job["updates"][0]["dep"]["datasource"], "npm");
        let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
        assert_eq!(patch, json!({(file):source.replace("1.2.3","1.2.4")}));
        q["files"] = patch;
        unchanged(&q, 1);
    }
}
