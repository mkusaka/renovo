//! A datasource line, a package line, then opaque response bytes.
use renovo::registry::{planning_releases_for, releases, releases_for};

fn normalized(names: &[String]) {
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
    for name in names {
        assert!((1..=512).contains(&name.len()));
        assert!(!name.chars().any(char::is_control));
    }
}

pub fn check(input: &[u8]) {
    if input.len() > 65536 {
        return;
    }
    if let Some(frame) = input.strip_prefix(b"@route\n") {
        check_route(frame);
        return;
    }
    if let Some(body) = input.strip_prefix(b"@quay-pages\n") {
        check_quay(body);
        return;
    }
    let mut parts = input.splitn(3, |byte| *byte == b'\n');
    let (Some(source), Some(package), Some(body)) = (parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    let (Ok(source), Ok(package)) = (std::str::from_utf8(source), std::str::from_utf8(package))
    else {
        return;
    };
    if source.len() > 128 || package.len() > 512 {
        return;
    }
    if let Ok(names) = releases(source, body) {
        normalized(&names);
    }
    if let Ok(bound) = releases_for(source, package, body) {
        assert!(!package.trim().is_empty() && !package.chars().any(char::is_control));
        normalized(&bound);
        if source == "docker" {
            let mut page = planning_releases_for(source, package, body).unwrap();
            page.sort_unstable();
            assert_eq!(page, bound);
        }
        // Parsing a supplied page must not depend on any previous request.
        assert_eq!(releases_for(source, package, body), Ok(bound));
    }
}

// The dry-run entry point cannot construct a transport. For any accepted
// frame, injecting a bearer or a second field must invalidate admission.
fn check_route(frame: &[u8]) {
    use renovo::isolation::lookup::check_route as validate;
    if validate(frame).is_err() {
        return;
    }
    let start = frame.iter().position(|&byte| byte == b'{').unwrap() + 1;
    for prefix in [br#""bearer":null,"#.as_slice(), br#""j\u006fb":{},"#] {
        let candidate = [&frame[..start], prefix, &frame[start..]].concat();
        assert!(validate(candidate.as_slice()).is_err());
    }
    assert!(validate([frame, b"{}"].concat().as_slice()).is_err());
}

fn check_quay(body: &[u8]) {
    use renovo::registry::planning_quay_pages;
    use std::collections::BTreeMap;
    const PACKAGE: &str = "quay.io/team/fixture";
    let Ok(tags) = planning_quay_pages(PACKAGE, body) else {
        return;
    };
    let mut input: serde_json::Value = serde_json::from_slice(body).unwrap();
    assert_eq!(planning_quay_pages(PACKAGE, body), Ok(tags.clone()));
    let mut positions = BTreeMap::new();
    let mut position = 0;
    for page in input["pages"].as_array().unwrap() {
        for tag in page["response"]["tags"].as_array().unwrap() {
            let name = tag["name"].as_str().unwrap();
            assert!((1..=512).contains(&name.len()) && !name.chars().any(char::is_control));
            positions.insert(name.to_owned(), position);
            position += 1;
        }
    }
    let mut expected: Vec<_> = positions.into_iter().collect();
    expected.sort_by_key(|(_, index)| *index);
    assert_eq!(
        tags,
        expected
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    );
    // Dropping the final page cannot leave a complete catalog.
    input["pages"].as_array_mut().unwrap().pop();
    assert!(planning_quay_pages(PACKAGE, &serde_json::to_vec(&input).unwrap()).is_err());
    assert!(planning_quay_pages("quay.io/team/other", body).is_err());
}
