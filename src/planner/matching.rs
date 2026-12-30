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
    Ranges(Vec<VersionReq>),
    Pattern(Regex, bool),
}

impl Constraint {
    pub(super) fn matches_observed(&self, version: &Version, tag: Option<&str>) -> bool {
        let Some(raw) = tag else {
            return self.matches(version);
        };
        match self {
            Self::Pattern(re, invert) => re.is_match(raw) != *invert,
            // Underscores projected internally as dashes are not SemVer.
            Self::Ranges(_) => !version.pre.as_str().contains('-') && self.matches(version),
        }
    }

    pub fn matches(&self, version: &Version) -> bool {
        match self {
            Self::Ranges(reqs) => reqs.iter().any(|req| req.matches(version)),
            Self::Pattern(re, invert) => re.is_match(&version.to_string()) != *invert,
        }
    }
}

fn version_literal(text: &str) -> bool {
    super::numeric_pin(text).is_some() || Version::parse(text).is_ok()
}

impl<'de> Deserialize<'de> for Constraint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let pat = text.strip_prefix('!').unwrap_or(&text);
        if let Some(re) = regex(pat).map_err(D::Error::custom)? {
            return Ok(Self::Pattern(re, pat != text));
        }
        let ranges = text
            .split("||")
            .map(|range| {
                let raw = range.trim();
                // A bare numeric prefix restricts its declared components.
                // VersionReq would treat 1.2 as ^1.2 and allow 1.3.0.
                let normalized = if version_literal(raw) {
                    format!("={raw}")
                } else if let Some((start, end)) = raw.split_once(" - ") {
                    let (start, end) = (start.trim(), end.trim());
                    if !version_literal(start) || !version_literal(end) {
                        return Err(D::Error::custom("invalid inclusive version range"));
                    }
                    format!(">={start}, <={end}")
                } else if !raw.contains(',')
                    && raw.split_whitespace().count() > 1
                    && raw.split_whitespace().all(|part| {
                        part.starts_with(['<', '>', '='])
                            && part.chars().any(|c| c.is_ascii_digit())
                    })
                {
                    raw.split_whitespace().collect::<Vec<_>>().join(", ")
                } else {
                    raw.to_owned()
                };
                VersionReq::parse(&normalized).map_err(D::Error::custom)
            })
            .collect::<Result<Vec<_>, D::Error>>()?;
        Ok(Self::Ranges(ranges))
    }
}

#[derive(Default)]
enum Set {
    #[default]
    Empty,
    Literal(String),
    Compiled {
        globs: Option<GlobSet>,
        patterns: Vec<Regex>,
    },
}
impl Set {
    fn matches(&self, value: &str) -> bool {
        match self {
            Self::Empty => false,
            Self::Literal(text) => text.eq_ignore_ascii_case(value),
            Self::Compiled { globs, patterns } => {
                globs.as_ref().is_some_and(|set| set.is_match(value))
                    || patterns.iter().any(|re| re.is_match(value))
            }
        }
    }
    fn compile<E: Error>(patterns: Vec<String>, segments: bool) -> Result<Self, E> {
        if patterns.is_empty() {
            return Ok(Self::Empty);
        }
        // A single plain manager or package name needs no regex automaton.
        // Keep all path separators, escapes and glob syntax on the general path.
        if let [text] = patterns.as_slice()
            && (1..=256).contains(&text.len())
            && text
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-@+".contains(&c))
        {
            return Ok(Self::Literal(
                patterns.into_iter().next().expect("one literal"),
            ));
        }
        let mut regexes = Vec::new();
        let mut builder = GlobSetBuilder::new();
        for pat in patterns {
            if pat.is_empty() {
                return Err(E::custom("empty matcher"));
            }
            if let Some(re) = regex(&pat).map_err(E::custom)? {
                regexes.push(re);
            } else {
                builder.add(
                    GlobBuilder::new(&pat)
                        .literal_separator(segments)
                        .case_insensitive(true)
                        .build()
                        .map_err(E::custom)?,
                );
            }
        }
        let globs = builder.build().map_err(E::custom)?;
        Ok(Self::Compiled {
            globs: (!globs.is_empty()).then_some(globs),
            patterns: regexes,
        })
    }
}

#[derive(Default)]
pub(crate) struct Patterns<const SEGMENTS: bool = false> {
    include: Option<Set>,
    exclude: Set,
}

impl<const SEGMENTS: bool> Patterns<SEGMENTS> {
    // Only the same plain, ASCII-only singleton as Set::matches. Negation,
    // regex, globs, multi-name lists and unconstrained rules stay general.
    pub(super) fn positive_literal(&self) -> Option<&str> {
        match (&self.include, &self.exclude) {
            (Some(Set::Literal(name)), Set::Empty) => Some(name),
            _ => None,
        }
    }

    pub(super) fn configured(&self) -> bool {
        self.include.is_some() || !matches!(self.exclude, Set::Empty)
    }

    pub fn matches(&self, value: &str) -> bool {
        self.include.as_ref().is_none_or(|yes| yes.matches(value)) && !self.exclude.matches(value)
    }
}

impl<'de, const SEGMENTS: bool> Deserialize<'de> for Patterns<SEGMENTS> {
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
            } else if SEGMENTS && pattern == "*" {
                // Renovate short-circuits an exact positive "*" before minimatch.
                // Its negated counterpart "!*" still uses segment matching.
                yes.push("**".to_owned());
            } else {
                yes.push(pattern);
            }
        }
        Ok(Self {
            include: if yes.is_empty() {
                None
            } else {
                Some(Set::compile(yes, SEGMENTS)?)
            },
            exclude: Set::compile(no, SEGMENTS)?,
        })
    }
}

pub(super) type Selector = Patterns<true>;

// Unlike package names, file lists match case-sensitive path segments.
// A manager's explicit empty array clears that filter even when inherited.
pub(super) enum PathFilter<const EXCLUDE: bool> {
    Cleared,
    Positive(GlobSet, Vec<String>),
    Extended(Patterns),
}

impl<const EXCLUDE: bool> PathFilter<EXCLUDE> {
    pub(super) fn matches(&self, file: &str) -> bool {
        match self {
            Self::Cleared => !EXCLUDE,
            Self::Positive(globs, literals) => {
                globs.is_match(file)
                    || literals.iter().any(|path| {
                        if EXCLUDE {
                            file.contains(path)
                        } else {
                            file == path
                        }
                    })
            }
            Self::Extended(patterns) => patterns.matches(file),
        }
    }
}

impl<'de, const EXCLUDE: bool> Deserialize<'de> for PathFilter<EXCLUDE> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let paths = Vec::<String>::deserialize(d)?;
        if paths.is_empty() {
            return Ok(Self::Cleared);
        }
        // Preserve the existing regex and negation extension as a single
        // list. In particular, built-in directory presets contain regexes.
        if paths.iter().any(|p| p.starts_with(['/', '!'])) {
            let values = serde::de::value::SeqDeserializer::<_, D::Error>::new(paths.into_iter());
            return Patterns::deserialize(values).map(Self::Extended);
        }
        let mut builder = GlobSetBuilder::new();
        for path in &paths {
            if path.is_empty() {
                return Err(D::Error::custom("empty path filter"));
            }
            builder.add(
                GlobBuilder::new(path)
                    .literal_separator(true)
                    .build()
                    .map_err(D::Error::custom)?,
            );
        }
        // The literal fallback also covers valid path names with glob
        // metacharacters. Inclusion uses equality and exclusion uses contains.
        Ok(Self::Positive(
            builder.build().map_err(D::Error::custom)?,
            paths,
        ))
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
        Ok(Self(
            Set::compile(vec![pat.to_owned()], false)?,
            pat != text,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn direct_literals_agree_with_globset() {
        for text in [
            "npm",
            "k",
            "S",
            "cargo",
            "@team",
            ".env",
            "v1.2.3+test",
            "dev_dep",
            "some-lib",
        ] {
            let literal = selector(&[text]);
            let negated = selector(&[&format!("!{text}")]);
            let compiled = selector(&[text, text]);
            assert!(matches!(literal.include, Some(Set::Literal(_))));
            for input in [
                text,
                &text.to_ascii_uppercase(),
                &format!("dir/{text}"),
                &format!("{text}/"),
                &format!("{text}\n"),
                "",
                "K",
                "ſ",
                "日本語",
            ] {
                assert_eq!(
                    literal.matches(input),
                    compiled.matches(input),
                    "{text}: {input}"
                );
                assert_ne!(negated.matches(input), compiled.matches(input));
            }
        }
    }

    fn selector(patterns: &[&str]) -> Selector {
        serde_json::from_value(json!(patterns)).unwrap()
    }

    #[test]
    fn rule_globs_match_a_single_segment_unless_explicitly_recursive() {
        for (pattern, input) in [
            ("*.json", "web/package.json"),
            ("web/*/package.json", "web/a/b/package.json"),
            ("@scope*", "@scope/core"),
            ("*core", "@scope/core"),
            ("https://github.com/*", "https://github.com/example/core"),
            (
                "https://github.com/example/*",
                "https://github.com/example/web/core",
            ),
        ] {
            assert!(!selector(&[pattern]).matches(input));
            assert!(selector(&["*"]).matches(input));
            assert!(selector(&["!*"]).matches(input));
            assert!(!selector(&["!**"]).matches(input));
        }
        assert!(selector(&["**/package.json"]).matches("package.json"));
        assert!(selector(&["https://github.com/**"]).matches("https://github.com/example/core"));
        assert!(selector(&["WEB/*/*.json"]).matches("web/.ci/package.json"));
        assert!(!selector(&["!*"]).matches("package.json"));
    }

    #[test]
    fn rule_exclusions_are_local_to_their_matching_depth() {
        let names = selector(&["**/package.json", "!web/*/package.json", "!/private/i"]);
        assert!(names.matches("web/package.json"));
        assert!(!names.matches("web/.ci/package.json"));
        assert!(names.matches("web/a/b/package.json"));
        assert!(!names.matches("web/a/PRIVATE/package.json"));
        assert!(selector(&["@scope/*", "!@scope/tools"]).matches("@scope/CORE"));
        assert!(!selector(&["@scope/*", "!@scope/tools"]).matches("@scope/tools"));
        let legacy: Patterns = serde_json::from_value(json!(["*.json"])).unwrap();
        assert!(legacy.matches("web/package.json"));
    }

    #[test]
    fn partial_version_filters_do_not_imply_caret() {
        for (pattern, accepted, denied) in [
            ("0", "0.8.0", "1.0.0"),
            ("1.2", "1.2.99", "1.3.0"),
            ("1.2 || 2.3", "2.3.1", "2.4.0"),
            ("^1.2", "1.3.0", "2.0.0"),
            ("1.2.3", "1.2.3", "1.2.4"),
            ("1.2 - 2", "2.99.99", "3.0.0"),
            ("1 - 2.3", "2.3.7", "2.4.0"),
            ("1.2 - 2.3.4", "1.2.0", "1.1.99"),
            ("1.2.3 - 2.3", "2.3.0", "1.2.2"),
        ] {
            let filter: Constraint = serde_json::from_value(json!(pattern)).unwrap();
            assert!(filter.matches(&Version::parse(accepted).unwrap()));
            assert!(!filter.matches(&Version::parse(denied).unwrap()));
        }
    }
}
