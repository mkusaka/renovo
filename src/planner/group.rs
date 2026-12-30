//! A bounded interpolation subset. Repository data is never evaluated as template code.
mod conditions;
mod encoding;

use crate::Dependency;
use conditions::Mask;
use encoding::Encoding;
use serde::{Deserialize, Deserializer, de::Error};

/// A missing option inherits. An explicit null removes the inherited value.
#[derive(Default)]
pub(super) enum Setting<T> {
    #[default]
    Inherit,
    Explicit(Option<T>),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Setting<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Option::deserialize(d).map(Self::Explicit)
    }
}

impl<T> Setting<T> {
    pub fn resolve<'a>(&'a self, previous: Option<&'a T>) -> Option<&'a T> {
        match self {
            Self::Inherit => previous,
            Self::Explicit(value) => value.as_ref(),
        }
    }
}

pub(super) struct GroupName {
    parts: Vec<Part>,
    raw: Option<Box<str>>,
    tests: Box<[conditions::Comparison]>,
}

enum Part {
    Literal(String, Mask),
    Variable(Field, Operation, Mask),
}

enum Operation {
    Original,
    Case(LetterCase),
    Encode(Encoding),
    Replace(Box<Replacement>),
    Lookup(Box<Lookup>),
}

#[derive(Clone, Copy)]
enum LetterCase {
    Lower,
    Upper,
}

struct Lookup {
    case: Option<LetterCase>,
    separator: Box<str>,
    index: u8,
}

impl Lookup {
    // A single documented Handlebars subexpression, with no property
    // access. The separator and index are constants, never input fields.
    fn split_args(args: &str) -> Option<(&str, &str, &str)> {
        let args = args.trim_ascii_start().strip_prefix("(split")?;
        if !args.starts_with(|c: char| c.is_ascii_whitespace()) {
            return None;
        }
        let (field, args) = args
            .trim_ascii_start()
            .split_once(|c: char| c.is_ascii_whitespace())?;
        let (quoted, index) = args.split_once(')')?;
        if !index.starts_with(|c: char| c.is_ascii_whitespace()) {
            return None;
        }
        let quoted = quoted.trim_ascii();
        let quote = quoted.chars().next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let separator = quoted.strip_prefix(quote)?.strip_suffix(quote)?;
        if separator.is_empty()
            || separator.len() > 128
            || !separator
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" /_-@:.".contains(&b))
        {
            return None;
        }
        Some((field, separator, index.trim_ascii()))
    }

    fn indexed(args: &str) -> Option<(&str, &str, u8)> {
        let (field, separator, index) = Self::split_args(args)?;
        if !index.bytes().all(|b| b.is_ascii_digit()) || index.len() > 1 && index.starts_with('0') {
            return None;
        }
        Some((field, separator, index.parse().ok()?))
    }

    fn parse(args: &str, case: Option<LetterCase>) -> Option<(Operation, &str)> {
        let (field, separator, index) = Self::indexed(args)?;
        Some((
            Operation::Lookup(Box::new(Self {
                case,
                separator: separator.into(),
                index,
            })),
            field,
        ))
    }

    fn select<'a>(&self, input: &'a str) -> Result<&'a str, String> {
        if input.len() > 4096 {
            return Err("group name exceeds limit".into());
        }
        Ok(input
            .split(self.separator.as_ref())
            .nth(usize::from(self.index))
            .unwrap_or_default())
    }
}

enum Location {
    Anywhere,
    Start,
    End,
    Whole,
    Scope,
}

struct Replacement {
    case: Option<LetterCase>,
    location: Location,
    find: Box<str>,
    with: Box<str>,
}

// Renovate's replace uses a global regular expression and JS replacement
// syntax. Recognize only forms with a direct bounded string equivalent.
fn argument(text: &str) -> Option<(&str, &str)> {
    let quote = text.chars().next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    let (arg, tail) = text[1..].split_once(quote)?;
    if arg.len() > 128 || !tail.starts_with(|c: char| c.is_ascii_whitespace()) {
        return None;
    }
    Some((arg, tail.trim_ascii_start()))
}

impl Replacement {
    fn parse(args: &str, case: Option<LetterCase>) -> Option<(Operation, &str)> {
        let (find, rest) = argument(args.trim_ascii_start())?;
        let (with, field) = argument(rest)?;
        let plain = |b: u8| b.is_ascii_alphanumeric() || b" /_-@:".contains(&b);
        let (location, find) = if find == "^@[^/]+/" {
            (Location::Scope, "")
        } else {
            let start = find.starts_with('^');
            let end = find.ends_with('$');
            let find = find.strip_prefix('^').unwrap_or(find);
            let find = find.strip_suffix('$').unwrap_or(find);
            if find.is_empty() || !find.bytes().all(plain) {
                return None;
            }
            let location = match (start, end) {
                (false, false) => Location::Anywhere,
                (true, false) => Location::Start,
                (false, true) => Location::End,
                (true, true) => Location::Whole,
            };
            (location, find)
        };
        if !with.bytes().all(|b| plain(b) || b == b'.') {
            return None;
        }
        Some((
            Operation::Replace(Box::new(Self {
                case,
                location,
                find: find.into(),
                with: with.into(),
            })),
            field,
        ))
    }

    fn append(&self, input: &str, output: &mut String) -> Result<(), String> {
        if input.len() > 4096 {
            return Err("group name exceeds limit".into());
        }
        let needle = self.find.as_ref();
        let anchored = match self.location {
            Location::Anywhere => return self.global(input, output),
            Location::Start => input.strip_prefix(needle).map(|tail| ("", tail)),
            Location::End => input.strip_suffix(needle).map(|head| (head, "")),
            Location::Whole => (input == needle).then_some(("", "")),
            Location::Scope => input
                .strip_prefix('@')
                .and_then(|name| name.split_once('/'))
                .filter(|(scope, _)| !scope.is_empty())
                .map(|(_, tail)| ("", tail)),
        };
        let (head, with, tail) = match anchored {
            Some((head, tail)) => (head, self.with.as_ref(), tail),
            None => (input, "", ""),
        };
        if output.len() + head.len() + with.len() + tail.len() > 4096 {
            return Err("group name exceeds limit".into());
        }
        output.push_str(head);
        output.push_str(with);
        output.push_str(tail);
        Ok(())
    }

    fn global(&self, input: &str, output: &mut String) -> Result<(), String> {
        for (index, item) in input.split(self.find.as_ref()).enumerate() {
            let separator = if index == 0 { "" } else { self.with.as_ref() };
            if output.len() + separator.len() + item.len() > 4096 {
                return Err("group name exceeds limit".into());
            }
            output.push_str(separator);
            output.push_str(item);
        }
        Ok(())
    }
}

enum Field {
    Manager,
    Datasource,
    DepName,
    DepType,
    PackageName,
    Sanitized,
    Current,
    Kind,
    Flag(u8),
    File,
    Directory,
    Parent,
}

impl Part {
    fn expression(key: &str, mask: Mask) -> Option<Self> {
        let mut words = key.split_ascii_whitespace();
        let (operation, field) = match words.next()? {
            "lookup" => {
                let (_, args) = key.split_once(|c: char| c.is_ascii_whitespace())?;
                let (op, field) = Lookup::parse(args, None)?;
                return Self::variable(op, field, mask);
            }
            "replace" => {
                let (_, args) = key.split_once(|c: char| c.is_ascii_whitespace())?;
                let (op, field) = Replacement::parse(args, None)?;
                return Self::variable(op, field, mask);
            }
            "encodeURIComponent" => (Operation::Encode(Encoding::Component), words.next()?),
            "encodeBase64" => (Operation::Encode(Encoding::Base64), words.next()?),
            helper @ ("lowercase" | "uppercase") => {
                let case = if helper == "lowercase" {
                    LetterCase::Lower
                } else {
                    LetterCase::Upper
                };
                let field = words.next()?;
                if field == "(replace" {
                    let args = key
                        .strip_prefix(helper)?
                        .trim_ascii_start()
                        .strip_prefix("(replace")?
                        .strip_suffix(')')?;
                    let (op, field) = Replacement::parse(args, Some(case))?;
                    return Self::variable(op, field, mask);
                }
                if field == "(lookup" {
                    let args = key
                        .strip_prefix(helper)?
                        .trim_ascii_start()
                        .strip_prefix("(lookup")?
                        .strip_suffix(')')?;
                    let (op, field) = Lookup::parse(args, Some(case))?;
                    return Self::variable(op, field, mask);
                }
                (Operation::Case(case), field)
            }
            field => (Operation::Original, field),
        };
        if words.next().is_some() {
            return None;
        }
        Self::variable(operation, field, mask)
    }

    fn variable(operation: Operation, field: &str, mask: Mask) -> Option<Self> {
        let raw = matches!(operation, Operation::Original);
        let field = match field {
            "manager" => Field::Manager,
            "datasource" => Field::Datasource,
            "depName" => Field::DepName,
            "depType" => Field::DepType,
            "packageName" => Field::PackageName,
            "depNameSanitized" => Field::Sanitized,
            "currentValue" => Field::Current,
            "updateType" => Field::Kind,
            "packageFile" => Field::File,
            "packageFileDir" => Field::Directory,
            "parentDir" => Field::Parent,
            _ if raw => Field::Flag(conditions::flag(field)?),
            _ => return None,
        };
        Some(Self::Variable(field, operation, mask))
    }
}

impl<'de> Deserialize<'de> for GroupName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let source = String::deserialize(d)?;
        let mut text = source.as_str();
        let mut parts = Vec::new();
        let mut conditions = conditions::Conditions::new();
        let mut tags = 0;
        while let Some((literal, expr)) = text.split_once("{{") {
            tags += 1;
            if literal.contains("}}") || tags > 64 || parts.len() >= 64 {
                return Err(D::Error::custom("invalid group template"));
            }
            if !literal.is_empty() {
                parts.push(Part::Literal(literal.into(), conditions.mask));
            }
            let (body, end) = expr.strip_prefix('{').map_or((expr, "}}"), |s| (s, "}}}"));
            let (key, rest) = body
                .split_once(end)
                .ok_or_else(|| D::Error::custom("unterminated group template"))?;
            let key = key.trim();
            if key.starts_with(['#', '/']) || key == "else" {
                // Handlebars removes standalone block lines and handles
                // escaped openings specially. Do not approximate either.
                if end != "}}" || source.contains(['\n', '\r', '\\']) {
                    return Err(D::Error::custom("unsupported group block delimiter"));
                }
                conditions
                    .apply(key)
                    .ok_or_else(|| D::Error::custom("invalid group conditional"))?;
            } else {
                parts
                    .push(Part::expression(key, conditions.mask).ok_or_else(|| {
                        D::Error::custom("unsupported group template expression")
                    })?);
            }
            if rest.starts_with('}') {
                return Err(D::Error::custom("invalid group template delimiter"));
            }
            text = rest;
        }
        if text.contains("}}") || !conditions.finished() {
            return Err(D::Error::custom("invalid group template"));
        }
        if !text.is_empty() {
            parts.push(Part::Literal(text.into(), conditions.mask));
        }
        // applyPackageRules may derive a slug before template expansion
        // when replacing a slugged group. Only model unambiguous ASCII.
        let raw_slug = if source.contains("{{") {
            let raw = source.replace(['{', '}'], "");
            simple_slug(&raw).or_else(|| replacement_identity(&raw, &parts))
        } else {
            None
        };
        Ok(Self {
            parts,
            raw: raw_slug.map(String::into_boxed_str),
            tests: conditions.comparisons.into_boxed_slice(),
        })
    }
}

// Inferred identities may retain quotes. Never accept them as explicit slugs.
fn replacement_identity(raw: &str, parts: &[Part]) -> Option<String> {
    match parts {
        [Part::Variable(_, Operation::Replace(_), _)] => {}
        [
            Part::Literal(prefix, _),
            Part::Variable(_, Operation::Replace(_), _),
        ] if simple_slug(prefix).is_some() => {}
        _ => return None,
    }
    if raw.len() > 128
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_@/.'\"".contains(&b))
    {
        return None;
    }
    let slug = raw
        .replace('/', "")
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    (!slug.contains("--") && !slug.contains("..")).then_some(slug)
}

// A dependency identifier, never a URL, interpolation expression or Git ref.
// Write directly into the final label and reject any ambiguous separator run.
fn sanitized(input: &str, label: &mut String) -> Result<(), String> {
    let raw = input
        .strip_prefix("@types/")
        .or_else(|| input.strip_prefix('@'))
        .unwrap_or(input);
    if label.len().saturating_add(raw.len()) > 4096 {
        return Err("group name exceeds limit".into());
    }
    let mut separator = true;
    for byte in raw.bytes() {
        match byte {
            b'/' | b':' | b'-' if !separator => {
                label.push('-');
                separator = true;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' => {
                label.push(byte.to_ascii_lowercase() as char);
                separator = false;
            }
            _ => return Err("unsupported depNameSanitized identifier".into()),
        }
    }
    if separator {
        return Err("unsupported depNameSanitized identifier".into());
    }
    Ok(())
}

impl GroupName {
    fn visible(&self, kind: &str, facts: u8) -> impl Iterator<Item = &Part> {
        let flag = conditions::bit(kind);
        self.parts.iter().filter(move |part| match part {
            Part::Literal(_, mask) | Part::Variable(_, _, mask) => mask.accepts(flag, facts),
        })
    }

    pub fn uses_dep_type(&self) -> bool {
        if self.tests.iter().any(conditions::Comparison::needs_type) {
            return true;
        }
        self.parts
            .iter()
            .any(|part| matches!(part, Part::Variable(Field::DepType, ..)))
    }

    pub fn uses_dep_name(&self) -> bool {
        if self.tests.iter().any(conditions::Comparison::needs_name) {
            return true;
        }
        self.parts
            .iter()
            .any(|part| matches!(part, Part::Variable(Field::DepName | Field::Sanitized, ..)))
    }

    pub fn raw_slug(&self) -> Option<&str> {
        self.raw.as_deref()
    }

    pub fn render(&self, dep: &Dependency, kind: &str) -> Result<String, String> {
        self.render_named(dep, kind, &dep.name, None)
    }

    // The local manifest name affects only interpolation. Keep the
    // registry identity on Dependency for lookups, jobs and publication.
    pub fn render_named(
        &self,
        dep: &Dependency,
        kind: &str,
        dep_name: &str,
        dep_type: Option<&str>,
    ) -> Result<String, String> {
        let directory = dep.file.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut name = String::new();
        let mut scratch = String::new();
        let mut facts = 0;
        for (i, test) in self.tests.iter().enumerate() {
            if test.matches(dep, dep_name, directory, dep_type)? {
                facts |= 1 << i;
            }
        }
        for part in self.visible(kind, facts) {
            let start = name.len();
            let (value, operation): (&str, &Operation) = match part {
                Part::Literal(s, _) => (s, &Operation::Original),
                Part::Variable(field, operation, _) => {
                    let value = match field {
                        Field::Manager => conditions::manager(dep),
                        Field::Datasource => &dep.datasource,
                        Field::DepName => dep_name,
                        Field::DepType => {
                            dep_type.ok_or("group template requires dependency type")?
                        }
                        Field::PackageName => &dep.name,
                        Field::Sanitized
                            if matches!(
                                operation,
                                Operation::Replace(_) | Operation::Lookup(_) | Operation::Encode(_)
                            ) =>
                        {
                            scratch.clear();
                            sanitized(dep_name, &mut scratch)?;
                            &scratch
                        }
                        Field::Sanitized => {
                            sanitized(dep_name, &mut name)?;
                            ""
                        }
                        Field::Current => &dep.current,
                        Field::Kind => kind,
                        // flattenUpdates sets only the active flag. Absent
                        // Handlebars fields render as empty strings.
                        Field::Flag(flag) if *flag == conditions::bit(kind) => "true",
                        Field::Flag(_) => "",
                        Field::File => &dep.file,
                        Field::Directory => directory,
                        Field::Parent => directory.rsplit('/').next().unwrap_or_default(),
                    };
                    (value, operation)
                }
            };
            let value = match operation {
                Operation::Replace(replacement) => {
                    replacement.append(value, &mut name)?;
                    ""
                }
                Operation::Encode(encoder) => {
                    encoder.append(value, &mut name)?;
                    continue;
                }
                Operation::Lookup(lookup) => lookup.select(value)?,
                _ => value,
            };
            if name.len().saturating_add(value.len()) > 4096 {
                return Err("group name exceeds limit".into());
            }
            name.push_str(value);
            // Modify only this field, in place. Reject Unicode case mappings
            // which may change output length or differ across runtimes.
            let case = match operation {
                Operation::Case(case) => Some(*case),
                Operation::Lookup(lookup) => lookup.case,
                Operation::Replace(replacement) => replacement.case,
                _ => None,
            };
            match case {
                None => {}
                Some(_) if !name[start..].is_ascii() => {
                    return Err("unsupported non-ASCII case conversion".into());
                }
                Some(LetterCase::Lower) => name[start..].make_ascii_lowercase(),
                Some(LetterCase::Upper) => name[start..].make_ascii_uppercase(),
            }
        }
        Ok(name)
    }
}

/// Explicit slugs are canonical already. Do not silently fold or escape input
/// into an identity that may collide with a different repository rule.
pub(super) struct GroupSlug {
    template: GroupName,
    pub(super) short_label: bool,
}

pub(super) fn simple_slug(text: &str) -> Option<String> {
    if text.len() > 128
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -".contains(&b))
    {
        return None;
    }
    // Normalize in one allocation, including the common single-word case.
    let mut slug = String::with_capacity(text.len());
    for word in text.split_ascii_whitespace() {
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(word);
    }
    slug.make_ascii_lowercase();
    canonical(&slug).then_some(slug)
}

fn canonical(text: &str) -> bool {
    (1..=128).contains(&text.len())
        && !text.starts_with('-')
        && !text.ends_with('-')
        && !text.contains("--")
        && text
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

impl<'de> Deserialize<'de> for GroupSlug {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let template = GroupName::deserialize(d)?;
        let mut example = String::new();
        // Four distinct text tests permit at most 16 paths per kind.
        for facts in 0..(1 << template.tests.len()) {
            for kind in super::KINDS {
                example.clear();
                for part in template.visible(kind, facts) {
                    let piece = match part {
                        Part::Literal(value, _) => value.as_str(),
                        _ => "x",
                    };
                    if example.len() + piece.len() > 128 {
                        return Err(D::Error::custom("noncanonical group slug"));
                    }
                    example.push_str(piece);
                }
                if !canonical(&example) {
                    return Err(D::Error::custom("noncanonical group slug"));
                }
            }
        }
        Ok(Self {
            template,
            short_label: false,
        })
    }
}

impl GroupSlug {
    pub fn uses_dep_type(&self) -> bool {
        self.template.uses_dep_type()
    }

    pub fn uses_dep_name(&self) -> bool {
        self.template.uses_dep_name()
    }

    pub fn render(&self, dep: &Dependency, kind: &str) -> Result<String, String> {
        self.render_named(dep, kind, &dep.name, None)
    }

    pub fn render_named(
        &self,
        dep: &Dependency,
        kind: &str,
        dep_name: &str,
        dep_type: Option<&str>,
    ) -> Result<String, String> {
        let text = self.template.render_named(dep, kind, dep_name, dep_type)?;
        if !canonical(&text) {
            return Err("noncanonical rendered group slug".into());
        }
        Ok(text)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Variant {
    Combined,
    Major,
    Patch,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct GroupKey {
    pub title: String,
    pub slug: Option<String>,
    pub variant: Variant,
}

impl GroupKey {
    pub fn label(self) -> String {
        let mut name = self.title;
        if let Some(slug) = self.slug {
            name.push_str(" [");
            name.push_str(&slug);
            name.push(']');
        }
        name.push_str(match self.variant {
            Variant::Combined => "",
            Variant::Major => " (major)",
            Variant::Patch => " (patch)",
        });
        name
    }
}

#[cfg(test)]
mod tests {
    use crate::{custom, planner::plan, providers};
    use std::collections::BTreeMap;

    #[test]
    fn inferred_slug_keeps_canonical_boundaries() {
        let slug = super::simple_slug;
        assert_eq!(slug("  Web  API-2  ").as_deref(), Some("web-api-2"));
        assert_eq!(slug(&"A".repeat(128)), Some("a".repeat(128)));
        assert!(slug(&"a".repeat(129)).is_none());
        for invalid in ["", "  ", "-a", "a-", "a - b", "a--b", "a_b", "a\tb", "é"] {
            assert!(slug(invalid).is_none());
        }
    }

    #[test]
    fn update_flags_render_only_for_the_selected_kind() -> Result<(), String> {
        let deps = providers::extract("package.json", r#"{"dependencies":{"tool":"1.0.0"}}"#)?;
        let config = r#"{
            groupName:'flags major={{isMajor}} minor={{{isMinor}}} patch={{isPatch}}',
            groupSlug:'m{{isMajor}}n{{isMinor}}p{{isPatch}}'
        }"#;
        for (version, expected) in [
            ("2.0.0", "flags major=true minor= patch= [mtruenp] (major)"),
            ("1.1.0", "flags major= minor=true patch= [mntruep]"),
            ("1.0.1", "flags major= minor= patch=true [mnptrue]"),
        ] {
            let releases = BTreeMap::from([("npm:tool".into(), vec![version.into()])]);
            let groups = plan(config, &deps, &releases)?;
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].name, expected);
        }
        for unsupported in [
            "{groupName:'{{uppercase isMajor}}'}",
            "{groupSlug:'{{lowercase isPatch}}'}",
            "{groupName:'{{#if unknown}}minor{{/if}}'}",
        ] {
            assert!(plan(unsupported, &deps, &BTreeMap::new()).is_err());
        }
        Ok(())
    }

    #[test]
    fn update_conditionals_do_not_evaluate_other_branches() -> Result<(), String> {
        let deps = providers::extract("package.json", r#"{"dependencies":{"widget":"1.0.0"}}"#)?;
        let dep = &deps[0];
        let template = concat!(
            "{{#if isMajor}}breaking {{uppercase depName}}",
            "{{else}}{{#unless isPatch}}{{updateType}} item",
            "{{else}}fix{{/unless}}{{/if}} end"
        );
        let group: super::GroupName = serde_json::from_value(serde_json::json!(template)).unwrap();
        assert_eq!(group.render(dep, "major")?, "breaking WIDGET end");
        assert_eq!(group.render(dep, "minor")?, "minor item end");
        assert_eq!(group.render(dep, "patch")?, "fix end");
        assert_eq!(group.render(dep, "digest")?, "digest item end");
        let config = r#"{
            groupName:'{{#if isMajor}}breaking{{else}}stable{{/if}}',
            groupSlug:'{{#unless isMajor}}safe-{{/unless}}{{updateType}}'
        }"#;
        for (version, expected) in [
            ("2.0.0", "breaking [major] (major)"),
            ("1.1.0", "stable [safe-minor]"),
            ("1.0.1", "stable [safe-patch]"),
        ] {
            let releases = BTreeMap::from([("npm:widget".into(), vec![version.into()])]);
            let groups = plan(config, &deps, &releases)?;
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].name, expected);
        }
        Ok(())
    }

    #[test]
    fn update_predicates_fold_without_reading_repository_properties() -> Result<(), String> {
        let deps = providers::extract("package.json", r#"{"dependencies":{"a":"1.0.0"}}"#)?;
        let source = concat!(
            "{{#if (or isMinor isPatch)}}small{{else}}other{{/if}}",
            "{{#unless (and isMinor isMajor)}} ok{{/unless}}",
            "{{#if (equals updateType 'digest')}} hash{{/if}}",
            "{{#if (equals 'pinDigest' updateType)}} pin={{isPinDigest}}{{/if}}"
        );
        let value = serde_json::json!(source);
        let template: super::GroupName = serde_json::from_value(value).unwrap();
        let render = |kind| template.render(&deps[0], kind);
        assert_eq!(render("major")?, "other ok");
        assert_eq!(render("minor")?, "small ok");
        assert_eq!(render("patch")?, "small ok");
        assert_eq!(render("digest")?, "other ok hash");
        assert_eq!(render("pinDigest")?, "other ok pin=true");
        Ok(())
    }

    #[test]
    fn case_after_replacement_only_changes_the_inserted_field() {
        let dep = crate::Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            file: "package.json".into(),
            name: "@org/Box".into(),
            current: "1.0.0".into(),
        };
        let parse =
            |body: &str| serde_json::from_value::<super::GroupName>(serde_json::json!(body));
        let group=parse("Ui {{lowercase (replace '^@[^/]+/' '' depName)}} {{uppercase (replace '/' '-' packageName)}}").unwrap();
        assert_eq!(
            group.render_named(&dep, "minor", &dep.name, None).unwrap(),
            "Ui box @ORG-BOX"
        );
        assert!(group.render_named(&dep, "minor", "@org/é", None).is_err());
        for bad in [
            "{{uppercase (replace '/' '-' depName}}",
            "{{lowercase (replace '/' '-' (uppercase depName))}}",
            "{{uppercase (replace '.*' '' depName)}}",
        ] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn encoded_values_use_the_requested_identity() -> Result<(), String> {
        let deps = providers::extract("package.json", r#"{"dependencies":{"@org/kit":"1.0.0"}}"#)?;
        let source = concat!(
            "{{encodeURIComponent packageName}} ",
            "{{{encodeBase64 depName}}} ",
            "{{encodeURIComponent depNameSanitized}}"
        );
        let value = serde_json::json!(source);
        let template: super::GroupName = serde_json::from_value(value).unwrap();
        assert_eq!(
            template.render_named(&deps[0], "minor", "local/name", None)?,
            "%40org%2Fkit bG9jYWwvbmFtZQ== local-name"
        );
        Ok(())
    }

    #[test]
    fn anchored_replacement_is_single_and_preserves_unmatched_text() -> Result<(), String> {
        for (pattern, input, expected) in [
            ("^lib-", "lib-lib-tool", "xlib-tool"),
            ("^lib-", "a-lib-tool", "a-lib-tool"),
            ("-end$", "a-end-end", "a-endx"),
            ("-end$", "a-end-more", "a-end-more"),
            ("^exact$", "exact", "x"),
            ("^exact$", "exactly", "exactly"),
            ("^@[^/]+/", "@org/tool/sub", "xtool/sub"),
            ("^@[^/]+/", "@/tool", "@/tool"),
            ("^@[^/]+/", "other@org/tool", "other@org/tool"),
        ] {
            let args = format!("'{pattern}' 'x' depName");
            let Some((super::Operation::Replace(op), _)) = super::Replacement::parse(&args, None)
            else {
                panic!("unexpected rejection of {pattern}");
            };
            let mut rendered = String::new();
            op.append(input, &mut rendered)?;
            assert_eq!(rendered, expected);
        }
        for pattern in ["^", "$", "^$", "a^b", "a$b", "^^a", "a$$", "^@.*/"] {
            let args = format!("'{pattern}' 'x' depName");
            assert!(super::Replacement::parse(&args, None).is_none());
        }
        Ok(())
    }

    #[test]
    fn segment_tests_match_exact_fields_and_preserve_aliases() -> Result<(), String> {
        let manifest = r#"{"dependencies":{"@org/tool":"1.0.0"}}"#;
        let deps = providers::extract("src/ui-kit/package.json", manifest)?;
        let source = concat!(
            "{{#if (includes (split packageFileDir '/') 'ui')}}partial{{else}}full{{/if}}",
            "{{#if (includes (split packageName '/') '@org')}} team{{/if}}",
            "{{#unless (includes (split depName '--') 'local')}} external{{/unless}}",
            "{{#if (includes (split parentDir '-') 'kit')}} kit{{/if}}",
        );
        let group: super::GroupName = serde_json::from_value(serde_json::json!(source)).unwrap();
        assert!(group.uses_dep_name());
        assert_eq!(group.render(&deps[0], "minor")?, "full team external kit");
        assert_eq!(
            group.render_named(&deps[0], "minor", "local--ui", None)?,
            "full team kit"
        );
        Ok(())
    }

    #[test]
    fn text_comparisons_respect_aliases_and_parent_conditions() -> Result<(), String> {
        let manifest = r#"{"dependencies":{"@org/tool":"1.0.0"}}"#;
        let deps = providers::extract("src/ui/package.json", manifest)?;
        let source = concat!(
            "{{#if (equals manager 'npm')}}",
            "{{#if (containsString packageName '@org/')}}team{{else}}public{{/if}}",
            "{{#unless (equals 'local' depName)}} global{{/unless}}",
            "{{#if isMajor}} breaking{{else}} regular{{/if}}",
            "{{else}}other{{/if}}",
            "{{#if (equals parentDir 'ui')}} front{{/if}}"
        );
        let value = serde_json::json!(source);
        let group: super::GroupName = serde_json::from_value(value).unwrap();
        assert!(group.uses_dep_name());
        let mut dep = deps[0].clone();
        let label = group.render_named(&dep, "major", "local", None)?;
        assert_eq!(label, "team breaking front");
        assert_eq!(group.render(&dep, "minor")?, "team global regular front");
        dep.manager = "bun".into();
        assert_eq!(group.render(&dep, "major")?, "other front");
        let repeat = "{{#if (equals manager 'npm')}}x{{/if}}".repeat(7);
        let group: super::GroupName = serde_json::from_value(serde_json::json!(repeat)).unwrap();
        assert_eq!(group.tests.len(), 1);
        Ok(())
    }

    #[test]
    fn section_tests_require_manifest_metadata_even_in_a_slug() -> Result<(), String> {
        let body = r#"{"dependencies":{"lib":"1.0.0"},"devDependencies":{"cli":"1.0.0"}}"#;
        let deps = providers::extract("package.json", body)?;
        let config = r#"{
            groupName:"tools",
            groupSlug:"{{#if (equals depType 'dependencies')}}runtime{{else}}dev{{/if}}"
        }"#;
        let releases = BTreeMap::from([
            ("npm:cli".into(), vec!["1.1.0".into()]),
            ("npm:lib".into(), vec!["1.1.0".into()]),
        ]);
        assert!(plan(config, &deps, &releases).is_err());
        let files = BTreeMap::from([("package.json".into(), body.into())]);
        let (groups, warnings) = crate::planner::plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        let mut names: Vec<_> = groups.iter().map(|g| g.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["tools [dev]", "tools [runtime]"]);
        Ok(())
    }

    #[test]
    fn directory_truth_uses_empty_root_and_last_nested_component() -> Result<(), String> {
        let source = concat!(
            "{{#if parentDir}}{{parentDir}}{{else}}root{{/if}}",
            "{{#unless packageFileDir}} workspace{{else}} {{packageFileDir}}{{/unless}}"
        );
        let value = serde_json::json!(source);
        let group: super::GroupName = serde_json::from_value(value).unwrap();
        for (path, title) in [
            ("package.json", "root workspace"),
            ("web/package.json", "web web"),
            ("apps/ui/package.json", "ui apps/ui"),
        ] {
            let deps = providers::extract(path, r#"{"dependencies":{"a":"1.0.0"}}"#)?;
            assert_eq!(group.render(&deps[0], "minor")?, title);
        }
        Ok(())
    }

    #[test]
    fn text_conditions_enforce_limits_including_inactive_slugs() {
        let distinct: String = (0..5)
            .map(|i| format!("{{{{#if (equals manager '{i}')}}}}x{{{{/if}}}}"))
            .collect();
        let config = serde_json::json!({"groupName": distinct}).to_string();
        assert!(plan(&config, &[], &BTreeMap::new()).is_err());
        let slug = "{{#unless (equals manager 'npm')}}Bad{{else}}ok{{/unless}}";
        let cfg = serde_json::json!({"groupName":"tools", "groupSlug":slug});
        assert!(plan(&cfg.to_string(), &[], &BTreeMap::new()).is_err());
    }

    #[test]
    fn reject_unbalanced_or_dynamic_group_blocks_before_scanning() {
        for body in [
            "{{#if isMajor}}",
            "{{#unless isMajor}}a{{/if}}",
            "{{#if isMinor}}a{{else}}b{{else}}c{{/if}}",
            "{{#if isPatch}}ok{{else}}{{unknown}}{{/if}}",
            "{{#if isMajor extra}}a{{/if}}",
            "{{#if (equals updateType major)}}a{{/if}}",
            "{{#if (equals updateType 'invalid')}}a{{/if}}",
            "{{#if (equals updateType 'major' extra)}}a{{/if}}",
            "{{#if (or isPatch)}}a{{/if}}",
            "{{#if (or isPatch isMinor isMajor isMajor isPatch)}}a{{/if}}",
            "{{#if (and isPatch constructor)}}a{{/if}}",
            "{{#if (or isPatch (and isMinor isMajor))}}a{{/if}}",
            "{{{#if isMajor}}}a{{/if}}",
            "{{encodeBase64 isMajor}}",
            "{{encodeURIComponent depName extra}}",
            "{{encodeBase64 (uppercase depName)}}",
            "{{#if (equals manager datasource)}}a{{/if}}",
            "{{#if (containsString 'npm' manager)}}a{{/if}}",
            "{{#if (includes packageName 'x')}}a{{/if}}",
            "{{#if (includes (split packageName '') 'x')}}a{{/if}}",
            "{{#if (includes (split packageName '/') depName)}}a{{/if}}",
            "{{#if (includes (split env '/') 'x')}}a{{/if}}",
            "{{#if (includes (split depName '/') 'x' 'y')}}a{{/if}}",
            "{{#if (containsString env 'x')}}a{{/if}}",
            "{{#if (equals manager 'npm' extra)}}a{{/if}}",
            "{{#if (equals ../env 'x')}}a{{/if}}",
            "{{else}}",
            "{{/unless}}",
        ] {
            let config = serde_json::json!({"groupName":body}).to_string();
            assert!(plan(&config, &[], &BTreeMap::new()).is_err(), "{body}");
        }
        let depth = |n| format!("{}a{}", "{{#if isMinor}}".repeat(n), "{{/if}}".repeat(n));
        let parse = |body| serde_json::from_value::<super::GroupName>(serde_json::json!(body));
        assert!(parse(depth(8)).is_ok());
        assert!(parse(depth(9)).is_err());
        let invalid = "{groupName:'ok',groupSlug:'{{#if isMajor}}good{{else}}Bad{{/if}}'}";
        assert!(plan(invalid, &[], &BTreeMap::new()).is_err());
    }

    #[test]
    fn sanitized_templates_only_transform_supported_package_identifiers() {
        for (name, expected) in [
            ("@types/react", "react"),
            ("@Types/React", "types-react"),
            ("@Scope/Core", "scope-core"),
            ("Maven.Group:Tool", "maven.group-tool"),
            ("org/repo/tool", "org-repo-tool"),
            ("one_two", "one_two"),
        ] {
            let mut label = String::from("tools-");
            super::sanitized(name, &mut label).unwrap();
            assert_eq!(label, format!("tools-{expected}"));
        }
        for name in [
            "",
            "@types/",
            "a--b",
            "a//b",
            "https://example.invalid/tool",
            "a@b",
            "${tool}/name",
        ] {
            assert!(super::sanitized(name, &mut String::new()).is_err());
        }
        assert!(super::sanitized("a", &mut "x".repeat(4096)).is_err());
    }

    #[test]
    fn custom_and_builtin_branch_partitions_keep_provider_identity() -> Result<(), String> {
        let mut deps =
            providers::extract("app/package.json", r#"{"dependencies":{"widget":"1.0.0"}}"#)?;
        deps.extend(custom::extract(
            "pins/libs.txt",
            "widget=1.0.0",
            r#"{
            customManagers:[{
                customType:'regex',managerFilePatterns:['**/*.txt'],
                matchStrings:['(?<depName>widget)=(?<currentValue>[0-9.]+)'],
                datasourceTemplate:'npm'
            }]
        }"#,
        )?);
        deps.extend(providers::extract(
            "docker/Dockerfile",
            "FROM widget:1.0.0\n",
        )?);
        assert_eq!(deps.len(), 3);
        let releases = BTreeMap::from([
            ("npm:widget".to_owned(), vec!["1.1.0".to_owned()]),
            ("docker:widget".to_owned(), vec!["1.1.0".to_owned()]),
        ]);
        // Pinned branchifyUpgrades partitions, using local group labels.
        // The no-rule case deliberately keeps datasource boundaries.
        for (rule, expected) in [
            (
                "",
                vec![
                    ("docker:widget", "dockerfile"),
                    ("npm:widget", "custom.regex,npm"),
                ],
            ),
            (
                "groupName:'{{depName}} {{manager}}'",
                vec![
                    ("widget dockerfile", "dockerfile"),
                    ("widget npm", "npm"),
                    ("widget regex", "custom.regex"),
                ],
            ),
            (
                "groupName:'{{datasource}} {{packageName}}'",
                vec![
                    ("docker widget", "dockerfile"),
                    ("npm widget", "custom.regex,npm"),
                ],
            ),
            (
                "groupName:'{{depName}}'",
                vec![("widget", "custom.regex,dockerfile,npm")],
            ),
            (
                "groupName:'Services',groupSlug:'{{manager}}'",
                vec![
                    ("Services [dockerfile]", "dockerfile"),
                    ("Services [npm]", "npm"),
                    ("Services [regex]", "custom.regex"),
                ],
            ),
            (
                "groupName:'{{updateType}} {{depName}}',matchManagers:['custom.regex','npm']",
                vec![
                    ("docker:widget", "dockerfile"),
                    ("minor widget", "custom.regex,npm"),
                ],
            ),
        ] {
            let config = if rule.is_empty() {
                "{}".to_owned()
            } else {
                format!("{{packageRules:[{{matchPackageNames:['widget'],{rule}}}]}}")
            };
            let groups = plan(&config, &deps, &releases)?;
            assert_eq!(groups.len(), expected.len(), "{rule}");
            for (group, (label, members)) in groups.iter().zip(expected) {
                assert_eq!(group.name, label);
                let mut managers = group
                    .updates
                    .iter()
                    .map(|u| u.dep.manager.as_str())
                    .collect::<Vec<_>>();
                managers.sort_unstable();
                assert_eq!(managers.join(","), members);
            }
        }
        Ok(())
    }

    #[test]
    fn explicit_null_removes_inherited_recommended_settings() -> Result<(), String> {
        // Pinned branchifyUpgrades forwards the custom rule after the
        // recommended rules. ts-jest must leave the shared Jest major branch.
        let deps = providers::extract(
            "package.json",
            r#"{"dependencies":{"ts-jest":"1.0.0","@types/jest":"1.0.0","@glimmer/component":"1.0.0"}}"#,
        )?;
        let releases = BTreeMap::from([
            ("npm:ts-jest".into(), vec!["2.0.0".into()]),
            ("npm:@types/jest".into(), vec!["2.0.0".into()]),
            ("npm:@glimmer/component".into(), vec!["1.1.0".into()]),
        ]);
        let sources = BTreeMap::from([
            (
                "npm:ts-jest".into(),
                Some("https://github.com/kulshekhar/ts-jest".into()),
            ),
            ("npm:@types/jest".into(), None),
            ("npm:@glimmer/component".into(), None),
        ]);
        let cfg = r#"{extends:['renovo:recommendedGroups'],packageRules:[
            {matchPackageNames:['ts-jest'],groupName:null},
            {matchPackageNames:['@glimmer/component'],groupName:'Framework',groupSlug:null}
        ]}"#;
        let (groups, warnings) = crate::planner::plan_with_sources(
            &[cfg],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            Some(&sources),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(
            groups
                .iter()
                .map(|group| group.name.as_str())
                .collect::<Vec<_>>(),
            ["Framework", "jest monorepo (major)", "npm:ts-jest (major)"]
        );
        assert_eq!(groups[1].updates.len(), 1);
        assert_eq!(groups[1].updates[0].dep.name, "@types/jest");
        let scoped = plan(
            "{groupName:'All',groupSlug:'tools',major:{groupName:null},minor:{groupSlug:null}}",
            &deps,
            &releases,
        )?;
        assert_eq!(
            scoped
                .iter()
                .map(|group| group.name.as_str())
                .collect::<Vec<_>>(),
            ["All", "npm:@types/jest (major)", "npm:ts-jest (major)"]
        );
        Ok(())
    }
}
