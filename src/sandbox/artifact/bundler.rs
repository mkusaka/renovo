//! Validate requested Gemfile edits against direct entries and resolved gems.
//! Full graph checks, source approvals and checksums belong to the publisher.
use crate::{Update, planner::numeric_pin};
use std::collections::BTreeMap;

struct Target<'a> {
    op: &'static str,
    version: &'a str,
    exact: Option<&'a str>,
    resolved: bool,
    direct: bool,
}

impl<'a> Target<'a> {
    fn new(update: &'a Update, pinned: bool) -> Self {
        let op = if update.dep.current.starts_with("~>") {
            "~>"
        } else if update.dep.current.starts_with(">=") {
            ">="
        } else {
            "="
        };
        let version = update.next.strip_prefix(op).unwrap_or(&update.next);
        Self {
            op,
            version: version.trim_start(),
            exact: pinned.then(|| update.requested_release()),
            resolved: false,
            direct: false,
        }
    }

    fn accepts(&self, resolved: &str) -> bool {
        if self.exact.is_some_and(|exact| exact != resolved) {
            return false;
        }
        if self.op == "=" {
            return self.version == resolved;
        }
        let Some((lower, precision)) = numeric_pin(self.version) else {
            return false;
        };
        let Some((actual, _)) = numeric_pin(resolved) else {
            return false;
        };
        let minor_ok = precision < 3 || actual.minor == lower.minor;
        let same_series = actual.major == lower.major && minor_ok;
        actual >= lower && (self.op == ">=" || same_series)
    }

    fn matches_requirement(&self, requirement: &str) -> bool {
        requirement.split_once(' ') == Some((self.op, self.version))
    }
}

// Ignore unrelated dependencies. A missing "!" on the direct declaration
// does not establish that the resolved spec came from a registry section.
fn observe(line: &str, targets: &mut BTreeMap<&str, Target<'_>>, section: &str) -> bool {
    let name = line.split([' ', '!']).next().unwrap_or_default();
    let Some(target) = targets.get_mut(name) else {
        return true;
    };
    let Some(value) = line
        .strip_prefix(name)
        .and_then(|v| v.strip_prefix(" ("))
        .and_then(|v| v.strip_suffix(')'))
    else {
        return false;
    };
    match section {
        "DEPENDENCIES" if !target.direct && target.matches_requirement(value) => {
            target.direct = true;
        }
        "GEM" if !target.resolved && target.accepts(value) => target.resolved = true,
        _ => return false,
    }
    true
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn dependency(value: &str) -> bool {
    let value = value.strip_suffix('!').unwrap_or(value);
    match value.split_once(" (") {
        None => token(value),
        Some((name, requirement)) => {
            token(name)
                && requirement
                    .strip_suffix(')')
                    .is_some_and(|s| !s.trim().is_empty() && !s.contains(['(', ')']))
        }
    }
}

pub(super) fn recognizes(content: &str, updates: &[Update], pinned: bool) -> bool {
    let mut targets = BTreeMap::new();
    for update in updates {
        let name = update.dep.name.as_str();
        if targets.insert(name, Target::new(update, pinned)).is_some() {
            return false;
        }
    }
    let mut lines = content.lines().filter(|s| !s.is_empty()).peekable();
    let mut resolved = false;
    while let Some(source) =
        lines.next_if(|s| matches!(*s, "GEM" | "GIT" | "PATH" | "PLUGIN SOURCE"))
    {
        let mut specs = false;
        let mut parent = false;
        while let Some(line) = lines.next_if(|s| s.starts_with("  ")) {
            if line == "  specs:" && !specs {
                specs = true;
            } else if !specs {
                if !line.contains(": ") {
                    return false;
                }
            } else if let Some(child) = line.strip_prefix("      ") {
                if !parent || !dependency(child) {
                    return false;
                }
            } else if let Some(gem) = line.strip_prefix("    ") {
                if !gem.contains(" (") || !dependency(gem) || !observe(gem, &mut targets, source) {
                    return false;
                }
                resolved = true;
                parent = true;
            } else {
                return false;
            }
        }
        if !specs {
            return false;
        }
    }
    if !resolved || lines.next() != Some("PLATFORMS") {
        return false;
    }
    let mut platforms = false;
    while let Some(line) = lines.next_if(|s| s.starts_with("  ")) {
        if !token(&line[2..]) {
            return false;
        }
        platforms = true;
    }
    if !platforms || lines.next() != Some("DEPENDENCIES") {
        return false;
    }
    let mut dependencies = false;
    while let Some(line) = lines.next_if(|s| s.starts_with("  ")) {
        if !dependency(&line[2..]) || !observe(&line[2..], &mut targets, "DEPENDENCIES") {
            return false;
        }
        dependencies = true;
    }
    for section in ["CHECKSUMS", "RUBY VERSION", "BUNDLED WITH"] {
        if lines.next_if_eq(&section).is_some() {
            let mut rows = 0;
            while let Some(line) = lines.next_if(|s| s.starts_with("  ")) {
                if line.trim().is_empty() {
                    return false;
                }
                rows += 1;
            }
            if rows == 0 || (section != "CHECKSUMS" && rows != 1) {
                return false;
            }
        }
    }
    let complete = targets.values().all(|t| t.direct && t.resolved);
    dependencies && lines.next().is_none() && complete
}

#[cfg(test)]
mod tests {
    use crate::{Update, providers};

    fn recognizes(content: &str) -> bool {
        super::recognizes(content, &[], false)
    }

    fn rake(current: &str, next: &str) -> Update {
        let manifest = format!("gem 'rake', '{current}'\n");
        Update {
            dep: providers::extract("Gemfile", &manifest).unwrap().remove(0),
            next: next.into(),
        }
    }

    const COMPACT: &str =
        "GEM\n  specs:\n    rake (13.2.1)\nPLATFORMS\n  ruby\nDEPENDENCIES\n  rake (= 13.2.1)\n";
    const FULL: &str = "GEM
  remote: https://rubygems.org/
  specs:
    rake (13.2.1)
    task (1.0.0)
      rake (~> 13.0, >= 13.2.0)

PLATFORMS
  ruby
  x86_64-linux-gnu

DEPENDENCIES
  rake (= 13.2.1)
  task

CHECKSUMS
  rake (13.2.1)
  task (1.0.0)

RUBY VERSION
   ruby 3.4.8p0

BUNDLED WITH
   2.6.9
";

    #[test]
    fn accepts_rehearsal_and_installed_gem_layouts() {
        assert!(recognizes(COMPACT));
        assert!(recognizes(FULL));
        assert!(recognizes(&FULL.replace('\n', "\r\n")));
        let path = "PATH\n  remote: .\n  specs:\n    local (1.0.0)\n\n";
        assert!(recognizes(&format!("{path}{COMPACT}  local!\n")));
    }

    #[test]
    fn requested_gems_require_a_registry_spec_even_without_a_source_marker() {
        let updates = [rake("12.0.0", "13.2.1")];
        for section in ["GIT", "PATH", "PLUGIN SOURCE"] {
            let substituted = COMPACT.replacen("GEM", section, 1);
            let unrelated =
                format!("{section}\n  specs:\n    local (1.0.0)\n      rake (>= 13.0)\n");
            let mixed = format!("{unrelated}{COMPACT}  local!\n");
            let conflict = format!("{section}\n  specs:\n    rake (13.2.1)\n{COMPACT}");
            for pinned in [false, true] {
                let accepts = |lock: &str| super::recognizes(lock, &updates, pinned);
                assert!(accepts(&mixed));
                assert!(!accepts(&substituted));
                assert!(!accepts(&conflict));
            }
        }
    }

    #[test]
    fn refuses_empty_repeated_reversed_and_truncated_sections() {
        for (old, new) in [
            ("GEM", "unrelated"),
            ("  specs:\n", ""),
            ("    rake (13.2.1)\n", ""),
            ("    rake (13.2.1)", "      rake (13.2.1)"),
            ("PLATFORMS", "DEPENDENCIES"),
            ("  ruby\n", ""),
            ("  ruby", "   ruby"),
            ("  ruby", "  ruby\nPLATFORMS\n  ruby"),
            ("DEPENDENCIES", "PLATFORMS"),
            ("  rake (= 13.2.1)\n", ""),
            ("  rake (= 13.2.1)", "  rake (= 13.2.1"),
            ("  rake (= 13.2.1)", "  rake\nDEPENDENCIES\n  rake"),
        ] {
            assert!(!recognizes(&COMPACT.replace(old, new)));
        }
        for suffix in ["junk", "BUNDLED WITH\n", "CHECKSUMS\n", "  "] {
            assert!(!recognizes(&format!("{COMPACT}{suffix}")));
        }
        assert!(!recognizes(&format!("{FULL}CHECKSUMS\n  rake (13.2.1)\n")));
    }

    #[test]
    fn required_gems_need_one_direct_and_one_resolved_entry() {
        let updates = [rake("12.0.0", "13.2.1")];
        assert!(super::recognizes(COMPACT, &updates, false));
        assert!(super::recognizes(FULL, &updates, false));
        for (old, new) in [
            ("rake (13.2.1)", "rake (12.0.0)"),
            ("rake (13.2.1)", "other (13.2.1)"),
            ("rake (= 13.2.1)", "rake (>= 13.2.1)"),
            ("rake (= 13.2.1)", "other (= 13.2.1)"),
            ("rake (= 13.2.1)", "rake (= 13.2.1)!"),
            ("rake (= 13.2.1)", "rake"),
            ("rake (= 13.2.1)", "rake (= 13.2.1)\n  rake (= 13.2.1)"),
            ("rake (13.2.1)", "rake (13.2.1)\n    rake (13.2.1)"),
        ] {
            let candidate = COMPACT.replace(old, new);
            assert!(recognizes(&candidate));
            assert!(!super::recognizes(&candidate, &updates, false));
        }
        let duplicate = [updates[0].clone(), updates[0].clone()];
        assert!(!super::recognizes(COMPACT, &duplicate, false));
    }

    #[test]
    fn private_admission_keeps_pessimistic_edits_bound_to_one_release() {
        let updates = [rake("~>12.0.0", "13.2.0")];
        let later = COMPACT.replace("= 13.2.1", "~> 13.2.0");
        assert!(super::recognizes(&later, &updates, false));
        assert!(!super::recognizes(&later, &updates, true));
        let exact = later.replace("(13.2.1)", "(13.2.0)");
        assert!(super::recognizes(&exact, &updates, true));
    }

    #[test]
    fn pessimistic_precision_and_lower_bounds_follow_the_edited_operator() {
        for (old, next, requirement, selected, valid) in [
            ("~> 12.0", "~> 13.1", "~> 13.1", "13.9.0", true),
            ("~> 12.0", "~> 13.1", "~> 13.1", "14.0.0", false),
            ("~>12.0.0", "13.2.0", "~> 13.2.0", "13.2.1", true),
            ("~>12.0.0", "13.2.0", "~> 13.2.0", "13.3.0", false),
            (">= 12.0.0", ">= 13.0.0", ">= 13.0.0", "14.0.0", true),
            (">= 12.0.0", ">= 13.0.0", ">= 13.0.0", "12.9.9", false),
        ] {
            let content = COMPACT
                .replace("= 13.2.1", requirement)
                .replace("(13.2.1)", &format!("({selected})"));
            let updates = [rake(old, next)];
            assert_eq!(super::recognizes(&content, &updates, false), valid);
        }
    }
}
