//! Compare the exact installed release with the trusted snapshot clock.
//! Candidate release stability uses its own timestamp in the upgrade loop.
use super::{Age, TimeContext};
use crate::Dependency;
use serde::{
    Deserialize, Deserializer,
    de::{Error, value::StrDeserializer},
};

const MAX_SECONDS: u64 = 8_640_000_000_000;

enum Operator {
    Less,
    AtMost,
    Greater,
    AtLeast,
}
pub(super) struct CurrentAge(Operator, u64);

impl<'de> Deserialize<'de> for CurrentAge {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let input = String::deserialize(deserializer)?;
        let text = input.trim();
        let (operator, rest) = [
            ("<=", Operator::AtMost),
            (">=", Operator::AtLeast),
            ("<", Operator::Less),
            (">", Operator::Greater),
        ]
        .into_iter()
        .find_map(|(prefix, op)| text.strip_prefix(prefix).map(|tail| (op, tail)))
        .ok_or_else(|| D::Error::custom("invalid age comparison"))?;
        let Age(seconds) = Age::deserialize(StrDeserializer::<D::Error>::new(rest))?;
        if seconds > MAX_SECONDS {
            return Err(D::Error::custom("unsupported age duration"));
        }
        Ok(Self(operator, seconds))
    }
}

impl CurrentAge {
    pub(super) fn matches(&self, seconds: i128) -> bool {
        let threshold = i128::from(self.1);
        match self.0 {
            Operator::Less => seconds < threshold,
            Operator::AtMost => seconds <= threshold,
            Operator::Greater => seconds > threshold,
            Operator::AtLeast => seconds >= threshold,
        }
    }
}

pub(super) fn elapsed(
    dep: &Dependency,
    key: &str,
    time: Option<&TimeContext>,
) -> Result<Option<i128>, String> {
    let version = semver::Version::parse(&dep.current)
        .map_err(|_| "matchCurrentAge requires an exact version")?;
    match (dep.manager.as_str(), dep.datasource.as_str()) {
        ("npm", "npm") => {}
        ("pep621" | "pipenv" | "pip_requirements", "pypi")
            if version.pre.is_empty()
                && version.build.is_empty()
                && dep.name.split('-').all(|word| {
                    !word.is_empty()
                        && word
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                }) => {}
        _ => return Err("unsupported current release identity".into()),
    }
    let time = time.ok_or("matchCurrentAge requires a trusted time context")?;
    let published = time
        .published
        .get(key)
        .and_then(|releases| releases.get(&dep.current))
        .copied();
    if time.now > MAX_SECONDS || published.is_some_and(|value| value > MAX_SECONDS) {
        return Err("unsupported current release timestamp".into());
    }
    Ok(published.map(|stamp| i128::from(time.now) - i128::from(stamp)))
}
