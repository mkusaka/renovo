//! One inert HTML script or preload declaration with an observed cdnjs
//! catalog. This editor is only used by offline plan/patch, never by a
//! provider's general edit function or the checked publication APIs.
use super::Files;
use crate::{
    Dependency, Group, Update,
    custom::CustomManagers,
    registry::HtmlCdnjs,
    snapshot::Input,
    unique_json::{Unique, from_object},
};
use regex::Regex;
use semver::Version;
use std::{collections::BTreeSet, ops::Range, sync::LazyLock};

const INVALID: &str = "unsupported HTML cdnjs snapshot";

// Match one complete, static document, not an arbitrary URL inside it.
// Both HTML shell tags and both URL quotes must be paired. The version
// span belongs to the URL, even if the title repeats the same number.
static DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\A[ \t\r\n]*",
        r"(?:(?P<doc><!doctype html>)[ \t\r\n]*<html><head><title>[^<>&]*</title>[ \t\r\n]*)?",
        r#"(?:(?P<script><script)[ \t\r\n]+(?:type="text/javascript"[ \t\r\n]+)?src="#,
        r#"|<link[ \t\r\n]+rel=(?:"preload"|'preload')[ \t\r\n]+as=(?:"script"|'script')[ \t\r\n]+href=)"#,
        r#"(?P<open>["'])https://cdnjs\.cloudflare\.com/ajax/libs/"#,
        r"(?P<library>[a-z0-9][a-z0-9-]*)/(?P<version>[0-9]+\.[0-9]+\.[0-9]+)/",
        r#"(?P<asset>[a-zA-Z0-9][a-zA-Z0-9_.-]*\.js)(?P<close>["'])[ \t]*"#,
        r"(?P<end>></script>|/?>)[ \t\r\n]*(?P<shell></head></html>)?[ \t\r\n]*\z",
    ))
    .expect("static HTML cdnjs declaration")
});

fn declaration(file: &str, text: &str) -> Option<(Dependency, Range<usize>)> {
    let cap = DECLARATION.captures(text)?;
    if cap.name("doc").is_some() != cap.name("shell").is_some()
        || cap.name("script").is_some() != (&cap["end"] == "></script>")
        || cap["open"] != cap["close"]
    {
        return None;
    }
    let pin = cap.name("version")?;
    Version::parse(pin.as_str()).ok()?;
    let dependency = Dependency {
        manager: "html".into(),
        file: file.to_owned(),
        datasource: "cdnjs".into(),
        name: format!("{}/{}", &cap["library"], &cap["asset"]),
        current: pin.as_str().into(),
    };
    Some((dependency, pin.range()))
}

// The manager's local name is the library, while packageName includes
// the asset. Do not silently apply a local-name selector to that key.
fn upper_bound(config: &str, package: &str) -> Option<Option<Version>> {
    let Unique(doc) = from_object::<Unique<true>>(config.as_bytes()).ok()?;
    let fields = doc.as_object()?;
    if fields.is_empty() {
        return Some(None);
    }
    let [rule] = fields.get("packageRules")?.as_array()?.as_slice() else {
        return None;
    };
    let [name] = rule.get("matchPackageNames")?.as_array()?.as_slice() else {
        return None;
    };
    let limit = rule.get("allowedVersions")?.as_str()?.strip_prefix('<')?;
    let version = Version::parse(limit).ok()?;
    if fields.len() != 1
        || rule.as_object()?.len() != 2
        || name.as_str()? != package
        || !version.pre.is_empty()
        || !version.build.is_empty()
    {
        return None;
    }
    Some(Some(version))
}

/// Binding for a single observed HTML declaration. No verified patch
/// constructor accepts this binding or an arbitrary HTML edit.
pub struct ObservedHtml {
    dep: Dependency,
    original: String,
    pin: Range<usize>,
    eligible: BTreeSet<String>,
}

impl ObservedHtml {
    #[doc(hidden)]
    pub fn bind(input: &mut Input) -> Result<Option<Self>, &'static str> {
        input
            .html_cdnjs
            .take()
            .map(|page| Self::observe(input, page).ok_or(INVALID))
            .transpose()
    }

    fn observe(input: &mut Input, page: HtmlCdnjs) -> Option<Self> {
        let clock = input.time.as_ref()?;
        if !input.presets.is_empty()
            || !clock.published.is_empty()
            || !input.releases.is_empty()
            || input.sources.is_some()
            || input.github_release_pages.is_some()
            || input.node_index.is_some()
            || input.npm_packuments.is_some()
            || input.pypi_projects.is_some()
            || input.crate_sparse.is_some()
            || input.helm_index.is_some()
            || input.hex_public.is_some()
            || input.maven_literal.is_some()
            || input.galaxy_role.is_some()
            || input.packagist_p2.is_some()
            || input.rubygems_literal.is_some()
            || input.puppet_forge.is_some()
            || input.jenkins_plugins.is_some()
            || input.dotnet_sdk_index.is_some()
            || input.nuget_v3_registration.is_some()
            || input.fvm_linux.is_some()
            || input.ruby_version_index.is_some()
        {
            return None;
        }
        let mut documents = input
            .files
            .iter()
            .filter(|(path, _)| path.ends_with(".htm") || path.ends_with(".html"));
        let (file, original) = documents.next()?;
        if documents.next().is_some() {
            return None;
        }
        let (dep, pin) = declaration(file, original)?;
        let bound = upper_bound(&input.config, &dep.name)?;
        let labels = page.catalog(&dep.name, clock.now)?;
        if !labels.contains(&dep.current) {
            return None;
        }
        let current = Version::parse(&dep.current).ok()?;
        let mut eligible = BTreeSet::new();
        for label in &labels {
            let next = Version::parse(label).ok()?;
            if next > current
                && next.pre.is_empty()
                && bound.as_ref().is_none_or(|limit| &next < limit)
            {
                eligible.insert(label.clone());
            }
        }
        input.releases.insert(format!("cdnjs:{}", dep.name), labels);
        Some(Self {
            dep,
            original: original.clone(),
            pin,
            eligible,
        })
    }

    #[doc(hidden)]
    pub fn attach(&self, deps: &mut Vec<Dependency>) -> Result<(), &'static str> {
        if !deps.is_empty() {
            return Err(INVALID);
        }
        deps.push(self.dep.clone());
        Ok(())
    }

    pub(super) fn edit(&self, text: &str, update: &Update) -> Result<String, String> {
        if text != self.original || update.dep != self.dep || !self.eligible.contains(&update.next)
        {
            return Err(INVALID.into());
        }
        let mut after = text.to_owned();
        after.replace_range(self.pin.clone(), &update.next);
        let (actual, _) = declaration(&self.dep.file, &after).ok_or(INVALID)?;
        let mut expected = self.dep.clone();
        expected.current.clone_from(&update.next);
        if actual != expected {
            return Err(INVALID.into());
        }
        Ok(after)
    }

    #[doc(hidden)]
    pub fn patch(
        &self,
        group: &Group,
        files: &Files,
        custom: &CustomManagers,
    ) -> Result<Files, String> {
        let [update] = group.updates.as_slice() else {
            return Err(INVALID.into());
        };
        if update.dep != self.dep {
            return Err(INVALID.into());
        }
        crate::lockfile::gradle::guard::direct(group)?;
        super::reconstruct_scoped(group, files, custom, Some(self), |_, _, _| Ok(()))
    }

    #[doc(hidden)]
    pub fn check<'a>(
        &self,
        group: &'a Group,
        files: &Files,
        custom: &CustomManagers,
    ) -> Result<Vec<&'a str>, String> {
        self.patch(group, files, custom)?;
        Ok(group.updates.iter().map(|u| u.dep.file.as_str()).collect())
    }
}
