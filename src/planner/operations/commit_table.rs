//! Render a bounded commit-body table for an independently reviewed ordinary
//! npm group. No release selection, artifact review or write occurs.
use super::{INVALID, groups, reviewed_group};
pub use reviewed_group::Request;
use serde::Serialize;
use serde_json::{Map, Value};
use std::{collections::BTreeSet, fmt::Write};

const MAX_TABLE: usize = 1_048_576;
#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    expected_base: String,
    rows: usize,
    table: Option<String>,
}

struct Local {
    root: bool,
    rules: Vec<Option<bool>>,
}

fn capture(root: &Map<String, Value>) -> Option<Local> {
    // Share the same conservative selector restrictions as ordinary member
    // merge observations; no source/current-age/category inference.
    groups::capture(root)?;
    let read = |scope: &Map<String, Value>| match scope.get("commitBodyTable") {
        None => Some(None),
        Some(value) => value.as_bool().map(Some),
    };
    let root_value = read(root)?.unwrap_or(false); // pinned best-practices default
    let mut rules = Vec::new();
    if let Some(items) = root.get("packageRules") {
        for item in items.as_array()? {
            rules.push(read(item.as_object()?)?);
        }
    }
    Some(Local {
        root: root_value,
        rules,
    })
}

pub(super) fn print_table(rows: &[[&str; 4]]) -> Result<String, String> {
    let header = ["datasource", "package", "from", "to"];
    let mut widths = header.map(str::len);
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    let line_len = widths.iter().sum::<usize>() + 14;
    let bytes = line_len
        .checked_mul(rows.len() + 2)
        .filter(|len| *len <= MAX_TABLE)
        .ok_or(INVALID)?;
    let mut text = String::with_capacity(bytes);
    fn line(out: &mut String, cells: &[&str; 4], widths: &[usize; 4]) -> Result<(), String> {
        out.push('|');
        for (cell, width) in cells.iter().zip(widths) {
            write!(out, " {cell:<width$} |", width = *width).map_err(|_| INVALID)?;
        }
        out.push('\n');
        Ok(())
    }
    line(&mut text, &header, &widths)?;
    let separator = widths.map(|width| "-".repeat(width));
    line(
        &mut text,
        &separator.each_ref().map(String::as_str),
        &widths,
    )?;
    for row in rows {
        line(&mut text, row, &widths)?;
    }
    Ok(text)
}

pub fn preview(request: Request) -> Result<Report, String> {
    let rows = reviewed_group::derive(
        &request,
        capture,
        |review, local, dep, name, section, update_type| {
            let settings = &review.settings;
            let first = settings
                .package_rules
                .len()
                .checked_sub(local.rules.len())
                .ok_or(INVALID)?;
            let mut display = local.root;
            for (rule, flag) in settings.package_rules[first..].iter().zip(&local.rules) {
                if rule.matches(dep, None, name, Some(section))
                    && rule
                        .match_update_types
                        .as_ref()
                        .is_none_or(|set| set.matches(update_type))
                {
                    display = flag.unwrap_or(display);
                }
            }
            Ok(display)
        },
    )?;
    let mut seen = BTreeSet::new();
    let unique: Vec<_> = rows
        .iter()
        .filter(|row| row.effect)
        .filter_map(|row| {
            let fields = [
                "npm",
                row.package.as_str(),
                row.from.as_str(),
                row.to.as_str(),
            ];
            seen.insert(fields).then_some(fields)
        })
        .collect();
    let table = (!unique.is_empty())
        .then(|| print_table(&unique))
        .transpose()?;
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        expected_base: request.base().to_owned(),
        rows: unique.len(),
        table,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_budget_accounts_for_padding_and_rejects_oversized_tables() {
        let name = "p".repeat(214);
        let version = "1234567890123456.1234567890123456.1234567890123456";
        let row = ["npm", name.as_str(), version, version];
        let oversized = vec![row; super::super::reviewed_group::MAX_MEMBERS];
        assert!(print_table(&oversized).is_err());
        assert!(print_table(&oversized[..1]).is_ok());
    }
}
