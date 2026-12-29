//! An optional prefilter on the registry package name. Every selected rule
//! still goes through the original alias-aware matcher before application.
use super::Rule;
use std::{borrow::Cow, collections::BTreeMap};

fn folded(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|c| c.is_ascii_uppercase()) {
        Cow::Owned(text.to_ascii_lowercase())
    } else {
        Cow::Borrowed(text)
    }
}

pub(super) struct RuleIndex<'a> {
    rules: &'a [Rule],
    exact: BTreeMap<Cow<'a, str>, Vec<usize>>,
    general: Vec<usize>,
}

impl<'a> RuleIndex<'a> {
    pub(super) fn new(rules: &'a [Rule], dependency_count: usize) -> Self {
        let mut index = Self {
            rules,
            exact: BTreeMap::new(),
            general: Vec::new(),
        };
        // Amortize the index only on larger plans. The fallback performs
        // the same match and policy checks without maintaining buckets.
        if dependency_count >= 16 && rules.len() >= 32 {
            for (position, rule) in rules.iter().enumerate() {
                if let Some(text) = rule.match_package_names.positive_literal() {
                    index.exact.entry(folded(text)).or_default().push(position);
                } else {
                    index.general.push(position);
                }
            }
        }
        index
    }

    pub(super) fn select(&self, package: &str, out: &mut Vec<&'a Rule>) {
        out.clear();
        if self.exact.is_empty() {
            out.extend(self.rules);
            return;
        }
        // Both position lists follow the original expanded layer order.
        // Interleave them without sorting or assigning new rule numbers.
        let mut general = self.general.as_slice();
        if let Some(positions) = self.exact.get(folded(package).as_ref()) {
            for &pos in positions {
                while let Some((&idx, rest)) = general.split_first() {
                    if idx > pos {
                        break;
                    }
                    out.push(&self.rules[idx]);
                    general = rest;
                }
                out.push(&self.rules[pos]);
            }
        }
        out.extend(general.iter().map(|&idx| &self.rules[idx]));
    }
}
