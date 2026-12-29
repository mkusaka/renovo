"""Run targeted scheduler mutations against production unit tests in one build."""

import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MUTATIONS = {
    "reject_exact_capacity": ("bytes.get() > self.capacity", "bytes.get() >= self.capacity"),
    "prefer_newest": ("queue.push_back", "queue.push_front"),
    "reverse_cancellation": ("!cancel(job)", "cancel(job)"),
    "refuse_last_byte": ("get() > self.available()", "get() >= self.available()"),
    "charge_one_byte": ("fetch_sub(bytes.get(),", "fetch_sub(1,"),
    "lose_release": ("fetch_add(self.reserved,", "fetch_add(self.reserved.saturating_sub(1),"),
}


def run():
    source = (ROOT / "src/budget.rs").read_text(encoding="utf-8")
    variants = {"baseline": source}
    for name, (before, after) in MUTATIONS.items():
        if source.count(before) != 1:
            raise SystemExit(f"Update the source anchor for {name}")
        variants[name] = source.replace(before, after)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        modules = []
        for name, code in variants.items():
            (work / f"{name}.rs").write_text(code, encoding="utf-8")
            modules.append(f"mod {name};")
        (work / "campaign.rs").write_text(
            "#![forbid(unsafe_code)]\n" + "\n".join(modules), encoding="utf-8"
        )
        subprocess.run(
            ["rustc", "--edition=2024", "--test", "-C", "link-arg=-fuse-ld=mold",
             "campaign.rs", "-o", "campaign"],
            cwd=work, check=True, timeout=180,
        )
        survivors = []
        for name in variants:
            result = subprocess.run(
                ["./campaign", "--test-threads=1", f"{name}::tests::"],
                cwd=work, capture_output=True, text=True, timeout=60, check=False,
            )
            if "running 0 tests" in result.stdout or "test result:" not in result.stdout:
                raise SystemExit(f"Missing test evidence for {name}")
            if name == "baseline":
                if result.returncode != 0:
                    raise SystemExit("Baseline failed")
                print("Baseline passed")
            elif result.returncode == 101 and "test result: FAILED" in result.stdout:
                print(f"Killed {name}")
            elif result.returncode == 0:
                survivors.append(name)
            else:
                raise SystemExit(f"Unexpected test execution error for {name}")
        if survivors:
            raise SystemExit("Survived: " + ", ".join(survivors))
        print(f"Killed all {len(MUTATIONS)} targeted mutants")


if __name__ == "__main__":
    run()
