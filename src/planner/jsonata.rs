//! A closed set of JSONata equality predicates. No expression runtime.
use crate::Dependency;
use serde::{Deserialize, Deserializer, de::Error};

#[derive(PartialEq, Eq)]
enum Field {
    Manager,
    Datasource,
    PackageName,
    PackageFile,
}

struct Term {
    field: Field,
    literal: Box<str>,
}

pub(super) struct Expressions(Vec<Vec<Term>>);

impl Expressions {
    pub(super) fn matches(&self, dep: &Dependency) -> bool {
        self.0.iter().any(|terms| {
            terms.iter().all(|term| {
                let actual = match term.field {
                    Field::Manager => &dep.manager,
                    Field::Datasource => &dep.datasource,
                    Field::PackageName => &dep.name,
                    Field::PackageFile => &dep.file,
                };
                actual.as_str() == term.literal.as_ref()
            })
        })
    }
}

fn expression(text: &str) -> Option<Vec<Term>> {
    if text.len() > 512 || !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    let mut terms = Vec::<Term>::new();
    for token in text.split(" and ") {
        let (key, raw) = token.split_once('=')?;
        let field = match key.trim() {
            "manager" => Field::Manager,
            "datasource" => Field::Datasource,
            "packageName" => Field::PackageName,
            "packageFile" => Field::PackageFile,
            _ => return None,
        };
        if terms.iter().any(|term| term.field == field) {
            return None;
        }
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
        terms.push(Term {
            field,
            literal: literal.into(),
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
        values
            .iter()
            .map(|v| expression(v))
            .collect::<Option<_>>()
            .map(Self)
            .ok_or_else(|| D::Error::custom("unsupported matchJsonata condition"))
    }
}
