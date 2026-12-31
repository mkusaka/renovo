//! Reviewed finite Mix/Rebar literal declaration blocks. Do not interpret
//! arbitrary Elixir/Erlang programs or infer alias/lock/complex-range state.
use super::{Hit, hit};
use crate::{Dependency, planner::numeric_pin};
use regex::Regex;
use semver::Version;
use std::collections::BTreeSet;
use std::sync::LazyLock;

const HOLD: &str = "unsupported Hex declaration scope";
static MIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"^[ \t]*\{[ \t]*:([a-z][a-z0-9_]*)[ \t]*,[ \t]*"((?:== |~> )?[0-9]+(?:\.[0-9]+){1,2})"[ \t]*\},?[ \t]*(?:#[^\n]*)?\r?$"#
).expect("bounded Mix dependency")
});
static REBAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r#"^[ \t]*\{[ \t]*([a-z][a-zA-Z0-9_]*)[ \t]*,[ \t]*"((?:== |~> )?[0-9]+(?:\.[0-9]+){1,2})"[ \t]*\},?[ \t]*(?:%[^\n]*)?\r?$"#
).expect("bounded Rebar dependency")
});

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Outside,
    ListStart,
    Rows,
    MixEnd,
}

fn requirement(raw: &str) -> Option<(bool, Version, usize)> {
    let (range, value) = if let Some(v) = raw.strip_prefix("~> ") {
        (true, v)
    } else {
        (false, raw.strip_prefix("== ").unwrap_or(raw))
    };
    let (version, width) = numeric_pin(value)?;
    (version.major.max(version.minor).max(version.patch) < 1_u64 << 53
        && if range {
            matches!(width, 2 | 3)
        } else {
            width == 3
        })
    .then_some((range, version, width))
}

pub(crate) fn exact(raw: &str) -> bool {
    requirement(raw).is_some_and(|(range, _, _)| !range)
}

pub(super) fn extract(file: &str, source: &str) -> Result<Vec<Hit>, String> {
    let manager = match file.rsplit('/').next() {
        Some("mix.exs") => "mix",
        Some("rebar.config") => "rebar",
        _ => return Err(HOLD.into()),
    };
    let mix = manager == "mix";
    let pattern = if mix { &*MIX } else { &*REBAR };
    let mut state = State::Outside;
    let mut entered = false;
    let mut names = BTreeSet::new();
    let mut rows = Vec::new();
    let mut offset = 0;
    // The narrow literal reader does not guess at code embedded in
    // multiline strings, conditional profiles or alternate deps syntax.
    for original in source.split_inclusive('\n') {
        let line = original.trim_end_matches('\n');
        let trimmed = line.trim();
        let comment = if mix { '#' } else { '%' };
        if trimmed.is_empty() || trimmed.starts_with(comment) {
            offset += original.len();
            continue;
        }
        if line.contains("\"\"\"") || line.contains("'''") {
            return Err(HOLD.into());
        }
        match state {
            State::Outside => {
                let opening = if mix {
                    matches!(trimmed, "defp deps do" | "defp deps() do")
                } else {
                    line.starts_with("{deps, [") && trimmed == "{deps, ["
                };
                if opening {
                    if entered {
                        return Err(HOLD.into());
                    }
                    entered = true;
                    state = if mix { State::ListStart } else { State::Rows };
                } else if (mix && trimmed.starts_with("defp deps"))
                    || (!mix
                        && (trimmed.starts_with("{deps,") || trimmed.starts_with("{profiles,")))
                {
                    return Err(HOLD.into());
                }
            }
            State::ListStart => {
                if trimmed != "[" {
                    return Err(HOLD.into());
                }
                state = State::Rows;
            }
            State::Rows => {
                if mix && trimmed == "]" {
                    state = State::MixEnd;
                } else if !mix && trimmed == "]}." {
                    state = State::Outside;
                } else {
                    let captures = pattern.captures(line).ok_or(HOLD)?;
                    let name = captures.get(1).ok_or(HOLD)?.as_str();
                    let raw = captures.get(2).ok_or(HOLD)?;
                    if requirement(raw.as_str()).is_none() || !names.insert(name) {
                        return Err(HOLD.into());
                    }
                    rows.push(hit(
                        file,
                        source,
                        (manager, "hex"),
                        name,
                        offset + raw.start()..offset + raw.end(),
                    ));
                }
            }
            State::MixEnd => {
                if trimmed != "end" {
                    return Err(HOLD.into());
                }
                state = State::Outside;
            }
        }
        offset += original.len();
    }
    if state != State::Outside {
        return Err(HOLD.into());
    }
    Ok(rows)
}

pub(crate) fn declarations(file: &str, source: &str) -> Result<Vec<Dependency>, String> {
    Ok(extract(file, source)?
        .into_iter()
        .map(|row| row.dep)
        .collect())
}

pub(super) fn replacement(current: &str, next: &str) -> Result<String, String> {
    let (old_range, old, old_width) = requirement(current).ok_or(HOLD)?;
    // The older provider-level edit API may supply a numeric replacement
    // without its existing literal operator. Preserve that operator while
    // allowing the new reviewed exact Hex planner to emit an explicit ==.
    let rendered = if next.starts_with("~> ") || next.starts_with("== ") {
        next.to_owned()
    } else if old_range {
        format!("~> {next}")
    } else if current.starts_with("== ") {
        format!("== {next}")
    } else {
        next.to_owned()
    };
    let (new_range, new, new_width) = requirement(&rendered).ok_or(HOLD)?;
    if old_range != new_range || old_width != new_width || new <= old {
        return Err("Hex replacement must advance the same reviewed requirement shape".into());
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_range_labels_keep_the_observed_requirement_shape() {
        for raw in ["1.2.3", "== 1.2.3"] {
            assert!(exact(raw));
        }
        for raw in [
            "~> 1.2",
            "~> 1.2.3",
            "=1.2.3",
            "01.2.3",
            "9007199254740992.0.0",
        ] {
            assert!(!exact(raw));
        }
        assert!(replacement("1.2.3", "== 1.3.0").is_ok());
        assert_eq!(replacement("~> 1.2", "~> 2.0").unwrap(), "~> 2.0");
        assert_eq!(replacement("~> 1.2.3", "1.4.5").unwrap(), "~> 1.4.5");
        assert_eq!(replacement("== 1.2.3", "1.4.5").unwrap(), "== 1.4.5");
        assert!(replacement("~> 1.2", "== 2.0.0").is_err());
        assert!(replacement("1.2.3", "== 1.2.2").is_err());
    }
}
