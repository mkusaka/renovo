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
    releases: BTreeMap<String, Vec<String>>,
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 1 || args[0] != "plan" {
        return Err("usage: renovo plan < snapshot.json".into());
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
    let mut deps = Vec::new();
    for (path, source) in &input.files {
        if path.contains(['\\', ':'])
            || path.chars().any(char::is_control)
            || path
                .split('/')
                .any(|p| matches!(p, "" | "." | ".." | ".git"))
        {
            return Err("invalid path".into());
        }
        deps.extend(providers::extract(path, source).map_err(|_| "manifest parsing failed")?);
    }
    let (groups, warnings) = planner::plan_with_diagnostics(&input.config, &deps, &input.releases)
        .map_err(|_| "invalid or unsupported config")?;
    let mut plans = Vec::new();
    for group in &groups {
        let jobs = isolation::jobs(group)?;
        let mut staged = BTreeMap::new();
        for update in &group.updates {
            let file = &update.dep.file;
            let original = input.files.get(file).ok_or("missing manifest")?;
            let current = staged.get(file).unwrap_or(original);
            let changed = providers::edit(current, update)?;
            staged.insert(file, changed);
        }
        plans.push(serde_json::json!({"name":group.name,"jobs":jobs,"checked_files":staged.keys().collect::<Vec<_>>()}));
    }
    let report = serde_json::json!({"schema":1,"groups":plans,"warnings":warnings,"dependencies":deps.len()});
    serde_json::to_writer_pretty(io::stdout().lock(), &report).map_err(|_| "output failed")?;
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
