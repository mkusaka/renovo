//! Closed immutable single Terraform provider-root boundary for a local
//! reviewed mirror branch. No provider, init, plan, apply or remote stage.
use crate::lockfile::terraform::MirrorProposal;
use std::{collections::BTreeMap, iter};

type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported Terraform mirror branch layout";
const MAX_TRACKED: usize = 4096;
const MAX_ALIAS_BYTES: usize = 8 * 1024 * 1024;

fn reserved(name: &str) -> bool {
    name.ends_with(".tf")
        || name.ends_with(".tf.json")
        || name.ends_with(".tfvars")
        || name.ends_with(".tfvars.json")
        || name.ends_with(".tfstate")
        || name.contains(".tfstate.")
        || name.ends_with(".tfplan")
        || name.ends_with(".hcl")
        || matches!(
            name,
            ".terraform"
                | ".terraform.d"
                | "terraform.d"
                | ".terraformrc"
                | "terraform.rc"
                | ".terraform-version"
                | ".tofu"
                | ".tofu-version"
                | ".tool-versions"
                | ".mise.toml"
                | "mise.toml"
                | ".mise"
                | "modules"
                | "vendor"
                | ".gitmodules"
        )
}

fn portable(part: &str) -> bool {
    if part.is_empty()
        || part.len() > 128
        || part.ends_with(['.', ' '])
        || !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+@".contains(&b))
    {
        return false;
    }
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        && !stem
            .strip_prefix("com")
            .or_else(|| stem.strip_prefix("lpt"))
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
}

fn eligible(path: &str, mode: &str, files: &Files) -> bool {
    if !matches!(mode, "100644" | "100755")
        || path.len() > 512
        || !super::valid_path(path)
        || path.split('/').count() > 32
        || !path.split('/').all(portable)
    {
        return false;
    }
    let folded = path.to_ascii_lowercase();
    if files.contains_key(path) {
        // The two selected inputs are sealed by independently reviewed
        // byte reconstruction, with no hidden alternate root directory.
        return folded
            .rsplit_once('/')
            .is_none_or(|(dir, _)| !dir.split('/').any(reserved));
    }
    // This narrow, complete standalone root deliberately holds alternate
    // Terraform/HCL/config/module/state inputs anywhere in the tracked
    // tree. It is not a claim they necessarily influence this manifest.
    !folded.split('/').any(reserved)
}

struct Roster {
    aliases: BTreeMap<String, (String, bool)>,
    budget: usize,
    tracked: usize,
    reviewed: usize,
}

impl Roster {
    fn new() -> Self {
        Self {
            aliases: BTreeMap::new(),
            budget: MAX_ALIAS_BYTES,
            tracked: 0,
            reviewed: 0,
        }
    }

    fn admit(&mut self, path: &str, mode: &str, files: &Files) -> bool {
        if self.tracked >= MAX_TRACKED || !eligible(path, mode, files) {
            return false;
        }
        let folded = path.to_ascii_lowercase();
        for end in path
            .match_indices('/')
            .map(|(end, _)| end)
            .chain(iter::once(path.len()))
        {
            let spelling = &path[..end];
            let key = &folded[..end];
            let file = end == path.len();
            if let Some((prior, was_file)) = self.aliases.get(key) {
                if prior != spelling || *was_file || file {
                    return false;
                }
            } else {
                let Some(remaining) = self.budget.checked_sub(end.saturating_mul(2)) else {
                    return false;
                };
                self.budget = remaining;
                self.aliases
                    .insert(key.to_owned(), (spelling.to_owned(), file));
            }
        }
        self.tracked += 1;
        if files.contains_key(path) {
            self.reviewed += 1;
        }
        true
    }
}

pub(super) fn check(base: &str, proposal: &MirrorProposal) -> Result<(), String> {
    let originals = proposal.originals();
    let changes = proposal.changes();
    let (directory, basename) = proposal
        .manifest()
        .rsplit_once('/')
        .map_or(("", proposal.manifest()), |(dir, name)| (dir, name));
    let folded = basename.to_ascii_lowercase();
    let expected_lock = if directory.is_empty() {
        ".terraform.lock.hcl".to_owned()
    } else {
        format!("{directory}/.terraform.lock.hcl")
    };
    if originals.len() != 2
        || changes.len() != 2
        || !basename.ends_with(".tf")
        || folded == "override.tf"
        || folded.ends_with("_override.tf")
        || proposal.lock() != expected_lock
        || [proposal.manifest(), proposal.lock()]
            .into_iter()
            .any(|path| !originals.contains_key(path) || !changes.contains_key(path))
    {
        return Err(BAD.into());
    }
    let paths = originals.keys().cloned().collect::<Vec<_>>();
    let (observed, captured) = super::capture(&paths)?;
    if observed != base || &captured != originals {
        return Err("Terraform mirror snapshot mismatch".into());
    }
    let mut roster = Roster::new();
    super::check_tree(base, |path, _, mode| roster.admit(path, mode, originals))?;
    if roster.reviewed != originals.len() {
        return Err(BAD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_roster_holds_alternate_configuration_state_and_nonportable_aliases() {
        let files = Files::from([
            ("service/main.tf".into(), String::new()),
            ("service/.terraform.lock.hcl".into(), String::new()),
        ]);
        let mut roster = Roster::new();
        for path in [
            "service/main.tf",
            "service/.terraform.lock.hcl",
            "README.md",
            "docs/guide.md",
            ".github/workflows/test.yml",
        ] {
            assert!(roster.admit(path, "100644", &files), "{path}");
        }
        for path in [
            "other/main.tf",
            "service/override.tf",
            "service/network_override.tf",
            "service/main.tf.json",
            "service/prod.tfvars",
            "service/conf.tfvars.json",
            "other/.terraform.lock.hcl",
            "service/.terraform/plugins/blob",
            ".terraformrc",
            "terraform.rc",
            ".terraform.d/plugins/fixture",
            "service/terraform.tfstate",
            "service/terraform.tfstate.backup",
            "terraform.tfstate.d/workspace/state",
            "service/plan.tfplan",
            "terragrunt.hcl",
            "root.hcl",
            ".terraform-version",
            ".tool-versions",
            "modules/example/README.md",
            "vendor/example.txt",
            ".gitmodules",
            "SERVICE/notes.txt",
            "service/MAIN.TF",
            "README.MD",
            "service/main.tf/child.txt",
            "docs/aux.txt",
            "docs/COM0.txt",
            "docs/short name.md",
            "docs/資料.md",
        ] {
            assert!(!roster.admit(path, "100644", &files), "{path}");
        }
        assert!(!roster.admit("link", "120000", &files));
        assert!(!roster.admit("module", "160000", &files));
        assert_eq!(roster.reviewed, 2);
    }
}
