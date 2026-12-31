//! A provider lock can bind a file in its directory or in any descendant.
//! Compare path segments exactly and fold only the reserved lock basename.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

pub(crate) const HOLD: &str = "Terraform provider lock verification required";

pub(crate) fn manifest(path: &str) -> bool {
    path.ends_with(".tf") || path.ends_with(".tofu")
}

pub(crate) fn owner(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    name.eq_ignore_ascii_case(".terraform.lock.hcl")
        .then_some(&path[..path.len() - name.len()])
}

// CLI and module declarations have no direct entry in the provider lock.
// Custom managers do not establish which part of a locked file they edit.
pub(crate) fn check(group: &crate::Group, files: &BTreeMap<String, String>) -> Result<(), String> {
    // A custom manager may target the lock text directly. A manifest-only
    // approval can never substitute for a reviewed complete provider lock.
    if group
        .updates
        .iter()
        .any(|update| owner(&update.dep.file).is_some())
    {
        return Err(HOLD.into());
    }
    let targets = group
        .updates
        .iter()
        .filter_map(|update| {
            let dep = &update.dep;
            (manifest(&dep.file)
                && !(dep.manager == "terraform"
                    && matches!(
                        dep.datasource.as_str(),
                        "github-releases" | "terraform-module"
                    )))
            .then_some(dep.file.as_str())
        })
        .collect::<BTreeSet<_>>();
    if !targets.is_empty()
        && files.keys().filter_map(|path| owner(path)).any(|prefix| {
            targets
                .range(prefix..)
                .next()
                .is_some_and(|path| path.starts_with(prefix))
        })
    {
        return Err(HOLD.into());
    }
    Ok(())
}

fn independent_spans(file: &str, source: &str) -> Result<Vec<Range<usize>>, String> {
    let mut spans = Vec::new();
    super::text::walk_terraform(file, source, |kind, _, _, span| {
        if matches!(kind, "github-releases" | "terraform-module") {
            if spans.len() >= 256 {
                return Err(HOLD.into());
            }
            spans.push(span);
        }
        Ok(())
    })?;
    Ok(spans)
}

// A staged proposal no longer carries the manager's declaration identity.
// Prove that all changed bytes belong to CLI or module version literals.
// Comparing just extracted providers would miss unsupported declarations.
pub(crate) fn check_locked(file: &str, original: &str, edited: &str) -> Result<(), String> {
    let before = independent_spans(file, original)?;
    let after = independent_spans(file, edited)?;
    if before.len() != after.len() {
        return Err(HOLD.into());
    }
    let (mut left, mut right) = (0, 0);
    for (old, new) in before.into_iter().zip(after) {
        if original[left..old.start] != edited[right..new.start] {
            return Err(HOLD.into());
        }
        left = old.end;
        right = new.end;
    }
    if original[left..] != edited[right..] {
        return Err(HOLD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_module_and_cli_changes_cannot_hide_a_provider_or_source_edit() -> Result<(), String> {
        let file = "main.tf";
        let source = r#"terraform {
  required_version = "1.8.1"
  required_providers {
    aws = {
      source = "hashicorp/aws"
      version = "1.0.0"
    }
  }
}
module "network" {
  source = "example/network/aws"
  version = "3.0.0"
}
"#;
        let changed = source.replace("1.8.1", "1.10.0").replace("3.0.0", "3.1.0");
        check_locked(file, source, &changed)?;
        for (from, to) in [
            ("1.0.0", "1.1.0"),
            ("hashicorp/aws", "company/aws"),
            ("example/network/aws", "example/other/aws"),
            ("1.10.0", "~> 1.10.0"),
            ("3.1.0", "latest"),
        ] {
            assert!(
                check_locked(file, source, &changed.replace(from, to)).is_err(),
                "{from}"
            );
        }
        Ok(())
    }
}
