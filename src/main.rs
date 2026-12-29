#![forbid(unsafe_code)]
use renovo::{isolation, planner, providers};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::ExitCode,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    files: BTreeMap<String, String>,
    config: String,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    presets: BTreeMap<String, String>,
    releases: BTreeMap<String, Vec<String>>,
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let command = args.first().and_then(|v| v.to_str());
    if command == Some("snapshot") {
        let paths = args[1..]
            .iter()
            .map(|p| p.to_str().map(String::from).ok_or("invalid path"))
            .collect::<Result<Vec<_>, _>>()?;
        let (revision, mut files) = renovo::git::capture(&paths)?;
        let configs: Vec<_> = [
            "renovate.json",
            "renovate.json5",
            ".github/renovate.json",
            ".github/renovate.json5",
        ]
        .iter()
        .filter_map(|key| files.remove(*key))
        .collect();
        if configs.len() > 1 {
            return Err("ambiguous configuration".into());
        }
        let config = configs.first().map_or("{}", String::as_str);
        return output(
            &serde_json::json!({"files":files,"revision":revision,"config":config,"releases":{}}),
        );
    }
    if !matches!(
        (command, args.len()),
        (Some("plan" | "extract"), 1) | (Some("patch"), 2) | (Some("branch"), 3)
    ) {
        return Err(
            "usage: renovo (plan | extract | patch GROUP | branch GROUP BASE_SHA) < snapshot.json"
                .into(),
        );
    }
    const MAX: u64 = 16 * 1024 * 1024;
    let mut data = Vec::new();
    io::stdin()
        .take(MAX + 1)
        .read_to_end(&mut data)
        .map_err(|_| "snapshot read failed")?;
    if data.len() as u64 > MAX {
        return Err("snapshot exceeds 16 MiB".into());
    }
    let input: Input = serde_json::from_slice(&data).map_err(|_| "invalid snapshot")?;
    drop(data);
    let custom = renovo::custom::CustomManagers::parse_layers(&[&input.config], &input.presets)
        .map_err(|_| "invalid or unsupported config")?;
    let mut deps = Vec::new();
    for (path, source) in &input.files {
        if !renovo::git::valid_path(path) {
            return Err("invalid path".into());
        }
        deps.extend(
            custom
                .extract(path, source)
                .map_err(|_| "custom extraction failed")?,
        );
        deps.extend(providers::extract(path, source).map_err(|_| "manifest parsing failed")?);
    }
    if command == Some("extract") {
        return output(&deps);
    }
    let (groups, warnings) =
        planner::plan_layers(&[&input.config], &input.presets, &deps, &input.releases)
            .map_err(|_| "invalid or unsupported config")?;
    if args.len() > 1 {
        if !warnings.is_empty() {
            return Err("incomplete lookup".into());
        }
        let group = groups
            .iter()
            .find(|g| args[1].to_str() == Some(g.name.as_str()))
            .ok_or("unknown group")?;
        let staged = renovo::publish::reconstruct_with(group, &input.files, &custom)?;
        if command == Some("patch") {
            return output(&staged);
        }
        let base = args[2].to_str().ok_or("invalid revision")?;
        let expected = input.revision.as_deref().unwrap_or(base);
        let patch =
            renovo::publish::validate_with(group, &input.files, &staged, expected, base, &custom)?;
        return output(&renovo::git::create_branch(&patch, &input.files)?);
    }
    let mut plans = Vec::new();
    for group in &groups {
        let jobs = isolation::jobs(group)?;
        let staged = renovo::publish::reconstruct_with(group, &input.files, &custom)?;
        plans.push(serde_json::json!({"name":group.name,"jobs":jobs,"checked_files":staged.keys().collect::<Vec<_>>()}));
    }
    let report = serde_json::json!({"schema":1,"groups":plans,"warnings":warnings,"dependencies":deps.len()});
    output(&report)
}
fn output(report: &impl serde::Serialize) -> Result<(), String> {
    serde_json::to_writer_pretty(io::stdout().lock(), report).map_err(|_| "output failed")?;
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("renovo: {e}");
            ExitCode::FAILURE
        }
    }
}
