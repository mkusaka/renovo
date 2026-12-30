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
