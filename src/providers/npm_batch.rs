//! Dry-run validation of independent literal edits in one npm manifest.
//! Publication still reconstructs every byte through the ordinary editor.
use super::{Update, locate, numeric_pin};
use std::collections::BTreeMap;

fn exact(text: &str) -> bool {
    matches!(numeric_pin(text), Some((_, 3)))
}

/// Return false to replay the general editor. Only unprefixed, stable,
/// three-component npm pins can take this path. Their substitutions cannot
/// change JSON token boundaries, section selection or another package name.
pub(crate) fn check(file: &str, original: &str, updates: &[Update]) -> Result<bool, String> {
    if updates.len() < 2
        || file.rsplit('/').next() != Some("package.json")
        || !updates.iter().all(|u| {
            u.dep.manager == "npm"
                && u.dep.datasource == "npm"
                && u.dep.file == file
                // Yarn changes package identity across major versions. Replay
                // every possible packageManager identity in original order.
                && !matches!(u.dep.name.as_str(), "npm" | "pnpm" | "bun" | "yarn" | "@yarnpkg/cli-dist")
                && exact(&u.dep.current)
                && exact(&u.next)
        })
    {
        return Ok(false);
    }
    let mut pending = BTreeMap::new();
    for update in updates {
        if update.dep.current == update.next {
            return Err("empty manifest edit".into());
        }
        if pending
            .insert(update.dep.name.as_str(), (&update.dep, false))
            .is_some()
        {
            return Err("duplicate planned dependency".into());
        }
    }
    // Use the dispatcher's own locator, including special paths that take
    // precedence over the package.json basename. Keep matched entries until
    // EOF so repeated declarations can't disappear from the ambiguity check.
    let mut end = 0;
    for hit in locate(file, original)? {
        let Some((expected, seen)) = pending.get_mut(hit.dep.name.as_str()) else {
            continue;
        };
        if hit.dep != **expected {
            continue;
        }
        if *seen || hit.span.start < end || original.get(hit.span.clone()) != Some(&hit.dep.current)
        {
            return Err("ambiguous dependency location".into());
        }
        *seen = true;
        end = hit.span.end;
    }
    if pending.values().any(|(_, found)| !found) {
        return Err("stale or unsupported dependency".into());
    }
    Ok(true)
}
