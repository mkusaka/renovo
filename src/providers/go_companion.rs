//! Go dependency planning may observe manifest-only changes. Ordinary
//! reconstruction cannot certify a project whose sums/workspace/vendor
//! artifacts need independent regeneration.
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

pub(crate) const HOLD: &str = "Go module artifact verification required";

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn manifest(path: &str) -> bool {
    basename(path).eq_ignore_ascii_case("go.mod")
}

pub(crate) fn directory(path: &str) -> &str {
    &path[..path.len() - basename(path).len()]
}

#[derive(Clone, Copy)]
pub(crate) struct Owner<'a> {
    prefix: &'a str,
    sibling: bool,
}

impl Owner<'_> {
    pub(crate) fn owns(self, path: &str) -> bool {
        if self.sibling {
            self.prefix == directory(path)
        } else {
            // Prefix includes the exact trailing directory separator or
            // is empty at the repository root.
            path.starts_with(self.prefix)
        }
    }

    pub(crate) fn conflicts(self, directories: &BTreeSet<&str>) -> bool {
        if self.sibling {
            directories.contains(self.prefix)
        } else {
            directories
                .range(self.prefix..)
                .next()
                .is_some_and(|path| path.starts_with(self.prefix))
        }
    }
}

pub(crate) fn companion(path: &str) -> Option<Owner<'_>> {
    let name = basename(path);
    let prefix = directory(path);
    if name.eq_ignore_ascii_case("go.sum") {
        return Some(Owner {
            prefix,
            sibling: true,
        });
    }
    if name.eq_ignore_ascii_case("go.work") || name.eq_ignore_ascii_case("go.work.sum") {
        return Some(Owner {
            prefix,
            sibling: false,
        });
    }
    if name.eq_ignore_ascii_case("modules.txt") {
        let vendor = basename(prefix.strip_suffix('/')?);
        if vendor.eq_ignore_ascii_case("vendor") {
            return Some(Owner {
                prefix: &prefix[..prefix.len() - vendor.len() - 1],
                sibling: false,
            });
        }
    }
    None
}

pub(crate) fn check(group: &crate::Group, files: &BTreeMap<String, String>) -> Result<(), String> {
    let mut targets = BTreeSet::new();
    for update in &group.updates {
        let dep = &update.dep;
        if companion(&dep.file).is_some() {
            return Err(HOLD.into());
        }
        if manifest(&dep.file)
            && !(dep.manager == "gomod" && dep.datasource == "golang-version" && dep.name == "go")
        {
            targets.insert(directory(&dep.file));
        }
    }
    if !targets.is_empty()
        && files
            .keys()
            .filter_map(|path| companion(path))
            .any(|owner| owner.conflicts(&targets))
    {
        return Err(HOLD.into());
    }
    Ok(())
}

fn toolchain(source: &str) -> Result<Range<usize>, String> {
    let mut span = None;
    let mut duplicate = false;
    super::text::walk_go(source, |kind, name, _, range| {
        if kind == "golang-version" && name == "go" && span.replace(range).is_some() {
            duplicate = true;
        }
    })?;
    if duplicate {
        return Err(HOLD.into());
    }
    span.ok_or_else(|| HOLD.into())
}

// A committed candidate has lost its group/manager identity. Prove that
// the only changed bytes are a supported Go toolchain version literal.
pub(crate) fn check_locked(original: &str, edited: &str) -> Result<(), String> {
    let old = toolchain(original).map_err(|_| HOLD)?;
    let new = toolchain(edited).map_err(|_| HOLD)?;
    if original.get(..old.start).ok_or(HOLD)? != edited.get(..new.start).ok_or(HOLD)?
        || original.get(old.end..).ok_or(HOLD)? != edited.get(new.end..).ok_or(HOLD)?
    {
        return Err(HOLD.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_scopes_do_not_union_neighbor_modules() {
        let manifest = "service/app/go.mod";
        for path in [
            "service/app/go.sum",
            "service/app/GO.SUM",
            "go.work",
            "service/go.work.sum",
            "service/app/go.work",
            "vendor/modules.txt",
            "service/vendor/MODULES.TXT",
            "service/app/VENDOR/modules.txt",
        ] {
            assert!(companion(path).unwrap().owns(manifest), "{path}");
        }
        for path in [
            "go.sum",
            "service/go.sum",
            "service/ap/go.sum",
            "services/go.work",
            "service/ap/go.work",
            "service/app/child/go.work",
            "service/ap/vendor/modules.txt",
            "service/app/child/vendor/modules.txt",
        ] {
            assert!(!companion(path).unwrap().owns(manifest), "{path}");
        }
        assert!(companion("service/notvendor/modules.txt").is_none());
        assert!(companion("service/app/vendor/readme.txt").is_none());
    }

    #[test]
    fn only_numeric_toolchain_span_is_independent_of_companions() {
        let old = "module example.invalid/project\n\ngo 1.24\ntoolchain go1.24.1\n\nrequire example.invalid/leaf v1.0.0\n";
        let allowed = old.replace("go1.24.1", "go1.24.2");
        assert!(check_locked(old, &allowed).is_ok());
        for changed in [
            allowed.replace("v1.0.0", "v1.1.0"),
            allowed.replace("go 1.24", "go 1.25"),
            allowed.replace("example.invalid/leaf", "example.invalid/other"),
            allowed.replace("toolchain go", "toolchain  go"),
            allowed.clone() + "exclude example.invalid/leaf v1.1.0\n",
            old.replace("toolchain go1.24.1\n", ""),
        ] {
            assert!(check_locked(old, &changed).is_err());
        }
    }
}
