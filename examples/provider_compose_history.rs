//! Offline comparison of two hash-pinned public files, without registry evidence.
#![forbid(unsafe_code)]
use renovo::providers::docker_digest::compose_history_matches;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::Path, process::ExitCode};

fn staged(root: &Path, side: &str, expected: &str) -> Option<String> {
    let path = root.join(format!("bookmark-agent-pr65-{side}/docker-compose.yml"));
    if !path.symlink_metadata().ok()?.is_file() || !path.canonicalize().ok()?.starts_with(root) {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(65537)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= 65536 && format!("{:x}", Sha256::digest(&text)) == expected).then_some(text)
}

fn compare() -> Option<bool> {
    let root = std::env::args_os().nth(1)?;
    let root = Path::new(&root).canonicalize().ok()?;
    let before = staged(
        &root,
        "before",
        "0a4d18d54768cd7a00b2ef4e3fd26439c318d7a38e4e2810fc9a19ec2f988063",
    )?;
    let after = staged(
        &root,
        "after",
        "c197c767222348718fea21095d4ea53ce7baa09ce6754528ef814235de84afec",
    )?;
    Some(compose_history_matches(&before, &after))
}

fn main() -> ExitCode {
    if compare() == Some(true) {
        println!(
            "bookmark-agent PR 65 matched one Compose image change, registry evidence unavailable"
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("Compose history mismatch");
        ExitCode::FAILURE
    }
}
