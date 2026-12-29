//! Offline checksum oracle for a two-reference CodeQL transition.
//! No workflow bytes or diagnostics from the provider leave this process.
#![forbid(unsafe_code)]
use renovo::providers::digest::{Approval, apply_annotated};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::process::ExitCode;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    workflow: String,
    source_sha256: [u8; 32],
    current: String,
    next: String,
    old_label: String,
    new_label: String,
}

fn checksum(example: Example) -> Result<String, String> {
    let file = ".github/workflows/workflow-lint.yml";
    let mut workflow = example.workflow;
    let mut source_sha256 = example.source_sha256;
    for action in ["github/codeql-action/init", "github/codeql-action/analyze"] {
        let approval = Approval {
            file,
            source_sha256,
            action,
            current: &example.current,
            next: &example.next,
            occurrences: 1,
        };
        workflow = apply_annotated(
            file,
            &workflow,
            &approval,
            &example.old_label,
            &example.new_label,
        )?;
        source_sha256 = Sha256::digest(&workflow).into();
    }
    Ok(format!("{:x}", Sha256::digest(&workflow)))
}

fn main() -> ExitCode {
    const LIMIT: u64 = 1 << 20;
    let mut data = Vec::new();
    if io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .is_ok()
        && data.len() as u64 <= LIMIT
        && let Ok(example) = serde_json::from_slice(&data)
        && let Ok(result) = checksum(example)
    {
        println!("{result}");
        return ExitCode::SUCCESS;
    }
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Example {
        let current = "a".repeat(40);
        let workflow = format!(
            "jobs:\n  scan:\n    steps:\n      - uses: github/codeql-action/init@{current} # v1.0.0\n      - uses: github/codeql-action/analyze@{current} # v1.0.0\n"
        );
        Example {
            source_sha256: Sha256::digest(&workflow).into(),
            workflow,
            current,
            next: "b".repeat(40),
            old_label: "v1.0.0".into(),
            new_label: "v1.0.1".into(),
        }
    }

    #[test]
    fn both_targets_or_no_checksum() {
        let input = fixture();
        let expected = input
            .workflow
            .replace(&input.current, &input.next)
            .replace(&input.old_label, &input.new_label);
        assert_eq!(
            checksum(input).unwrap(),
            format!("{:x}", Sha256::digest(expected))
        );
        let mut stale = fixture();
        stale.workflow.push(' ');
        assert!(checksum(stale).is_err());
        let mut missing = fixture();
        missing.workflow = missing.workflow.replace("action/analyze", "action/other");
        missing.source_sha256 = Sha256::digest(&missing.workflow).into();
        assert!(checksum(missing).is_err());
    }
}
