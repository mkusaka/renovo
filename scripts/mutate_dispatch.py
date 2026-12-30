"""Mutate dispatch preflight and output accounting in an isolated copy of the locked Cargo package."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from mutate_budget import evaluate, variants

ROOT = Path(__file__).resolve().parents[1]
# Each generated variant is a module in an independent integration crate.
# Include production-private helpers once so their visibility stays unchanged.
DRIVER = (
    "#![forbid(unsafe_code)]",
    '#[path = "../src/budget.rs"] pub mod budget;',
    '#[path = "../src/unique_json.rs"] #[allow(dead_code)] mod unique_json;',
    "pub use renovo::{Group, git, isolation, sandbox, workspace};",
)
MUTATIONS = {
    "accept_malformed_frame": ("worker_input_bytes(manifest, previous).map_err(|_| INVALID)?",
                               "worker_input_bytes(manifest, previous).unwrap_or_default()"),
    "ignore_previous_input": ("worker_input_bytes(manifest, previous)", "worker_input_bytes(manifest, None)"),
    "forget_prior_inputs": ("input_left.checked_sub(bytes)", "BATCH_INPUT_BYTES.checked_sub(bytes)"),
    "reject_exact_input": ("input_left.checked_sub(bytes)", "input_left.checked_sub(bytes).filter(|&n| n > 0)"),
    "skip_authorization": ("authorize(&signal)?;", "drop(authorize);"),
    "discard_denial": ("authorize(&signal)?;", "let _ = authorize(&signal);"),
    "erase_denial": ("authorize(&signal)?;", "authorize(&signal).map_err(|_| FAILED)?;"),
    "ignore_artifact_path": ("artifact.path != lock", "false"),
    "reject_final_byte": ("artifact.content.len() > remaining", "artifact.content.len() >= remaining"),
    "forget_prior_outputs": ("remaining -= artifact.content.len()", "remaining = BATCH_OUTPUT_BYTES"),
    "duplicate_stall": ("stats.budget_stalls += 1", "stats.budget_stalls += 2"),
    "ignore_stall": ("stats.budget_stalls += 1", "stats.budget_stalls += 0"),
    "count_empty_queue": ("if queue.pending() > 0 {", "if true {"),
    "double_count_accepted": ("stats.accepted_jobs += 1", "stats.accepted_jobs += 2"),
    "accept_unknown_schema": ("req.schema != 1", "false"),
    "allow_zero_workers": ("1..=16", "0..=16"),
    "allow_extra_worker": ("1..=16", "1..=17"),
    "reject_max_workers": ("1..=16", "1..=15"),
    "allow_empty_group": ("group.updates.is_empty()", "false"),
    "bypass_path_policy": ("!crate::git::valid_path(file)", "false"),
    "allow_wrong_manifest": ("file.rsplit('/').next() != Some(name)", "false"),
    "ignore_second_manifest": ("job.updates.iter().any(|u| u.dep.file != *file)", "false"),
    "reject_last_job": ("partitions.len() > 128", "partitions.len() >= 128"),
    "allow_extra_job": ("partitions.len() > 128", "partitions.len() > 129"),
    "undercharge_job": ("                memory,\n", "                NonZeroU64::MIN,\n"),
}


def run():
    source = (ROOT / "src/dispatch.rs").read_text(encoding="utf-8")
    production, marker, _ = source.partition("#[cfg(test)]")
    if not marker:
        raise SystemExit("Missing dispatch test boundary")
    tests = (ROOT / "verification/dispatch_preflight.rs").read_text(encoding="utf-8")
    cases = variants(production, MUTATIONS)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        (work / "Cargo.toml").write_text(manifest, encoding="utf-8")
        shutil.copyfile(ROOT / "Cargo.lock", work / "Cargo.lock")
        shutil.copytree(ROOT / "src", work / "src", ignore=shutil.ignore_patterns("main.rs"))
        test_dir = work / "tests"
        modules = test_dir / "variants"
        modules.mkdir(parents=True)
        driver = list(DRIVER)
        for name, code in cases.items():
            (modules / f"{name}.rs").write_text(code + tests, encoding="utf-8")
            driver.append(f'#[path = "variants/{name}.rs"] #[allow(dead_code, unused_variables)] mod {name};')
        (test_dir / "dispatch_mutations.rs").write_text("\n".join(driver), encoding="utf-8")
        env = os.environ.copy()
        env.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
        env.setdefault("RUSTFLAGS", "-C link-arg=-fuse-ld=mold")
        result = subprocess.run(
            ["cargo", "test", "--quiet", "--locked", "--offline", "--test", "dispatch_mutations",
             "--no-run", "--message-format=json-render-diagnostics"],
            cwd=work, env=env, stdout=subprocess.PIPE, text=True, check=True, timeout=600,
        )
        executables = []
        for line in result.stdout.splitlines():
            event = json.loads(line)
            if event.get("target", {}).get("name") == "dispatch_mutations" and event.get("executable"):
                executables.append(event["executable"])
        if len(executables) != 1:
            raise SystemExit("Expected one compiled dispatch campaign")
        evaluate(work, executables[0], cases, "preflight")


if __name__ == "__main__":
    run()
