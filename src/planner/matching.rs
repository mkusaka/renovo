//! Compile glob and regular-expression matchers once per configuration.
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::{Regex, RegexBuilder};
use semver::{Version, VersionReq};
use serde::{Deserialize, Deserializer, de::Error};

fn regex(pattern: &str) -> Result<Option<Regex>, String> {
    let Some(rest) = pattern.strip_prefix('/') else {
        return Ok(None);
    };
    let (source, insensitive) = if let Some(expr) = rest.strip_suffix("/i") {
        (expr, true)
    } else if let Some(expr) = rest.strip_suffix('/') {
        (expr, false)
    } else {
        return Err("unsupported regex flags or missing delimiter".into());
    };
    RegexBuilder::new(source)
        .case_insensitive(insensitive)
        .size_limit(1024 * 1024)
        .build()
        .map(Some)
        .map_err(|_| "invalid regular expression".into())
}

pub(super) enum Constraint {
    Range(VersionReq),
    Pattern(Regex, bool),
}

impl Constraint {
    pub fn matches(&self, version: &Version) -> bool {
        match self {
            Self::Range(req) => req.matches(version),
            Self::Pattern(re, invert) => re.is_match(&version.to_string()) != *invert,
        }
    }
}

impl<'de> Deserialize<'de> for Constraint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let pat = text.strip_prefix('!').unwrap_or(&text);
        if let Some(re) = regex(pat).map_err(D::Error::custom)? {
            return Ok(Self::Pattern(re, pat != text));
        }
        VersionReq::parse(&text)
            .map(Self::Range)
            .map_err(D::Error::custom)
    }
}

#[derive(Default)]
struct Set {
    globs: Option<GlobSet>,
    patterns: Vec<Regex>,
}
impl Set {
    fn matches(&self, value: &str) -> bool {
        self.globs.as_ref().is_some_and(|set| set.is_match(value))
            || self.patterns.iter().any(|re| re.is_match(value))
    }
    fn compile<E: Error>(patterns: Vec<String>) -> Result<Self, E> {
        let mut set = Self::default();
        let mut builder = GlobSetBuilder::new();
        for pat in patterns {
            if pat.is_empty() {
                return Err(E::custom("empty matcher"));
            }
            if let Some(re) = regex(&pat).map_err(E::custom)? {
                set.patterns.push(re);
            } else {
                builder.add(
                    GlobBuilder::new(&pat)
                        .case_insensitive(true)
                        .build()
                        .map_err(E::custom)?,
                );
            }
        }
        let globs = builder.build().map_err(E::custom)?;
        if !globs.is_empty() {
            set.globs = Some(globs);
        }
        Ok(set)
    }
}

#[derive(Default)]
pub(super) struct Patterns {
    include: Option<Set>,
    exclude: Set,
}

impl Patterns {
    pub fn matches(&self, value: &str) -> bool {
        self.include.as_ref().is_none_or(|yes| yes.matches(value)) && !self.exclude.matches(value)
    }
}

impl<'de> Deserialize<'de> for Patterns {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let patterns = Vec::<String>::deserialize(d)?;
        if patterns.is_empty() {
            return Err(D::Error::custom("empty matcher array"));
        }
        let mut yes = Vec::new();
        let mut no = Vec::new();
        for pattern in patterns {
            if let Some(neg) = pattern.strip_prefix('!') {
                no.push(neg.to_owned());
            } else {
                yes.push(pattern);
            }
        }
        Ok(Self {
            include: if yes.is_empty() {
                None
            } else {
                Some(Set::compile(yes)?)
            },
            exclude: Set::compile(no)?,
        })
    }
}

pub(super) struct Current(Set, bool);
impl Current {
    pub fn matches(&self, value: &str) -> bool {
        self.0.matches(value) != self.1
    }
}
impl<'de> Deserialize<'de> for Current {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let pat = text.strip_prefix('!').unwrap_or(&text);
        Ok(Self(Set::compile(vec![pat.to_owned()])?, pat != text))
    }
}
