use renovo::lockfile::cargo::graph::transitive_pair::review;
use serde_json::{Value, json};

const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../fixtures/cargo-transitive-sdk-1.101.0.reference.json"
    ))
    .unwrap()
}
fn request(source: &Value) -> Value {
    let receipts = source["recorded_receipts"]
        .as_array()
        .unwrap()
        .iter()
        .cloned()
        .map(|mut row| {
            row["source_complete"] = true.into();
            row["yanked"] = false.into();
            row
        })
        .collect::<Vec<_>>();
    json!({
        "revision":BASE,"group":{"name":"weekly","updates":[{"dep":{"file":"Cargo.toml","manager":"cargo",
        "datasource":"crate","name":"fixture-parent","current":"1.0.0"},"next":"1.1.0"}]},
        "files":{"Cargo.toml":source["before"]["manifest"],"Cargo.lock":source["before"]["lock"]},
        "trusted":receipts
    })
}
fn verify(value: &Value) -> Result<Value, &'static str> {
    review(&serde_json::to_vec(value).unwrap(), "weekly", BASE)
        .map(|files| serde_json::to_value(files).unwrap())
}
#[test]
fn ordinary_cargo_actual_pair_bytes_and_retained_owner() {
    let source = fixture();
    let original = request(&source);
    let expected =
        json!({"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]});
    assert_eq!(verify(&original).unwrap(), expected);
    let mut reordered = original;
    reordered["trusted"].as_array_mut().unwrap().reverse();
    assert_eq!(verify(&reordered).unwrap(), expected);
}
#[test]
fn transitive_receipts_bind_all_old_new_and_retained_tuples() {
    let source = fixture();
    let original = request(&source);
    let mut missing = original.clone();
    missing["trusted"].as_array_mut().unwrap().pop();
    assert!(verify(&missing).is_err());
    let mut unrelated = original.clone();
    unrelated["trusted"][0]["name"] = "fixture-other".into();
    assert!(verify(&unrelated).is_err());
    let mut incorrect = original.clone();
    incorrect["trusted"][0]["deps"] = json!({"fixture-other":"=1.0.0"});
    assert!(verify(&incorrect).is_err());
    let mut stale = original.clone();
    stale["files"]["Cargo.lock"] = source["after"]["lock"].clone();
    assert!(verify(&stale).is_err());
}
#[test]
fn noncanonical_or_other_root_shapes_remain_unverified() {
    let source = fixture();
    let original = request(&source);
    let mut different = original.clone();
    different["files"]["Cargo.toml"] = format!(
        "{}\n[workspace]\n",
        source["before"]["manifest"].as_str().unwrap()
    )
    .into();
    assert!(verify(&different).is_err());
    let mut extra = original;
    extra["files"]["other/Cargo.toml"] = "".into();
    assert!(verify(&extra).is_err());
}

#[test]
fn ordinary_topology_replacement_actual_distinct_child_bytes() {
    use renovo::lockfile::cargo::graph::transitive_pair::review_topology;
    let source: Value = serde_json::from_str(include_str!(
        "../fixtures/cargo-topology-sdk-1.101.0.reference.json"
    ))
    .unwrap();
    let original = request(&source);
    let expected =
        json!({"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]});
    let check = |value: &Value| {
        review_topology(&serde_json::to_vec(value).unwrap(), "weekly", BASE)
            .map(|files| serde_json::to_value(files).unwrap())
    };
    assert_eq!(check(&original).unwrap(), expected);
    assert!(verify(&original).is_err());
    assert!(check(&request(&fixture())).is_err());
    let mut reversed = original.clone();
    reversed["trusted"].as_array_mut().unwrap().reverse();
    assert_eq!(check(&reversed).unwrap(), expected);
    let mut absent = original.clone();
    absent["trusted"].as_array_mut().unwrap().pop();
    assert!(check(&absent).is_err());
    let mut wrong = original;
    wrong["files"]["Cargo.lock"] = source["after"]["lock"].clone();
    assert!(check(&wrong).is_err());
}

#[test]
fn ordinary_grouped_parents_share_one_exact_child_and_keep() {
    use renovo::lockfile::cargo::graph::transitive_pair::{grouped, review_topology};
    let source: Value = serde_json::from_str(include_str!(
        "../fixtures/cargo-grouped-sdk-1.101.0.reference.json"
    ))
    .unwrap();
    let mut original = request(&source);
    let mut second = original["group"]["updates"][0].clone();
    second["dep"]["name"] = "fixture-second-parent".into();
    original["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let expected =
        json!({"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]});
    let check = |value: &Value| {
        grouped::review(&serde_json::to_vec(value).unwrap(), "weekly", BASE)
            .map(|files| serde_json::to_value(files).unwrap())
    };
    assert_eq!(check(&original).unwrap(), expected);
    assert!(verify(&original).is_err());
    assert!(review_topology(&serde_json::to_vec(&original).unwrap(), "weekly", BASE).is_err());
    assert!(check(&request(&fixture())).is_err());
    let mut reversed = original.clone();
    reversed["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .reverse();
    reversed["trusted"].as_array_mut().unwrap().reverse();
    assert_eq!(check(&reversed).unwrap(), expected);
    let mut absent = original.clone();
    absent["group"]["updates"].as_array_mut().unwrap().pop();
    assert!(check(&absent).is_err());
    let mut split = original;
    let second_new = split["trusted"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["name"] == "fixture-second-parent" && row["version"] == "1.1.0")
        .unwrap();
    second_new["deps"] = json!({"fixture-child":"=1.0.0"});
    assert!(check(&split).is_err());
}

#[test]
fn ordinary_caret_overlap_finite_shared_child_matches_actual() {
    use renovo::lockfile::cargo::graph::transitive_pair::grouped;
    let source: Value = serde_json::from_str(include_str!(
        "../fixtures/cargo-overlap-sdk-1.101.0.reference.json"
    ))
    .unwrap();
    let mut original = request(&source);
    let mut second = original["group"]["updates"][0].clone();
    second["dep"]["name"] = "fixture-second-parent".into();
    original["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let expected =
        json!({"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]});
    let check = |value: &Value| {
        grouped::review_overlap(&serde_json::to_vec(value).unwrap(), "weekly", BASE)
            .map(|files| serde_json::to_value(files).unwrap())
    };
    assert_eq!(check(&original).unwrap(), expected);
    assert!(grouped::review(&serde_json::to_vec(&original).unwrap(), "weekly", BASE).is_err());
    let mut reversed = original.clone();
    reversed["trusted"].as_array_mut().unwrap().reverse();
    reversed["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(check(&reversed).unwrap(), expected);
    let exact_source: Value = serde_json::from_str(include_str!(
        "../fixtures/cargo-grouped-sdk-1.101.0.reference.json"
    ))
    .unwrap();
    let mut exact = request(&exact_source);
    exact["group"] = original["group"].clone();
    assert!(check(&exact).is_err());
    let mut incompatible = original.clone();
    let second_new = incompatible["trusted"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["name"] == "fixture-second-parent" && row["version"] == "1.1.0")
        .unwrap();
    second_new["deps"] = json!({"fixture-child":"2.0.0"});
    assert!(check(&incompatible).is_err());
    let mut no_raise = original;
    let first_new = no_raise["trusted"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["name"] == "fixture-parent" && row["version"] == "1.1.0")
        .unwrap();
    first_new["deps"] = json!({"fixture-child":"^1.0.0"});
    assert!(check(&no_raise).is_err());
}

#[test]
fn ordinary_incompatible_major_split_keeps_qualified_children_exact() {
    use renovo::lockfile::cargo::graph::transitive_pair::grouped;
    let source: Value = serde_json::from_str(include_str!(
        "../fixtures/cargo-split-sdk-1.101.0.reference.json"
    ))
    .unwrap();
    let mut original = request(&source);
    let mut second = original["group"]["updates"][0].clone();
    second["dep"]["name"] = "fixture-second-parent".into();
    original["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let expected =
        json!({"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]});
    let check = |value: &Value| {
        grouped::review_split(&serde_json::to_vec(value).unwrap(), "weekly", BASE)
            .map(|files| serde_json::to_value(files).unwrap())
    };
    assert_eq!(check(&original).unwrap(), expected);
    assert!(grouped::review(&serde_json::to_vec(&original).unwrap(), "weekly", BASE).is_err());
    assert!(
        grouped::review_overlap(&serde_json::to_vec(&original).unwrap(), "weekly", BASE).is_err()
    );
    let mut reversed = original.clone();
    reversed["trusted"].as_array_mut().unwrap().reverse();
    reversed["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(check(&reversed).unwrap(), expected);
    let exact_source: Value = serde_json::from_str(include_str!(
        "../fixtures/cargo-grouped-sdk-1.101.0.reference.json"
    ))
    .unwrap();
    let mut exact = request(&exact_source);
    exact["group"] = original["group"].clone();
    assert!(check(&exact).is_err());
    let mut both_new = original.clone();
    let second_new = both_new["trusted"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["name"] == "fixture-second-parent" && row["version"] == "1.1.0")
        .unwrap();
    second_new["deps"] = json!({"fixture-child":"=2.0.0"});
    assert!(check(&both_new).is_err());
    let mut wrong_lock = original;
    wrong_lock["files"]["Cargo.lock"] = source["after"]["lock"].clone();
    assert!(check(&wrong_lock).is_err());
}
