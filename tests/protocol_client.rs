use renovo::{
    Update,
    protocol::{
        Native, Provider,
        client::{Client, Frame},
        handle,
    },
};
use serde_json::{Value, json};
use std::io::{self, Write};

fn peer(request: &[u8], out: &mut Frame) -> io::Result<()> {
    let response = handle(&Native, request).map_err(io::Error::other)?;
    serde_json::to_writer(out, &response)?;
    Ok(())
}

#[test]
fn negotiate_and_exchange() {
    let client = Client::connect(peer).unwrap();
    let file = "ui/package.json";
    let input = r#"{"dependencies":{"demo":"1.0.0"}}"#;
    let dep = client.extract(file, input).unwrap().remove(0);
    let versions = client
        .releases("npm", br#"{"versions":{"1.1.0":{},"1.0.0":{}}}"#)
        .unwrap();
    assert_eq!(versions, ["1.0.0", "1.1.0"]);
    assert_eq!(
        client
            .edit(
                input,
                &Update {
                    dep,
                    next: versions[1].clone()
                }
            )
            .unwrap(),
        input.replace("1.0.0", "1.1.0")
    );
    assert!(client.extract("../invalid", input).is_err());
    assert!(client.extract(file, "{").is_err());
}

#[test]
fn rejects_stale_reply_unexpected_operation_and_overflow() {
    for scenario in [
        "stale",
        "operation",
        "schema",
        "file",
        "extra_field",
        "overflow",
        "disconnect",
    ] {
        let client=Client::connect(|bytes,out|{
            let request:Value=serde_json::from_slice(bytes)?;
            if request["request"]["op"]=="describe" {return peer(bytes,out)}
            let mut reply=json!({"id":request["id"],"schema":1,"result":{"Ok":{"op":"extract","dependencies":[]}}});
            match scenario{
                "stale"=>reply["id"]=json!(1),
                "operation"=>reply["result"]["Ok"]=json!({"op":"edit","contents":"private"}),
                "schema"=>reply["schema"]=json!(2),
                "file"=>reply["result"]["Ok"]["dependencies"]=json!([{"file":"other","manager":"npm","datasource":"npm","name":"private","current":"1.0.0"}]),
                "extra_field"=>reply["result"]["Ok"]["dependencies"]=json!([{"file":"package.json","manager":"npm","datasource":"npm","name":"demo","current":"1.0.0","extra":"private"}]),
                "overflow"=>{
                    serde_json::to_writer(&mut *out,&reply)?;
                    assert!(out.write_all(&vec![0;16*1024*1024]).is_err());
                    return Ok(())
                },
                _=>return Err(io::Error::other("private")),
            }
            serde_json::to_writer(out,&reply)?;
            Ok(())
        }).unwrap();
        let error = client.extract("package.json", "{}").unwrap_err();
        assert!(!error.contains("private"));
    }
}

#[test]
fn release_inventory_bounds_apply_to_both_peers() {
    let limit = "é".repeat(256);
    for (name, valid) in [
        (limit.clone(), true),
        (format!("{limit}x"), false),
        ("a b".into(), true),
        ("\u{00a0}".into(), false),
        ("a\u{85}b".into(), false),
    ] {
        let body = json!({"versions":{(name.clone()):{}}}).to_string();
        let request = json!({"id":2,"min_schema":1,"max_schema":1,"request":{
            "op":"releases","datasource":"npm","body":body
        }});
        let result = json!({"Ok":{"op":"releases","versions":[name]}});
        let native = handle(&Native, &serde_json::to_vec(&request).unwrap()).unwrap();
        let expected = if valid {
            result.clone()
        } else {
            json!({"Err":"rejected"})
        };
        assert_eq!(serde_json::to_value(native).unwrap()["result"], expected);

        // An independent peer can return an invalid name even when the
        // native server would have rejected the original page.
        let client = Client::connect(|bytes, out| {
            let request: Value = serde_json::from_slice(bytes)?;
            if request["id"] == 1 {
                return peer(bytes, out);
            }
            serde_json::to_writer(out, &json!({"schema":1,"id":2,"result":result}))?;
            Ok(())
        })
        .unwrap();
        let versions = client.releases("npm", body.as_bytes());
        if valid {
            assert_eq!(versions.unwrap(), [name]);
        } else {
            assert_eq!(versions.unwrap_err(), "invalid provider response");
        }
    }
}

#[test]
fn typed_replies_accept_late_operation_tags_and_reject_conflicting_fields() {
    for (payload, valid) in [
        (r#"{"versions":["1","2"],"op":"releases"}"#, true),
        (r#"{"versions":["1","2"],"op":"extract"}"#, false),
        (
            r#"{"versions":["1","2"],"op":"releases","extra":null}"#,
            false,
        ),
        (
            r#"{"versions":["1","2"],"op":"releases","op":"releases"}"#,
            false,
        ),
        (r#"{"op":"releases","versions":[],"versions":["1"]}"#, false),
        (r#"{"op":"releases","versions":["2","1"]}"#, false),
        (r#"{"op":"releases","versions":["1","1"]}"#, false),
    ] {
        let client = Client::connect(|bytes, out| {
            let request: Value = serde_json::from_slice(bytes)?;
            if request["id"] == 1 {
                return peer(bytes, out);
            }
            write!(out, r#"{{"schema":1,"id":2,"result":{{"Ok":{payload}}}}}"#)
        })
        .unwrap();
        let versions = client.releases("npm", b"{}");
        if valid {
            assert_eq!(versions.unwrap(), ["1", "2"]);
        } else {
            assert_eq!(versions.unwrap_err(), "invalid provider response");
        }
    }
}

#[test]
fn expanded_frame_is_rejected_before_any_output() {
    struct Large;
    impl Provider for Large {
        fn extract(&self, _: &str, _: &str) -> Result<Vec<renovo::Dependency>, String> {
            unreachable!()
        }
        fn edit(&self, _: &str, _: &Update) -> Result<String, String> {
            unreachable!()
        }
        fn releases(&self, _: &str, _: &[u8]) -> Result<Vec<String>, String> {
            // Valid sorted, distinct 512-byte names expand beyond the
            // frame budget only when the JSON writer escapes backslashes.
            let suffix = "\\".repeat(507);
            Ok((0..17_000).map(|i| format!("{i:05}{suffix}")).collect())
        }
    }
    let mut bytes = Vec::new();
    let request = json!({"id":91,"min_schema":1,"max_schema":2,"request":{"op":"releases","datasource":"npm","body":"{}"}});
    renovo::protocol::respond(&Large, &serde_json::to_vec(&request).unwrap(), &mut bytes).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"id":91,"schema":1,"result":{"Err":"rejected"}})
    );
    let mut bytes = Vec::new();
    assert!(renovo::protocol::respond(&Large, b"bad", &mut bytes).is_err());
    assert!(bytes.is_empty());
}

#[test]
fn extra_fields_fail_before_negotiation_without_a_reply() {
    let dep = json!({"file":"package.json","manager":"npm","datasource":"npm","name":"demo","current":"1.0.0"});
    let edit = json!({"op":"edit","contents":"{}","update":{"dep":dep,"next":"1.1.0"}});
    for path in ["", "/update", "/update/dep"] {
        let mut request = if path.is_empty() {
            json!({"op":"describe"})
        } else {
            edit.clone()
        };
        request.pointer_mut(path).unwrap()["extra"] = json!("private-marker");
        for minimum in [1, 2] {
            let raw = serde_json::to_vec(
                &json!({"id":7,"min_schema":minimum,"max_schema":minimum,"request":request}),
            )
            .unwrap();
            assert!(handle(&Native, &raw).is_err());
            let mut output = Vec::new();
            assert!(
                renovo::protocol::respond_reader(&Native, raw.as_slice(), &mut output).is_err()
            );
            assert!(output.is_empty());
        }
    }
}

#[test]
fn failure_codes_are_json_strings() {
    for (value, expected) in [
        (json!("unsupported_schema"), "unsupported schema"),
        (json!("invalid_path"), "invalid path"),
        (json!("rejected"), "provider rejected operation"),
        (json!({"rejected":null}), "invalid provider response"),
        (json!(["rejected"]), "invalid provider response"),
        (json!(2), "invalid provider response"),
    ] {
        let client = Client::connect(|bytes, out| {
            let request: Value = serde_json::from_slice(bytes)?;
            if request["id"] == 1 {
                return peer(bytes, out);
            }
            serde_json::to_writer(out, &json!({"schema":1,"id":2,"result":{"Err":value}}))?;
            Ok(())
        })
        .unwrap();
        assert_eq!(client.extract("package.json", "{}").unwrap_err(), expected);
    }
}

#[test]
fn exact_request_shapes_precede_negotiation_even_with_a_late_tag() {
    let dep = json!({"file":"package.json","manager":"npm","datasource":"npm","name":"demo","current":"1.0.0"});
    let fields = [
        ("file", json!("package.json")),
        ("contents", json!("{}")),
        ("update", json!({"dep":dep,"next":"1.1.0"})),
        ("datasource", json!("npm")),
        ("body", json!("{}")),
    ];
    for (op, required) in [
        ("describe", &[][..]),
        ("extract", &["file", "contents"]),
        ("edit", &["contents", "update"]),
        ("releases", &["datasource", "body"]),
    ] {
        for mask in 0..1 << fields.len() {
            let mut prefix = String::new();
            let mut valid = true;
            for (index, (key, value)) in fields.iter().enumerate() {
                let present = mask & (1 << index) != 0;
                valid &= required.contains(key) == present;
                if present {
                    prefix.push_str(&format!(r#""{key}":{value},"#));
                }
            }
            let frame = |extra: &str| {
                format!(
                    r#"{{"id":1,"min_schema":2,"max_schema":2,"request":{{{prefix}{extra}"op":"{op}"}}}}"#
                )
            };
            let bytes = frame("");
            let result = handle(&Native, bytes.as_bytes());
            assert_eq!(result.is_ok(), valid, "{op} {mask}");
            if let Ok(response) = result {
                assert_eq!(
                    serde_json::to_value(response).unwrap()["result"],
                    json!({"Err":"unsupported_schema"})
                );
                for (key, _) in &fields {
                    let extra = format!(r#""{key}":null,"#);
                    assert!(handle(&Native, frame(&extra).as_bytes()).is_err());
                }
            }
        }
    }
}

#[test]
fn positional_records_do_not_enter_v1() {
    use renovo::protocol::respond_reader;
    let dep =
        json!({"current":"1","datasource":"npm","file":"package.json","manager":"npm","name":"a"});
    let bad = json!(["1", "npm", "package.json", "npm", "a"]);
    let frame = |update: Value| {
        json!({"id":1,"min_schema":1,"max_schema":1,"request":{
            "op":"edit","contents":"{}","update":update
        }})
    };
    let valid = frame(json!({"dep":dep,"next":"2"}));
    assert!(handle(&Native, &serde_json::to_vec(&valid).unwrap()).is_ok());
    for request in [
        json!([1,1,1,{"op":"describe"}]),
        json!({"id":1,"min_schema":1,"max_schema":1,"request":["describe"]}),
        json!({"id":1,"min_schema":2,"max_schema":2,"request":["describe"]}),
        json!({"id":1,"min_schema":1,"max_schema":1,"request":["extract","package.json","{}"]}),
        frame(json!([dep, "2"])),
        frame(json!({"dep":bad,"next":"2"})),
    ] {
        let bytes = serde_json::to_vec(&request).unwrap();
        assert!(matches!(
            handle(&Native, &bytes),
            Err("invalid provider request")
        ));
        let mut out = Vec::new();
        assert_eq!(
            respond_reader(&Native, &bytes[..], &mut out),
            Err("invalid provider request")
        );
        assert!(out.is_empty());
    }

    let hello = json!({"Ok":{"op":"describe","operations":["describe","extract","edit","releases"],"max_bytes":16777216}});
    let positional = json!(["describe", hello["Ok"]["operations"], 16777216]);
    assert!(
        Client::connect(|_, out| {
            serde_json::to_writer(out, &json!({"schema":1,"id":1,"result":{"Ok":positional}}))?;
            Ok(())
        })
        .is_err()
    );
    assert!(
        Client::connect(|_, out| {
            serde_json::to_writer(out, &json!([1, 1, hello]))?;
            Ok(())
        })
        .is_err()
    );
    let client = Client::connect(|bytes, out| {
        let request: Value = serde_json::from_slice(bytes)?;
        if request["id"] == 1 {
            return peer(bytes, out);
        }
        serde_json::to_writer(
            out,
            &json!({"schema":1,"id":2,"result":{"Ok":{"op":"extract","dependencies":[bad]}}}),
        )?;
        Ok(())
    })
    .unwrap();
    assert_eq!(
        client.extract("package.json", "{}").unwrap_err(),
        "invalid provider response"
    );
}
