//! A bounded interpolation subset. Repository data is never evaluated as template code.
use crate::Dependency;
use serde::{Deserialize, Deserializer, de::Error};

pub(super) struct GroupName(Vec<Part>);

enum Part {
    Literal(String),
    Manager,
    Datasource,
    Name,
    Current,
    Kind,
    File,
    Directory,
    Parent,
}

impl<'de> Deserialize<'de> for GroupName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let source = String::deserialize(d)?;
        let mut text = source.as_str();
        let mut parts = Vec::new();
        while let Some((literal, expr)) = text.split_once("{{") {
            if literal.contains("}}") || parts.len() >= 64 {
                return Err(D::Error::custom("invalid group template"));
            }
            if !literal.is_empty() {
                parts.push(Part::Literal(literal.into()));
            }
            let (body, end) = expr.strip_prefix('{').map_or((expr, "}}"), |s| (s, "}}}"));
            let (key, rest) = body
                .split_once(end)
                .ok_or_else(|| D::Error::custom("unterminated group template"))?;
            parts.push(match key.trim() {
                "manager" => Part::Manager,
                "datasource" => Part::Datasource,
                "depName" | "packageName" => Part::Name,
                "currentValue" => Part::Current,
                "updateType" => Part::Kind,
                "packageFile" => Part::File,
                "packageFileDir" => Part::Directory,
                "parentDir" => Part::Parent,
                _ => return Err(D::Error::custom("unsupported group template expression")),
            });
            if rest.starts_with('}') {
                return Err(D::Error::custom("invalid group template delimiter"));
            }
            text = rest;
        }
        if text.contains("}}") {
            return Err(D::Error::custom("invalid group template"));
        }
        if !text.is_empty() {
            parts.push(Part::Literal(text.into()));
        }
        Ok(Self(parts))
    }
}

impl GroupName {
    pub fn render(&self, dep: &Dependency, kind: &str) -> Result<String, String> {
        let directory = dep.file.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut name = String::new();
        for part in &self.0 {
            let value: &str = match part {
                Part::Literal(s) => s,
                Part::Manager => &dep.manager,
                Part::Datasource => &dep.datasource,
                Part::Name => &dep.name,
                Part::Current => &dep.current,
                Part::Kind => kind,
                Part::File => &dep.file,
                Part::Directory => directory,
                Part::Parent => directory.rsplit('/').next().unwrap_or_default(),
            };
            if name.len().saturating_add(value.len()) > 4096 {
                return Err("group name exceeds limit".into());
            }
            name.push_str(value);
        }
        Ok(name)
    }
}

/// Explicit slugs are canonical already. Do not silently fold or escape input
/// into an identity that may collide with a different repository rule.
pub(super) struct GroupSlug(GroupName);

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
        for part in &template.0 {
            example.push_str(match part {
                Part::Literal(value) => value,
                _ => "x",
            });
        }
        if !canonical(&example) {
            return Err(D::Error::custom("noncanonical group slug"));
        }
        Ok(Self(template))
    }
}

impl GroupSlug {
    pub fn render(&self, dep: &Dependency, kind: &str) -> Result<String, String> {
        let text = self.0.render(dep, kind)?;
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
