//! Structural check for the result of a nonempty offline update. This does
//! not establish the dependency graph, versions, checksums or provenance.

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

pub(super) fn recognizes(content: &str) -> bool {
    let mut lines = content.lines().filter(|s| !s.is_empty()).peekable();
    let mut resolved = false;
    while lines
        .next_if(|s| matches!(*s, "GEM" | "GIT" | "PATH" | "PLUGIN SOURCE"))
        .is_some()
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
                if !gem.contains(" (") || !dependency(gem) {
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
        if !dependency(&line[2..]) {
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
    dependencies && lines.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::recognizes;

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
}
