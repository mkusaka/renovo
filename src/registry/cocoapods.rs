//! CocoaPods Trunk overview. The public response contains owner details.
//! Discard them in the decoder and return only the published version names.
use crate::unique_json::object;
use serde::{Deserialize, de::IgnoredAny};
use std::collections::BTreeSet;

const INVALID: &str = "invalid CocoaPods overview";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page<'a> {
    #[serde(borrow)]
    versions: Vec<Row<'a>>,
    #[serde(rename = "owners")]
    _owners: IgnoredAny,
}

#[derive(Deserialize)]
struct Row<'a>(#[serde(borrow, deserialize_with = "object")] Version<'a>);

#[derive(Deserialize)]
struct Version<'a> {
    name: &'a str,
}

pub(crate) fn releases(body: &[u8]) -> Result<Vec<String>, String> {
    let page: Page<'_> = crate::unique_json::from_object(body).map_err(|_| INVALID)?;
    let mut names = BTreeSet::new();
    for Row(version) in page.versions {
        let name = version.name;
        super::validate_name(name)?;
        if !name.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b))
            || !names.insert(name)
        {
            return Err(INVALID.into());
        }
    }
    if names.is_empty() {
        return Err(INVALID.into());
    }
    Ok(names.into_iter().map(str::to_owned).collect())
}
