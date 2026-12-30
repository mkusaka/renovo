//! Named planning inputs with a common byte limit for both decoding paths.
use crate::{
    isolation, planner,
    unique_json::{object, unique_map},
};
use serde::{Deserialize, Deserializer};
use std::{
    collections::BTreeMap,
    io::{self, Read},
};

fn optional_map<'de, D, V>(reader: D) -> Result<Option<BTreeMap<String, V>>, D::Error>
where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(transparent, bound(deserialize = "V: Deserialize<'de>"))]
    struct Entries<V>(#[serde(deserialize_with = "unique_map")] BTreeMap<String, V>);
    Ok(Option::<Entries<V>>::deserialize(reader)?.map(|entries| entries.0))
}

fn optional_time<'de, D: Deserializer<'de>>(
    reader: D,
) -> Result<Option<planner::TimeContext>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Clock(#[serde(deserialize_with = "object")] planner::TimeContext);
    Ok(Option::<Clock>::deserialize(reader)?.map(|clock| clock.0))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(deserialize_with = "unique_map")]
    pub files: BTreeMap<String, String>,
    pub config: String,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default, deserialize_with = "optional_time")]
    pub time: Option<planner::TimeContext>,
    #[serde(default, deserialize_with = "unique_map")]
    pub presets: BTreeMap<String, String>,
    #[serde(deserialize_with = "unique_map")]
    pub releases: BTreeMap<String, Vec<String>>,
    #[serde(default, deserialize_with = "optional_map")]
    pub sources: Option<BTreeMap<String, Option<String>>>,
}

fn permits<'de, D: Deserializer<'de>>(
    reader: D,
) -> Result<Vec<isolation::public::Permit>, D::Error> {
    use serde::de::{SeqAccess, Visitor};
    struct Permits;
    impl<'de> Visitor<'de> for Permits {
        type Value = Vec<isolation::public::Permit>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list of named public permits")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            #[derive(Deserialize)]
            #[serde(transparent)]
            struct Row(#[serde(deserialize_with = "object")] isolation::public::Permit);
            let mut result = Vec::new();
            while let Some(Row(permit)) = seq.next_element()? {
                if result.len() == isolation::public::MAX_PERMITS {
                    return Err(serde::de::Error::custom("too many public permits"));
                }
                result.push(permit);
            }
            Ok(result)
        }
    }
    reader.deserialize_seq(Permits)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicInput {
    pub repository: String,
    #[serde(deserialize_with = "permits")]
    pub permits: Vec<isolation::public::Permit>,
    #[serde(deserialize_with = "object")]
    pub snapshot: Input,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockedInput {
    #[serde(deserialize_with = "object")]
    pub snapshot: Input,
    #[serde(default, deserialize_with = "optional_map")]
    pub candidates: Option<BTreeMap<String, String>>,
    pub runtime: Option<crate::dispatch::Runtime>,
    pub trusted: Vec<crate::lockfile::batch::Release>,
    pub payloads: Option<Vec<crate::lockfile::batch::Payload>>,
    pub archives: Option<Vec<crate::lockfile::shared::Archive>>,
}

pub const MAX: u64 = 16 * 1024 * 1024;

// Keep serde_json's fast slice parser for typical inputs. Larger offline
// snapshots are parsed from a bounded reader instead of retaining a second
// full copy of every manifest. Include the trailing bytes in the input limit.
pub fn decode<T: serde::de::DeserializeOwned>(
    reader: impl Read,
    invalid: &'static str,
) -> Result<T, &'static str> {
    const PREFIX: u64 = 1024 * 1024;
    let mut limited = reader.take(MAX + 1);
    let mut prefix = Vec::new();
    limited
        .by_ref()
        .take(PREFIX)
        .read_to_end(&mut prefix)
        .map_err(|_| "snapshot read failed")?;
    if prefix.len() < PREFIX as usize {
        return crate::unique_json::from_object(&prefix).map_err(|_| invalid);
    }
    let stream = io::Cursor::new(prefix).chain(&mut limited);
    let parsed = {
        let mut decoder =
            serde_json::Deserializer::from_reader(io::BufReader::with_capacity(64 * 1024, stream));
        object(&mut decoder).and_then(|request| decoder.end().map(|()| request))
    };
    if limited.limit() == 0 {
        return Err("snapshot exceeds 16 MiB");
    }
    parsed.map_err(|_| invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r#"{"files":{},"releases":{},"config":"{}"}"#;

    #[test]
    fn reject_duplicate_decoded_evidence_on_both_paths() {
        for (field, value) in [
            ("files", r#"{"a":"one","\u0061":"two"}"#),
            ("presets", r#"{"a":"one","a":"one"}"#),
            ("releases", r#"{"npm:a":[],"npm:\u0061":["2"]}"#),
            ("sources", r#"{"npm:a":null,"npm:a":"elsewhere"}"#),
            ("time", r#"{"now":42,"published":{"a":{},"\u0061":{}}}"#),
            ("time", r#"{"now":42,"published":{"a":{"1":0,"\u0031":1}}}"#),
            ("time", "[42,{}]"),
        ] {
            let mut input = serde_json::json!({"files":{},"config":"{}","releases":{}});
            input[field] = serde_json::json!("placeholder");
            let wire = input.to_string().replace("\"placeholder\"", value);
            for size in [0, 1 << 20] {
                let mut data = vec![b' '; size];
                data.extend(wire.bytes());
                assert!(decode::<Input>(&data[..], "invalid").is_err(), "{field}");
            }
        }
    }

    #[test]
    fn approvals_require_names_and_one_value_per_path() {
        let permit = r#"{"file":"package.json","manager":"npm","package":"a"}"#;
        let public = |row: &str, snapshot: &str| {
            format!(r#"{{"repository":"org/repo","permits":[{row}],"snapshot":{snapshot}}}"#)
        };
        let valid = public(permit, BASE);
        assert_eq!(
            decode::<PublicInput>(valid.as_bytes(), "invalid")
                .unwrap()
                .permits
                .len(),
            1
        );
        for wire in [
            public(r#"["package.json","npm","a"]"#, BASE),
            public(permit, r#"[{},"{}",null,null,{},{},null]"#),
            format!(r#"["org/repo",[{permit}],{BASE}]"#),
            format!("{valid} null"),
        ] {
            assert!(decode::<PublicInput>(wire.as_bytes(), "invalid").is_err());
        }
        let locked =
            format!(r#"{{"snapshot":{BASE},"trusted":[],"candidates":{{"a":"x","\u0061":"y"}}}}"#);
        assert!(decode::<LockedInput>(locked.as_bytes(), "invalid").is_err());
    }

    #[test]
    fn stop_before_reading_the_rest_of_an_oversized_permit_list() {
        let row = r#"{"file":"package.json","manager":"npm","package":"a"}"#;
        let batch = |n| {
            format!(
                r#"{{"repository":"org/repo","snapshot":{BASE},"permits":[{}]}}"#,
                vec![row; n].join(",")
            )
        };
        assert_eq!(
            decode::<PublicInput>(batch(32).as_bytes(), "invalid")
                .unwrap()
                .permits
                .len(),
            32
        );
        assert!(decode::<PublicInput>(batch(33).as_bytes(), "invalid").is_err());
        let mut oversized = batch(33);
        oversized.truncate(oversized.len() - 2);
        oversized.push(',');
        // The suffix is longer than the prefix and the stream buffer combined.
        let mut stream =
            io::Cursor::new(oversized.into_bytes()).chain(io::repeat(b' ').take(2 << 20));
        assert!(decode::<PublicInput>(&mut stream, "invalid").is_err());
        assert!(stream.get_ref().1.limit() >= 512 * 1024);
    }

    #[test]
    fn retain_explicit_null_source_and_required_time() {
        let data=br#"{"files":{},"config":"{}","releases":{},"time":{"now":5,"published":{"npm:a":{"1":3}}},"sources":{"npm:a":null}}"#;
        let request = decode::<Input>(&data[..], "invalid").unwrap();
        assert_eq!(request.sources.unwrap()["npm:a"], None);
        assert_eq!(request.time.unwrap().published["npm:a"]["1"], 3);
    }
}
