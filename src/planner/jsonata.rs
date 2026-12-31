//! A closed set of JSONata comparison and membership predicates. No expression runtime.
use crate::Dependency;
use serde::{Deserialize, Deserializer, de::Error};

#[derive(PartialEq, Eq)]
enum Field {
    Categories,
    Manager,
    Datasource,
    PackageName,
    PackageFile,
    CurrentValue,
    DepName,
    DepType,
    Platform,
    SourceUrl,
}

struct Term {
    field: Field,
    expected: Expected,
    negated: bool,
}

enum Expected {
    Exact(Box<str>),
    Patterns(Box<super::matching::Selector>),
    Lower(Box<str>),
    Upper(Box<str>),
    Length(LengthComparison, u16),
    Substring {
        start: i32,
        length: Option<u16>,
        expected: Box<str>,
    },
    Count(Box<str>, u16),
    Contains(Box<str>),
    Any(Box<[Box<str>]>),
    Segment(Box<Segment>),
}

enum LengthComparison {
    Equal,
    Less,
    AtMost,
    Greater,
    AtLeast,
}

impl LengthComparison {
    fn matches(&self, length: usize, expected: usize) -> bool {
        match self {
            Self::Equal => length == expected,
            Self::Less => length < expected,
            Self::AtMost => length <= expected,
            Self::Greater => length > expected,
            Self::AtLeast => length >= expected,
        }
    }
}

enum Selection {
    Index(u8),
    FromEnd(u8),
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
                    Selection::FromEnd(distance) => {
                        // Count forward first. Splitting from the right would
                        // change the chosen delimiter when matches overlap.
                        let mut fields = actual.split(delimiter);
                        fields
                            .clone()
                            .count()
                            .checked_sub(usize::from(distance))
                            .and_then(|index| fields.nth(index))
                    }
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
            // Only the input is converted. Comparing to a mixed-case literal
            // must not silently turn into a case-insensitive comparison.
            Self::Lower(value) => actual
                .chars()
                .flat_map(char::to_lowercase)
                .eq(value.chars()),
            Self::Upper(value) => actual
                .chars()
                .flat_map(char::to_uppercase)
                .eq(value.chars()),
            Self::Length(comparison, size) => {
                comparison.matches(actual.chars().count(), usize::from(*size))
            }
            Self::Substring {
                start,
                length,
                expected,
            } => {
                // Count Unicode code points. A start before the beginning
                // is clamped to zero, as in the pinned JSONata runtime.
                let offset = if *start < 0 {
                    actual
                        .chars()
                        .count()
                        .saturating_sub(start.unsigned_abs() as usize)
                } else {
                    *start as usize
                };
                actual
                    .chars()
                    .skip(offset)
                    .take(length.map_or(usize::MAX, usize::from))
                    .eq(expected.chars())
            }
            Self::Count(delimiter, size) => {
                actual.split(delimiter.as_ref()).count() == usize::from(*size)
            }
            Self::Patterns(patterns) => patterns.matches(actual),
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
    pub(super) fn uses_source(&self) -> bool {
        self.0
            .iter()
            .flatten()
            .any(|term| matches!(term.field, Field::Platform | Field::SourceUrl))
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
                    Field::Categories => {
                        // The helper matches any one category against the
                        // entire list before applying an outer negation.
                        let found = super::categories::categories(&dep.manager)
                            .iter()
                            .any(|category| term.expected.accepts(category));
                        if found == term.negated {
                            continue 'alternatives;
                        }
                        continue;
                    }
                    Field::Manager => &dep.manager,
                    Field::Datasource => &dep.datasource,
                    Field::PackageName => &dep.name,
                    Field::PackageFile => &dep.file,
                    Field::CurrentValue => &dep.current,
                    Field::DepName => dep_name,
                    Field::SourceUrl => match source {
                        Some(url) => url,
                        None => continue 'alternatives,
                    },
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
    let literal = string_literal(raw)?;
    if *field == Field::Platform
        && !matches!(
            literal,
            "github" | "gitlab" | "forgejo" | "gitea" | "azure" | "bitbucket" | "bitbucket-server"
        )
    {
        return None;
    }
    Some(literal.into())
}

fn string_literal(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    let quote = raw.chars().next().filter(|ch| matches!(ch, '\'' | '"'))?;
    let literal = raw.strip_prefix(quote)?.strip_suffix(quote)?;
    if literal.is_empty()
        || !literal
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@./+:-".contains(&b))
    {
        return None;
    }
    Some(literal)
}

// A pure positive update-type predicate is false until lookup has
// classified a candidate. Lower it to the planner's existing type filter
// rather than testing the dependency before it has a target version.
pub(super) fn update_types(items: &[serde_json::Value], allow_flags: bool) -> Option<Vec<String>> {
    let mut kinds = Vec::new();
    let mut clauses = 0;
    for item in items {
        let text = item.as_str()?;
        if text.len() > 512 || !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control()) {
            return None;
        }
        for raw in text.split(" or ") {
            clauses += 1;
            if clauses > 32 {
                return None;
            }
            let condition = raw.trim();
            if allow_flags && condition.starts_with("is") {
                let flag = match condition.split_once('=') {
                    None => condition,
                    Some((field, value)) if value.trim() == "true" => field.trim_end(),
                    _ => return None,
                };
                let kind = match flag {
                    "isMajor" => "major",
                    "isMinor" => "minor",
                    "isPatch" => "patch",
                    "isDigest" => "digest",
                    "isPinDigest" => "pinDigest",
                    _ => return None,
                };
                if !kinds.iter().any(|value| value == kind) {
                    kinds.push(kind.to_owned());
                }
                continue;
            }
            let tail = condition.strip_prefix("updateType")?;
            let list = if let Some(single) = tail.trim_start().strip_prefix('=') {
                if single.contains(',') {
                    return None;
                }
                single
            } else {
                tail.strip_prefix(" in ")?
                    .trim()
                    .strip_prefix('[')?
                    .strip_suffix(']')?
            };
            for (index, entry) in list.split(',').enumerate() {
                let value = string_literal(entry)?;
                if index >= 32
                    || !matches!(value, "major" | "minor" | "patch" | "digest" | "pinDigest")
                {
                    return None;
                }
                if !kinds.iter().any(|kind| kind == value) {
                    kinds.push(value.to_owned());
                }
            }
        }
    }
    (!kinds.is_empty()).then_some(kinds)
}

// (A and X) or (A and Y) can be evaluated as A and (X or Y).
// Requiring identical type sets prevents a condition on one dependency
// from applying to a different update type in another alternative.
pub(super) fn split_update_types(
    items: &[serde_json::Value],
) -> Option<(Vec<String>, Vec<String>)> {
    split_kinds(items, true)
}

fn split_kinds(
    items: &[serde_json::Value],
    allow_flags: bool,
) -> Option<(Vec<String>, Vec<String>)> {
    if let Some(kinds) = update_types(items, allow_flags) {
        return Some((kinds, Vec::new()));
    }
    let first = items.first()?.as_str()?;
    if !first.contains(" and ") || !(first.contains("updateType") || first.contains("is")) {
        return None;
    }
    let mut common = None;
    let mut remaining = Vec::new();
    for item in items {
        let text = item.as_str()?;
        if text.len() > 512 || !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control()) {
            return None;
        }
        for clause in text.split(" or ") {
            if remaining.len() == 32 {
                return None;
            }
            let mut kind = None;
            let mut terms = Vec::new();
            for token in clause.split(" and ").map(str::trim) {
                if token.starts_with("updateType") || token.starts_with("is") {
                    if kind.replace(token).is_some() {
                        return None;
                    }
                } else {
                    terms.push(token);
                }
            }
            if terms.is_empty() {
                return None;
            }
            let mut kinds = update_types(&[serde_json::Value::String(kind?.into())], allow_flags)?;
            kinds.sort_unstable();
            match &common {
                Some(previous) if previous != &kinds => return None,
                None => common = Some(kinds),
                _ => {}
            }
            remaining.push(terms.join(" and "));
        }
    }
    Some((common?, remaining))
}

// The read-only best-practices probes have an updateType but no isMajor,
// isMinor, etc. The custom regex probe also lacks a dependency type.
pub(super) fn supports_policy_probe(value: &serde_json::Value) -> bool {
    let Some(items) = value.as_array() else {
        return false;
    };
    let residual = if let Some((_, remaining)) = split_kinds(items, false) {
        if remaining.is_empty() {
            return true;
        }
        serde_json::json!(remaining)
    } else {
        value.clone()
    };
    serde_json::from_value::<Expressions>(residual).is_ok_and(|expr| {
        expr.0.iter().flatten().all(|term| {
            matches!(
                term.field,
                Field::Manager
                    | Field::Datasource
                    | Field::DepName
                    | Field::PackageName
                    | Field::CurrentValue
            )
        })
    })
}

fn size_literal(raw: &str) -> Option<u16> {
    let number = raw.trim();
    if (number.len() > 1 && number.starts_with('0')) || !number.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    number.parse().ok()
}

// Return a single field reference and a precompiled comparison. The fixed
// count/split shape does not admit arbitrary subexpressions.
fn string_test<'a>(key: &'a str, raw: &str) -> Option<(&'a str, Expected)> {
    let call = key.strip_suffix(')')?;
    if let Some(field) = call.strip_prefix("$lowercase(") {
        return Some((field.trim(), Expected::Lower(string_literal(raw)?.into())));
    }
    if let Some(field) = call.strip_prefix("$uppercase(") {
        return Some((field.trim(), Expected::Upper(string_literal(raw)?.into())));
    }
    if let Some(field) = call.strip_prefix("$length(") {
        return Some((
            field.trim(),
            Expected::Length(LengthComparison::Equal, size_literal(raw)?),
        ));
    }
    if let Some(args) = call.strip_prefix("$substring(") {
        let mut parts = args.split(',').map(str::trim);
        let field = parts.next()?;
        let index = parts.next()?;
        let start = if let Some(distance) = index.strip_prefix('-') {
            if distance.starts_with(char::is_whitespace) {
                return None;
            }
            let offset = size_literal(distance)?;
            if offset == 0 {
                return None;
            }
            -i32::from(offset)
        } else {
            i32::from(size_literal(index)?)
        };
        let length = match parts.next() {
            Some(requested) => Some(size_literal(requested)?),
            None => None,
        };
        if parts.next().is_some() {
            return None;
        }
        return Some((
            field,
            Expected::Substring {
                start,
                length,
                expected: string_literal(raw)?.into(),
            },
        ));
    }
    let (field, delimiter) = call
        .strip_prefix("$count($split(")?
        .strip_suffix(')')?
        .split_once(',')?;
    Some((
        field.trim(),
        Expected::Count(string_literal(delimiter)?.into(), size_literal(raw)?),
    ))
}

// Renovate's helper calls the same list matcher used by package names.
// Restrict the input to one field and a literal pattern or literal array.
fn pattern_test(raw: &str) -> Option<Expected> {
    let raw = raw.trim();
    let items = if let Some(array) = raw.strip_prefix('[') {
        array.strip_suffix(']')?
    } else {
        if raw.contains(',') {
            return None;
        }
        raw
    };
    let mut values = Vec::new();
    for item in items.split(',') {
        let item = item.trim();
        let quote = item.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        let pattern = item.strip_prefix(quote)?.strip_suffix(quote)?;
        let matcher = pattern.strip_prefix('!').unwrap_or(pattern);
        let regex = matcher.starts_with('/');
        let union = !regex && matcher.contains("@(");
        if values.len() == 32
            || matcher.is_empty()
            || !matcher.bytes().all(|b| {
                b.is_ascii_alphanumeric()
                    || b"_@./+:-*?".contains(&b)
                    || regex && b"^$".contains(&b)
                    || union && b"()|".contains(&b)
            })
        {
            return None;
        }
        values.push(serde_json::Value::String(pattern.to_owned()));
    }
    super::config::normalize_patterns(&mut values).ok()?;
    let patterns = serde_json::from_value(serde_json::Value::Array(values)).ok()?;
    Some(Expected::Patterns(Box::new(patterns)))
}

// Parse only the fixed length expression, with no computed field or bound.
fn length_order(token: &str) -> Option<(&str, &str, LengthComparison)> {
    let field = token.strip_prefix("$length(")?;
    let (field, tail) = field.split_once(')')?;
    let tail = tail.trim_start();
    for (operator, comparison) in [
        ("<=", LengthComparison::AtMost),
        (">=", LengthComparison::AtLeast),
        ("<", LengthComparison::Less),
        (">", LengthComparison::Greater),
    ] {
        if let Some(bound) = tail.strip_prefix(operator) {
            return Some((field.trim(), bound, comparison));
        }
    }
    None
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
        if let Some(raw) = token.strip_suffix(" in categories") {
            if terms.iter().any(|term| term.field == Field::Categories) {
                return None;
            }
            terms.push(Term {
                field: Field::Categories,
                expected: Expected::Exact(string_literal(raw)?.into()),
                negated: not.is_some(),
            });
            continue;
        }
        let patterns = token.strip_prefix("$matchRegexOrGlob(");
        let contains = token.strip_prefix("$contains(");
        let predicate = contains.or(patterns);
        let order = length_order(token);
        let (key, raw, membership) = if let Some((field, bound, _)) = &order {
            (*field, *bound, false)
        } else if let Some(args) = predicate {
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
            if predicate.is_some() || membership || unequal.is_some() || not.is_some() {
                return None;
            }
            let (args, index) = args.strip_suffix(']')?.split_once(")[")?;
            let (name, delimiter) = args.split_once(',')?;
            let index = index.trim();
            let distance = index.strip_prefix('-');
            let digits = distance.unwrap_or(index);
            if (digits.len() > 1 && digits.starts_with('0'))
                || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let number = digits.parse::<u8>().ok()?;
            let selection = if distance.is_some() {
                if number == 0 {
                    return None;
                }
                Selection::FromEnd(number)
            } else {
                Selection::Index(number)
            };
            (name.trim(), Some((delimiter, selection)))
        } else if let Some((args, selection)) = key
            .strip_prefix("$substringBefore(")
            .map(|args| (args, Selection::Before))
            .or_else(|| {
                key.strip_prefix("$substringAfter(")
                    .map(|args| (args, Selection::After))
            })
        {
            if predicate.is_some() || membership || unequal.is_some() || not.is_some() {
                return None;
            }
            let (name, delimiter) = args.strip_suffix(')')?.split_once(',')?;
            (name.trim(), Some((delimiter, selection)))
        } else {
            (key, None)
        };
        let (key, comparison) = if let Some((_, _, order)) = order {
            if segment.is_some() || not.is_some() || unequal.is_some() {
                return None;
            }
            (key, Some(Expected::Length(order, size_literal(raw)?)))
        } else if let Some((field, test)) = string_test(key, raw) {
            if segment.is_some()
                || predicate.is_some()
                || membership
                || ((unequal.is_some() || not.is_some())
                    && !matches!(test, Expected::Lower(_) | Expected::Upper(_)))
            {
                return None;
            }
            (field, Some(test))
        } else {
            (key, None)
        };
        let field = match key {
            "categories" if patterns.is_some() => Field::Categories,
            "manager" => Field::Manager,
            "datasource" => Field::Datasource,
            "packageName" => Field::PackageName,
            "packageFile" => Field::PackageFile,
            "currentValue" => Field::CurrentValue,
            "depName" => Field::DepName,
            "depType" => Field::DepType,
            "$detectPlatform(sourceUrl)" => Field::Platform,
            // $count(undefined) is zero. The planner never treats a
            // missing URL as an empty sequence.
            "sourceUrl"
                if not.is_none()
                    && unequal.is_none()
                    && !matches!(comparison, Some(Expected::Count(_, 0))) =>
            {
                Field::SourceUrl
            }
            _ => return None,
        };
        if terms.iter().any(|term| term.field == field) {
            return None;
        }
        if not.is_some() && field == Field::Platform {
            return None;
        }
        let expected = if let Some(test) = comparison {
            if field == Field::Platform {
                return None;
            }
            test
        } else if let Some((delimiter, selection)) = segment {
            if field == Field::Platform {
                return None;
            }
            Expected::Segment(Box::new(Segment {
                delimiter: literal(&field, delimiter)?,
                selection,
                expected: literal(&field, raw)?,
            }))
        } else if unequal.is_some() {
            if membership || predicate.is_some() || field == Field::Platform {
                return None;
            }
            Expected::Exact(literal(&field, raw)?)
        } else if patterns.is_some() {
            if field == Field::Platform {
                return None;
            }
            pattern_test(raw)?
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
