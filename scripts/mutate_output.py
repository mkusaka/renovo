"""Run worker input and output accounting replays against focused production mutations with standalone rustc builds."""

from pathlib import Path
import subprocess
import tempfile

from mutate_budget import evaluate, variants

ROOT = Path(__file__).resolve().parents[1]
SANDBOX = ROOT / "src/sandbox"
MUTATIONS = {
    "reject_exact_batch": ("free.checked_sub(bytes)", "free.checked_sub(bytes).filter(|&n| n != 0)"),
    "accept_overflow": ("free.checked_sub(bytes)", "Some(free.saturating_sub(bytes))"),
    "undercharge": ("free.checked_sub(bytes)", "free.checked_sub(bytes.saturating_sub(1))"),
    "overcharge": ("free.checked_sub(bytes)", "free.checked_sub(bytes + 1)"),
    "debit_failed_claim": (
        "!claim(remaining, chunk.len())",
        "!claim(remaining, chunk.len()) && { remaining.store(0, Ordering::Relaxed); true }",
    ),
    "reject_exact_stream": ("chunk.len() > limit", "chunk.len() >= limit"),
    "allow_extra_byte": ("chunk.len() > limit", "chunk.len() > limit.saturating_add(1)"),
    "forget_prior_bytes": ("limit.saturating_sub(incoming.len())", "limit"),
    "retain_failed_chunk": (
        "return Err(SandboxError::InvalidArtifact);",
        "incoming.extend_from_slice(chunk); return Err(SandboxError::InvalidArtifact);",
    ),
    "clear_prior_bytes": ("incoming.extend_from_slice(chunk);", "incoming.clear(); incoming.extend_from_slice(chunk);"),
    "omit_cancellation": ("if batch.is_some()", "if false"),
    "cancel_on_control_error": ("if batch.is_some()", "if true"),
    "ignore_cancellation": ("if self.is_cancelled()", "if self.is_cancelled() && false"),
    "misreport_failure": ("Err(SandboxError::InvalidArtifact)", "Err(SandboxError::Cancelled)"),
}


def section(source, start, end):
    if source.count(start) != 1 or source.count(end) != 1 or source.index(start) >= source.index(end):
        raise SystemExit("Update the output campaign source boundaries")
    return source[source.index(start):source.index(end)]


def production():
    supervisor = (SANDBOX / "supervisor.rs").read_text(encoding="utf-8")
    signal = section(supervisor, "use std::sync::Arc;", "#[cfg(not(unix))]")
    append = section(supervisor, "    fn reserve_chunk(", "    #[cfg(test)]\n    mod output_replay;")
    counter = (SANDBOX / "supervisor/unix/output.rs").read_text(encoding="utf-8")
    return (
        "use super::SandboxError;\n" + signal
        + "mod output {\n" + counter + "\n}\nuse output::claim;\n" + append
    )


INPUT_MUTATIONS = {
    "accept_empty": ("manifest.is_empty()", "false"),
    "reject_empty_lock": ("manifest.is_empty()", "manifest.is_empty() || lock.is_empty()"),
    "ignore_manifest_limit": ("manifest.len() > MAX_BYTES", "false"),
    "ignore_lock_limit": ("lock.len() > MAX_BYTES", "false"),
    "reject_full_manifest": ("manifest.len() > MAX_BYTES", "manifest.len() >= MAX_BYTES"),
    "reject_full_lock": ("lock.len() > MAX_BYTES", "lock.len() >= MAX_BYTES"),
    "accept_manifest_nul": (r"manifest.contains('\0')", "false"),
    "accept_lock_nul": (r"lock.contains('\0')", "false"),
    "count_characters": ("manifest.len() + lock.len()", "manifest.chars().count() + lock.chars().count()"),
    "omit_lock": ("manifest.len() + lock.len()", "manifest.len()"),
    "double_manifest": ("manifest.len() + lock.len()", "manifest.len() * 2"),
    "charge_header": ("manifest.len() + lock.len()", "manifest.len() + lock.len() + 1"),
}


def input_production():
    artifact = (SANDBOX / "artifact.rs").read_text(encoding="utf-8")
    limit = section(artifact, "const MAX_BYTES:", "/// Untrusted output.")
    body = section(artifact, "pub fn worker_input_bytes(", "fn prepare(")
    return "use super::SandboxError;\n" + limit + body


ENCODED_MUTATIONS = {
    "reject_exact_size": (".checked_sub(bytes.len())", ".checked_sub(bytes.len()).filter(|n| *n > 0)"),
    "wrap_excess": (".checked_sub(bytes.len())", ".checked_sub(bytes.len()).or(Some(0))"),
    "undercharge_chunk": (".checked_sub(bytes.len())", ".checked_sub(bytes.len().saturating_sub(1))"),
    "overcharge_chunk": (".checked_sub(bytes.len())", ".checked_sub(bytes.len() + 1)"),
    "short_write": ("Ok(bytes.len())", "Ok(bytes.len().saturating_sub(1))"),
    "forget_debit": ("self.0 = self", "let _ = self"),
    "reset_on_flush": ("Ok(())", "self.0 = usize::MAX; Ok(())"),
    "consume_on_rejection": (".ok_or_else(||", ".or_else(|| { self.0 = 0; None }).ok_or_else(||"),
}


def encoded_production():
    return (ROOT / "src/lockfile/batch/encoded.rs").read_text(encoding="utf-8")


def run():
    campaign(variants(production(), MUTATIONS), SANDBOX / "supervisor/unix/output_replay.rs")
    campaign(variants(input_production(), INPUT_MUTATIONS), ROOT / "verification/worker_frame.rs")
    campaign(variants(encoded_production(), ENCODED_MUTATIONS), ROOT / "verification/encoded_frame.rs")


def campaign(cases, replay):
    sandbox = (ROOT / "src/sandbox.rs").read_text(encoding="utf-8")
    errors = section(sandbox, "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum SandboxError", "#[derive(Clone, Copy)]\npub struct Limits")
    tests = replay.read_text(encoding="utf-8")
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        driver = ["#![forbid(unsafe_code)]", errors]
        for name, source in cases.items():
            (work / f"{name}.rs").write_text(
                source + "\nmod " + replay.stem + " {\n" + tests + "\n}\n", encoding="utf-8"
            )
            driver.append(f"mod {name};")
        (work / "campaign.rs").write_text("\n".join(driver), encoding="utf-8")
        subprocess.run(
            ["rustc", "--edition=2024", "--test", "-C", "link-arg=-fuse-ld=mold",
             "campaign.rs", "-o", "campaign"],
            cwd=work, check=True, timeout=180,
        )
        evaluate(work, "./campaign", cases, replay.stem)


if __name__ == "__main__":
    run()
