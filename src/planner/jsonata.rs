//! A closed set of JSONata comparison and membership predicates. No expression runtime.
use crate::Dependency;
use serde::{Deserialize, Deserializer, de::Error};

#[derive(PartialEq, Eq)]
enum Field {
    Manager,
    Datasource,
    PackageName,
    PackageFile,
    CurrentValue,
    DepName,
    DepType,
    Platform,
}

struct Term {
    field: Field,
    expected: Expected,
    negated: bool,
}

enum Expected {
    Exact(Box<str>),
    Contains(Box<str>),
    Any(Box<[Box<str>]>),
    Segment(Box<Segment>),
}

enum Selection {
    Index(u8),
    Before,
    After,
}

struct Segment {
    delimiter: Box<str>,
    selection: Selection,
    expected: Box<str>,
}

impl Expected {
    fn accepts(&self, actual: &str) -> bool {
        match self {
            Self::Segment(part) => {
                let delimiter = part.delimiter.as_ref();
                let selected = match part.selection {
                    Selection::Index(index) => actual.split(delimiter).nth(usize::from(index)),
                    Selection::Before => Some(
                        actual
                            .split_once(delimiter)
                            .map_or(actual, |(head, _)| head),
                    ),
                    Selection::After => Some(
                        actual
                            .split_once(delimiter)
                            .map_or(actual, |(_, tail)| tail),
                    ),
                };
                selected == Some(part.expected.as_ref())
            }
            Self::Exact(value) => value.as_ref() == actual,
            Self::Contains(value) => actual.contains(value.as_ref()),
            Self::Any(values) => values.iter().any(|value| value.as_ref() == actual),
        }
    }
}

pub(super) struct Expressions(Vec<Vec<Term>>);

#[derive(PartialEq, Eq)]
pub(super) enum Outcome {
    Match,
    NeedType,
    Miss,
}

// Only classify canonical HTTPS metadata already checked by validate_source.
// The pinned platform heuristic has no authority to choose a network target.
fn platform(source: &str) -> Option<&'static str> {
    let host = source.strip_prefix("https://")?.split(['/', ':']).next()?;
    if host == "dev.azure.com" || host.ends_with(".visualstudio.com") {
        return Some("azure");
    }
    if matches!(host, "bitbucket.com" | "bitbucket.org") {
        return Some("bitbucket");
    }
    if host.contains("bitbucket") {
        return Some("bitbucket-server");
    }
    if matches!(host, "codeberg.org" | "codefloe.com") {
        return Some("forgejo");
    }
    ["forgejo", "gitea", "github", "gitlab"]
        .into_iter()
        .find(|family| host.contains(*family))
}

impl Expressions {
    pub(super) fn uses_platform(&self) -> bool {
        self.0
            .iter()
            .flatten()
            .any(|term| term.field == Field::Platform)
    }

    pub(super) fn uses_dep_name(&self) -> bool {
        self.0
            .iter()
            .flatten()
            .any(|term| term.field == Field::DepName)
    }

    // Defer only a clause whose other terms match. A complete alternative
    // wins even if an earlier term would need an unavailable manifest role.
    pub(super) fn evaluate(
        &self,
        dep: &Dependency,
        dep_name: &str,
        dep_type: Option<&str>,
        source: Option<&str>,
    ) -> Outcome {
        let mut result = Outcome::Miss;
        'alternatives: for terms in &self.0 {
            let mut pending = false;
            for term in terms {
                let actual: &str = match term.field {
                    Field::Manager => &dep.manager,
                    Field::Datasource => &dep.datasource,
                    Field::PackageName => &dep.name,
                    Field::PackageFile => &dep.file,
                    Field::CurrentValue => &dep.current,
                    Field::DepName => dep_name,
                    Field::Platform => match source.and_then(platform) {
                        Some(label) => label,
                        None => continue 'alternatives,
                    },
                    Field::DepType => match dep_type {
                        Some(value) => value,
                        None => {
                            pending = true;
                            continue;
                        }
                    },
                };
                // Only invert a comparison after its field has been resolved.
                if term.expected.accepts(actual) == term.negated {
                    continue 'alternatives;
                }
            }
            if !pending {
                return Outcome::Match;
            }
            result = Outcome::NeedType;
        }
        result
    }
}

fn literal(field: &Field, raw: &str) -> Option<Box<str>> {
    let raw = raw.trim();
    let quote = raw.chars().next().filter(|ch| matches!(ch, '\'' | '"'))?;
    let literal = raw.strip_prefix(quote)?.strip_suffix(quote)?;
    if *field == Field::Platform
        && !matches!(
            literal,
            "github" | "gitlab" | "forgejo" | "gitea" | "azure" | "bitbucket" | "bitbucket-server"
        )
    {
        return None;
    }
    if literal.is_empty()
        || !literal
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@./+:-".contains(&b))
    {
        return None;
    }
    Some(literal.into())
}

fn conjunction(text: &str) -> Option<Vec<Term>> {
    let mut terms = Vec::<Term>::new();
    for token in text.split(" and ") {
        let token = token.trim();
        let not = token.strip_prefix("$not(");
        let token = match not {
            Some(inner) => inner.strip_suffix(')')?.trim(),
            None => token,
        };
        let contains = token.strip_prefix("$contains(");
        let (key, raw, membership) = if let Some(args) = contains {
            let (key, raw) = args.strip_suffix(')')?.split_once(',')?;
            (key, raw, false)
        } else if let Some((key, raw)) = token.split_once(" in ") {
            (key, raw, true)
        } else {
            let (key, raw) = token.split_once('=')?;
            (key, raw, false)
        };
        let unequal = key.strip_suffix('!');
        let key = unequal.unwrap_or(key).trim();
        // Select a single literal segment. No regular expressions, evaluated
        // indices, paths or conversion of absent positions to empty strings.
        let (key, segment) = if let Some(args) = key.strip_prefix("$split(") {
            if contains.is_some() || membership || unequal.is_some() || not.is_some() {
                return None;
            }
            let (args, index) = args.strip_suffix(']')?.split_once(")[")?;
            let (name, delimiter) = args.split_once(',')?;
            let index = index.trim();
            if (index.len() > 1 && index.starts_with('0'))
                || !index.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            (
                name.trim(),
                Some((delimiter, Selection::Index(index.parse::<u8>().ok()?))),
            )
        } else if let Some((args, selection)) = key
            .strip_prefix("$substringBefore(")
            .map(|args| (args, Selection::Before))
            .or_else(|| {
                key.strip_prefix("$substringAfter(")
                    .map(|args| (args, Selection::After))
            })
        {
            if contains.is_some() || membership || unequal.is_some() || not.is_some() {
                return None;
            }
            let (name, delimiter) = args.strip_suffix(')')?.split_once(',')?;
            (name.trim(), Some((delimiter, selection)))
        } else {
            (key, None)
        };
        let field = match key {
            "manager" => Field::Manager,
            "datasource" => Field::Datasource,
            "packageName" => Field::PackageName,
            "packageFile" => Field::PackageFile,
            "currentValue" => Field::CurrentValue,
            "depName" => Field::DepName,
            "depType" => Field::DepType,
            "$detectPlatform(sourceUrl)" => Field::Platform,
            _ => return None,
        };
        if terms.iter().any(|term| term.field == field) {
            return None;
        }
        if not.is_some() && field == Field::Platform {
            return None;
        }
        let expected = if let Some((delimiter, selection)) = segment {
            if field == Field::Platform {
                return None;
            }
            Expected::Segment(Box::new(Segment {
                delimiter: literal(&field, delimiter)?,
                selection,
                expected: literal(&field, raw)?,
            }))
        } else if unequal.is_some() {
            if membership || contains.is_some() || field == Field::Platform {
                return None;
            }
            Expected::Exact(literal(&field, raw)?)
        } else if contains.is_some() {
            if field == Field::Platform {
                return None;
            }
            Expected::Contains(literal(&field, raw)?)
        } else if membership {
            let list = raw.trim().strip_prefix('[')?.strip_suffix(']')?;
            let mut values = Vec::new();
            for item in list.split(',') {
                if values.len() == 32 {
                    return None;
                }
                values.push(literal(&field, item)?);
            }
            Expected::Any(values.into_boxed_slice())
        } else {
            Expected::Exact(literal(&field, raw)?)
        };
        terms.push(Term {
            field,
            expected,
            negated: not.is_some() ^ unequal.is_some(),
        });
    }
    Some(terms)
}

impl<'de> Deserialize<'de> for Expressions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = Vec::<String>::deserialize(deserializer)?;
        if !(1..=32).contains(&values.len()) {
            return Err(D::Error::custom("invalid matchJsonata list"));
        }
        let mut alternatives = Vec::with_capacity(values.len());
        for text in values {
            if text.len() > 512 || !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control()) {
                return Err(D::Error::custom("invalid matchJsonata expression"));
            }
            // Spaces are excluded from literals. Split the lower-precedence
            // operator first and bound all disjuncts across the entire rule.
            for clause in text.split(" or ") {
                if alternatives.len() >= 32 {
                    return Err(D::Error::custom("too many matchJsonata alternatives"));
                }
                let terms = conjunction(clause)
                    .ok_or_else(|| D::Error::custom("unsupported matchJsonata condition"))?;
                alternatives.push(terms);
            }
        }
        Ok(Self(alternatives))
    }
}
