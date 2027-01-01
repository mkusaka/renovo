//! Ordinary manifest-only Hex snapshots. The existing exact writer
//! renders both a bare pin and an equality as an explicit equality.
use super::{Age, PreparedPlan, Versioning};
use crate::{Dependency, registry::HexPublic, snapshot::Input};
use std::collections::BTreeMap;

const INVALID: &str = "unsupported supplied Hex declaration";

fn owner(input: &Input, dep: &Dependency) -> Result<&'static str, &'static str> {
    let manager = match (dep.file.as_str(), dep.manager.as_str()) {
        ("mix.exs", "mix") => "mix",
        ("rebar.config", "rebar") => "rebar",
        _ => return Err(INVALID),
    };
    let file = input.files.get(&dep.file).ok_or(INVALID)?;
    if dep.datasource != "hex"
        || !crate::providers::hex::exact(&dep.current)
        || crate::providers::hex::declarations(&dep.file, file).map_err(|_| INVALID)?
            != std::slice::from_ref(dep)
    {
        return Err(INVALID);
    }
    // The planner still applies its exact literal and unlocked-file
    // checks. A second manifest must not supply another declaration.
    if input.files.keys().any(|path| {
        let leaf = path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_end_matches(['.', ' ']);
        path != &dep.file
            && ["mix.exs", "rebar.config", "mix.lock", "rebar.lock"]
                .iter()
                .any(|name| leaf.eq_ignore_ascii_case(name))
    }) {
        return Err(INVALID);
    }
    Ok(manager)
}

impl PreparedPlan {
    pub(super) fn bind_hex_public(
        &mut self,
        page: HexPublic,
        input: &mut Input,
        deps: &[Dependency],
    ) -> Result<(), &'static str> {
        let [dep] = deps else { return Err(INVALID) };
        if !matches!(self.cfg.versioning, Versioning::Hex)
            || self.cfg.separate_major_minor != Some(false)
            || self.cfg.range_strategy.is_some()
            || self.cfg.manager_range(&dep.manager).is_some()
            || !self.cfg.package_rules.is_empty()
            || !input.releases.is_empty()
            || input.sources.is_some()
            || input.github_release_pages.is_some()
            || input.node_index.is_some()
            || input.npm_packuments.is_some()
            || input.pypi_projects.is_some()
            || input.crate_sparse.is_some()
            || input.helm_index.is_some()
            || input.html_cdnjs.is_some()
        {
            return Err(INVALID);
        }
        let manager = owner(input, dep)?;
        let clock = input
            .time
            .as_mut()
            .filter(|t| t.published.is_empty())
            .ok_or(INVALID)?;
        let catalog = page.catalog(&dep.name, clock.now)?;
        let pin = dep.current.strip_prefix("== ").unwrap_or(&dep.current);
        if !catalog.contains_key(pin) {
            return Err(INVALID);
        }
        let (current, _) = Versioning::Hex.current(pin).ok_or(INVALID)?;
        let needs_date = [
            self.cfg.minimum_release_age,
            self.cfg
                .managers
                .get(manager)
                .and_then(|opts| opts.minimum_release_age),
            self.cfg.major.minimum_release_age,
            self.cfg.minor.minimum_release_age,
            self.cfg.patch.minimum_release_age,
        ]
        .into_iter()
        .flatten()
        .any(|age| age.0 > 0);
        let mut labels = Vec::with_capacity(catalog.len());
        let mut dates = BTreeMap::new();
        for (label, release) in catalog {
            let (version, _) = Versioning::Hex.current(&label).ok_or(INVALID)?;
            // A historical undated row below the active pin has no
            // bearing on eligibility. Do not invent a publication time.
            // A newer retired candidate is outside the compared policy.
            if version > current && (release.retired || (needs_date && release.published.is_none()))
            {
                return Err(INVALID);
            }
            if let Some(when) = release.published {
                dates.insert(label.clone(), when);
            }
            labels.push(label);
        }
        let key = format!("hex:{}", dep.name);
        clock.published.insert(key.clone(), dates);
        input.releases.insert(key, labels);
        self.cfg
            .minimum_release_age_buffer
            .get_or_insert(Age(30 * 60));
        Ok(())
    }
}
