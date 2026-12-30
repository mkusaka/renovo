"""Run targeted scheduler mutations against production unit tests in one build."""

import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MUTATIONS = {
    "miscount_pending": ("self.queue.len()", "self.queue.len() + 1"),
    "reserve_on_enqueue": ("self.queue.push_back", "self.available.fetch_sub(bytes.get(), Ordering::AcqRel); self.queue.push_back"),
    "admit_oversized": ("bytes.get() > self.capacity", "bytes.get() > self.capacity.saturating_add(1)"),
    "dispatch_last": ("self.queue.pop_front()?", "self.queue.pop_back()?"),
    "reserve_full_capacity": ("reserved: bytes.get()", "reserved: self.capacity"),
    "cancel_all": ("!cancel(job)", "!cancel(job) && false"),
    "reject_exact_capacity": ("bytes.get() > self.capacity", "bytes.get() >= self.capacity"),
    "prefer_newest": ("queue.push_back", "queue.push_front"),
    "reverse_cancellation": ("!cancel(job)", "cancel(job)"),
    "refuse_last_byte": ("get() > self.available()", "get() >= self.available()"),
    "truncate_debit": ("fetch_sub(bytes.get(),", "fetch_sub(bytes.get() & 0x7fff_ffff_ffff_ffff,"),
    "truncate_refund": ("fetch_add(self.reserved,", "fetch_add(self.reserved & 0x7fff_ffff_ffff_ffff,"),
    "truncate_request": ("front()?.1.get() >", "front()?.1.get() as u32 as u64 >"),
    "cancel_prefix_only": ("self.queue.retain(|(job, _)| !cancel(job));",
                           "while self.queue.front().is_some_and(|(job, _)| cancel(job)) { self.queue.pop_front(); }"),
    "repeat_cancel_predicate": ("!cancel(job)", "!cancel(job) && !cancel(job)"),
    "rotate_survivors": ("self.queue.retain(|(job, _)| !cancel(job));",
                         "self.queue.retain(|(job, _)| !cancel(job)); if self.queue.len() > 1 { self.queue.rotate_left(1); }"),
    "charge_one_byte": ("fetch_sub(bytes.get(),", "fetch_sub(1,"),
    "lose_release": ("fetch_add(self.reserved,", "fetch_add(self.reserved.saturating_sub(1),"),
}


def variants(source, mutations):
    cases = {"baseline": source}
    for name, (before, after) in mutations.items():
        if source.count(before) != 1:
            raise SystemExit(f"Update the source anchor for {name}")
        cases[name] = source.replace(before, after)
    return cases


def evidence(output, name, suite):
    """Require one complete libtest result for the requested variant."""
    starts = re.findall(r"^running (\d+) tests?$", output, re.M)
    summaries = re.findall(
        r"^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; 0 ignored; 0 measured; ",
        output, re.M)
    prefix = re.escape(f"{name}::{suite}::")
    tests = re.findall(rf"^test {prefix}(\S+) \.\.\. (ok|FAILED)$", output, re.M)
    names = {key for key, _ in tests}
    failed = sum(status == "FAILED" for _, status in tests)
    expected = ("FAILED" if failed else "ok", str(len(tests) - failed), str(failed))
    if (not names or len(tests) != len(names) or starts != [str(len(tests))]
            or summaries != [expected]):
        raise SystemExit(f"Missing test evidence for {name}")
    return names, failed


def evaluate(work, executable, cases, suite):
    survivors = []
    baseline = None
    for name in cases:
        result = subprocess.run(
            [executable, "--color=never", "--format=pretty", "--test-threads=1", f"{name}::{suite}::"],
            cwd=work, capture_output=True, text=True, timeout=60, check=False,
        )
        tests, failed = evidence(result.stdout, name, suite)
        if name == "baseline":
            baseline = tests
            if result.returncode != 0 or failed:
                raise SystemExit("Baseline failed")
            print("Baseline passed")
        elif tests != baseline:
            raise SystemExit(f"Test inventory changed for {name}")
        elif result.returncode == 101 and failed:
            print(f"Killed {name}")
        elif result.returncode == 0:
            survivors.append(name)
        else:
            raise SystemExit(f"Unexpected test execution error for {name}")
    if survivors:
        raise SystemExit("Survived: " + ", ".join(survivors))
    print(f"Killed all {len(cases) - 1} targeted mutants")


# Each transition is legal in a single-threaded trace. Only a refund
# inside the checked window distinguishes its balance from the baseline.
_DEBIT = """after_check();
        let (job, bytes) = self.queue.pop_front()?;
        self.available.fetch_sub(bytes.get(), Ordering::AcqRel);"""
WINDOW_MUTATIONS = {
    "overwrite_refunds": (_DEBIT,
        """let before = self.available();
        after_check();
        let (job, bytes) = self.queue.pop_front()?;
        self.available.store(before - bytes.get(), Ordering::Release);"""),
    "debit_before_window": (_DEBIT,
        """let (job, bytes) = self.queue.pop_front()?;
        self.available.fetch_sub(bytes.get(), Ordering::AcqRel);
        after_check();"""),
}


SUPERVISOR_MUTATIONS = {
    "refuse_equal": ("left.checked_sub(amount)", "left.checked_sub(amount).filter(|&n| n != 0)"),
    "wrap_overdraw": ("left.checked_sub(amount)", "Some(left.wrapping_sub(amount))"),
    "saturate_overdraw": ("left.checked_sub(amount)", "Some(left.saturating_sub(amount))"),
    "narrow_request": ("let amount = capacity.get();", "let amount = u64::from(capacity.get() as u32);"),
    "narrow_pool": ("AtomicU64::new(capacity_mib.get())",
                    "AtomicU64::new(capacity_mib.get() as u32 as u64)"),
    "partial_return": ("fetch_add(self.amount,", "fetch_add(self.amount - 1,"),
    "excess_return": ("fetch_add(self.amount,", "fetch_add(self.amount.wrapping_add(1),"),
    "overwrite_return": ("fetch_add(self.amount,", "store(self.amount,"),
}


def supervisor_cases():
    source = (ROOT / "src/dispatch.rs").read_text(encoding="utf-8")
    start, stop = "pub struct SupervisorBudget {", "    pub fn generate_with_stats("
    if source.count(start) != 1 or source.count(stop) != 1:
        raise SystemExit("Review the supervisor extraction boundary")
    block = source[source.index(start):source.index(stop)]
    code = "\n".join(line for line in block.splitlines() if not line.lstrip().startswith("///"))
    production = variants(code + "\n}\n", SUPERVISOR_MUTATIONS)
    replay = (ROOT / "verification/supervisor_replay.rs").read_text(encoding="utf-8")
    return {name: "mod tests {\n" + body + replay + "\n}\n" for name, body in production.items()}


def campaign(cases):
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        modules = []
        for name, code in cases.items():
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
        evaluate(work, "./campaign", cases, "tests")


def dispatch_bound_cases():
    source = (ROOT / "src/budget.rs").read_text().partition("#[cfg(test)]")[0]
    tests = (ROOT / "verification/dispatch_bound.rs").read_text()
    faults = {name: MUTATIONS[name] for name in
              ("dispatch_last", "prefer_newest", "rotate_survivors", "cancel_all")}
    faults["bypass_expensive_head"] = (
        "if self.queue.front()?.1.get() > self.available() {",
        """if self.queue.front()?.1.get() > self.available() {
            if self.queue.back()?.1.get() <= self.available() {
                self.queue.rotate_right(1);
                return self.dispatch();
            }""")
    return {name: code + "\nmod tests { use super::*;\n" + tests + "}\n"
            for name, code in variants(source, faults).items()}


def run():
    source = (ROOT / "src/budget.rs").read_text(encoding="utf-8")
    campaign(variants(source, MUTATIONS))
    production = source.partition("#[cfg(test)]")[0]
    tests = (ROOT / "verification/refund_window.rs").read_text(encoding="utf-8")
    window = variants(production, WINDOW_MUTATIONS)
    campaign({name: code + "\nmod tests { use super::*;\n" + tests + "}\n"
              for name, code in window.items()})
    campaign(supervisor_cases())
    campaign(dispatch_bound_cases())


if __name__ == "__main__":
    run()
