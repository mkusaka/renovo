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
