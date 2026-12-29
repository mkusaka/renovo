//! Literal tool inputs, independent of the action's own Git reference.
use super::{WorkflowLiteral, action_pin, actions_inputs::Tool, numeric_pin};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r##"^ +(['"]?)([0-9.]+)(['"]?)(?: +#.*)?$"##).expect("action version input")
});

#[derive(Default)]
pub(super) struct Step {
    selected: Option<&'static Tool>,
    inputs: bool,
    version: bool,
}

impl Step {
    pub(super) fn select(&mut self, literal: &WorkflowLiteral<'_>, version: &str) {
        self.selected = match literal {
            WorkflowLiteral::Action { reference, .. }
                if action_pin(version)
                    || (version.len() == 40
                        && version
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                        && version.bytes().any(|b| b != b'0')) =>
            {
                Tool::reference(reference)
            }
            _ => None,
        };
    }

    pub(super) fn selected(&self) -> Option<&'static Tool> {
        self.selected
    }

    pub(super) fn field(&mut self, text: &str) -> Result<(), String> {
        if self.selected.is_some()
            && text.starts_with("with:")
            && std::mem::replace(&mut self.inputs, true)
        {
            return Err("duplicate action inputs".into());
        }
        Ok(())
    }

    pub(super) fn input<'a>(
        &mut self,
        text: &'a str,
        base: usize,
    ) -> Result<Option<(&'a str, Range<usize>)>, String> {
        let Some(tool) = self.selected else {
            return Ok(None);
        };
        if !self.inputs || !text.starts_with(tool.key) {
            return Ok(None);
        }
        if std::mem::replace(&mut self.version, true) {
            return Err("duplicate action version input".into());
        }
        let base = base + tool.key.len();
        let Some(caps) = VERSION.captures(&text[tool.key.len()..]) else {
            return Ok(None);
        };
        let Some(value) = caps.get(2) else {
            return Ok(None);
        };
        let Some((_, precision)) = numeric_pin(value.as_str()) else {
            return Ok(None);
        };
        // An unquoted two-part number can lose trailing digits during YAML decoding.
        if caps[1] != caps[3] || (precision == 2 && caps[1].is_empty()) {
            return Ok(None);
        }
        Ok(Some((
            value.as_str(),
            base + value.start()..base + value.end(),
        )))
    }
}

pub(super) fn check(current: &str, next: &str) -> Result<(), String> {
    let (old, precision) = numeric_pin(current).ok_or("invalid action input")?;
    let (target, n) = numeric_pin(next).ok_or("invalid action replacement")?;
    if target <= old || n != precision {
        return Err("action input must advance at original precision".into());
    }
    Ok(())
}
