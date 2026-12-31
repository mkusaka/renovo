"""Run the offline public snapshot checks against one trusted Renovo build."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


def stages(binary, helper, corpus, npm_corpus, reference):
    cli = ("--binary", binary)
    for name in ("public_corpus", "public_grouping", "public_custom", "public_history",
                 "public_history_npm", "public_docker_history", "public_cargo_locks",
                 "public_ruby_lock", "public_npm_locks", "public_bun_graph",
                 "public_yarn_graph", "homebrew_replay"):
        extra = ("--reference", reference) if name == "public_ruby_lock" else ()
        yield name, name, (corpus, *cli, *extra)
    yield "go_sums", "public_go_sums", (corpus, *cli, "--reference", reference)
    yield "actions", "public_actions_history", (corpus, *cli, "--helper", helper)
    yield "shadow", "public_shadow", (*cli, "--public", corpus)
    yield "best_practices", "best_practices_oracle", (reference, "--public", corpus, *cli)
    yield "custom_manager", "public_manager_oracle", (reference, corpus, *cli)
    yield "yarn_pins", "public_yarn_pins", (corpus, "--root", reference, *cli)
    yield "pnpm_pins", "public_yarn_pins", (corpus, "--root", reference, *cli, "--pnpm")
    yield "lifecycle", "public_lifecycle", cli
    yield "cargo_graph", "cargo_graph_oracle", (corpus, *cli, "--root", reference, "--check-versioning")
    yield "npm_graph", "public_npm_graph", (npm_corpus, *cli, "--branches", "--peer-history", "--reference", reference)
    oracle = (npm_corpus, *cli, "--root", reference)
    yield "npm_both", "public_npm_oracle", oracle
    yield "npm_installed", "public_npm_oracle", (*oracle, "--locked-only")
    for fmt in ("sha1", "sha256"):
        yield "branches_" + fmt, "public_branches", (corpus, *cli, "--object-format", fmt)
    yield "performance", "public_performance", (
        corpus, *cli, "--runs", "5", "--max-rss-kib", "65536", "--max-median-ms", "2000",
        "--max-total-kib", "196608")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


STAGE_SECONDS = 600
WAIT_INTERVAL = 0.2


class ReplayInterrupted(Exception):
    """The replay received a termination request."""


def check_interrupted(interrupted):
    if interrupted is not None and interrupted():
        raise ReplayInterrupted()


def wait_stage(child, argv, interrupted):
    if interrupted is None:
        return child.wait(timeout=STAGE_SECONDS)
    deadline = time.monotonic() + STAGE_SECONDS
    while True:
        check_interrupted(interrupted)
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise subprocess.TimeoutExpired(argv, STAGE_SECONDS)
        try:
            status = child.wait(timeout=min(WAIT_INTERVAL, remaining))
        except subprocess.TimeoutExpired:
            continue
        return status


def run_stage(argv, *, interrupted=None, **options):
    # The trusted drivers use nested commands. A direct child timeout alone
    # would leave those commands running against the next stage's scratch.
    check_interrupted(interrupted)
    with subprocess.Popen(argv, start_new_session=True, **options) as child:
        try:
            return subprocess.CompletedProcess(argv, wait_stage(child, argv, interrupted))
        except (subprocess.TimeoutExpired, KeyboardInterrupt, ReplayInterrupted):
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait()
            raise


def execute(binary, helper, corpus, npm_corpus, reference, *, approved=None, interrupted=None):
    node = shutil.which("node")
    if (not node or not all(path.is_dir() for path in (corpus, npm_corpus, reference))
            or not all(path.is_file() and os.access(path, os.X_OK) for path in (binary, helper))):
        raise ValueError("missing replay input")
    source = digest(binary), digest(helper)
    if approved is not None and source != approved:
        raise ValueError("unapproved replay executables")
    with tempfile.TemporaryDirectory() as home:
        work = Path(home)
        # Copy both executables once. A concurrent local rebuild cannot change later stages.
        cli = work / "renovo"
        action = work / "provider_action_history"
        for src, dest in ((binary, cli), (helper, action)):
            shutil.copyfile(src, dest)
            dest.chmod(0o500)
        fingerprints = (digest(cli), digest(action))
        if fingerprints != source:
            raise ValueError("replay input changed during staging")
        env = {"PATH": f"{Path(node).resolve().parent}:/usr/bin:/bin", "HOME": home, "TMPDIR": home,
               "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0"}
        results = {}
        failures = {}
        plan = tuple(stages(cli, action, corpus, npm_corpus, reference))
        if not plan or len({name for name, _, _ in plan}) != len(plan):
            raise ValueError("empty replay plan or duplicate stage")
        for label, script, args in plan:
            # Keep the outer deadline independent of nested command limits.
            argv = [sys.executable, "-B", "-E", "-s", ROOT / "scripts" / (script + ".py"), *args]
            try:
                result = run_stage(argv, cwd=ROOT, env=env, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, interrupted=interrupted)
                check_interrupted(interrupted)
                if result.returncode < 0:
                    failures[label] = {"signal": -result.returncode}
                elif result.returncode > 0:
                    failures[label] = {"exit_code": result.returncode}
            except subprocess.TimeoutExpired:
                failures[label] = {"timeout_seconds": STAGE_SECONDS}
            except (OSError, subprocess.SubprocessError):
                failures[label] = {"driver_error": True}
            status = "failed" if label in failures else "passed"
            results[label] = status
            print(label, status, file=sys.stderr, flush=True)
        if (digest(cli), digest(action)) != fingerprints:
            raise ValueError("replay executable changed")
        check_interrupted(interrupted)
        return dict(schema=1, binary_sha256=fingerprints[0], helper_sha256=fingerprints[1],
                    stages=results, failures=failures, passed=sum(v == "passed" for v in results.values()))


SUMMARY_LIMIT = 32 * 1024


def failure_summary(raw):
    """Parse only the bounded fixed replay result; never relay failed logs."""
    if len(raw) > SUMMARY_LIMIT:
        raise ValueError("oversized replay result")

    def unique(pairs):
        result = dict(pairs)
        if len(result) != len(pairs):
            raise ValueError("duplicate replay key")
        return result

    report = json.loads(raw, object_pairs_hook=unique)
    if (not isinstance(report, dict)
            or set(report) != {"schema", "binary_sha256", "helper_sha256", "stages", "failures", "passed"}
            or type(report["schema"]) is not int or report["schema"] != 1
            or not all(isinstance(report[k], str) and re.fullmatch(r"[0-9a-f]{64}", report[k])
                       for k in ("binary_sha256", "helper_sha256"))):
        raise ValueError("invalid replay result")
    names = [name for name, _, _ in stages(None, None, None, None, None)]
    observed, failures = report["stages"], report["failures"]
    if (not isinstance(observed, dict) or set(observed) != set(names)
            or any(value not in ("passed", "failed") for value in observed.values())
            or not isinstance(failures, dict) or not failures
            or set(failures) != {name for name in names if observed[name] == "failed"}
            or type(report["passed"]) is not int or report["passed"] != len(names) - len(failures)):
        raise ValueError("invalid replay stages")
    summary = []
    for index, name in enumerate(names, 1):
        if name not in failures:
            continue
        detail = failures[name]
        if not isinstance(detail, dict) or len(detail) != 1:
            raise ValueError("invalid replay failure")
        kind, value = next(iter(detail.items()))
        if kind == "driver_error" and value is True:
            label, value = "driver", 1
        elif type(value) is int and kind == "exit_code" and 1 <= value <= 255:
            label = "exit"
        elif type(value) is int and kind == "signal" and 1 <= value <= 127:
            label = "signal"
        elif type(value) is int and kind == "timeout_seconds" and value == STAGE_SECONDS:
            label = "timeout"
        else:
            raise ValueError("invalid replay failure code")
        summary.append(f"{index} {name} {label} {value}")
    return summary


def main():
    # Used only by the trusted Reference wrapper on a failing stage.
    # Validate the complete result before emitting any reconstructed field.
    if sys.argv[1:] == ["--failure-summary"]:
        try:
            lines = failure_summary(sys.stdin.buffer.read(SUMMARY_LIMIT + 1))
        except (OSError, ValueError, TypeError):
            return 2
        print("\n".join(lines))
        return 0
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("binary", "actions-helper", "corpus", "npm-corpus", "renovate-root"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--binary-sha256", help="approved digest of the Renovo executable")
    parser.add_argument("--actions-helper-sha256", help="approved digest of the Actions helper")
    args = parser.parse_args()
    terminated = False

    def request_termination(_signum, _frame):
        # Do not unwind from inside Popen before the child is tracked.
        nonlocal terminated
        terminated = True

    previous = signal.signal(signal.SIGTERM, request_termination)
    try:
        approved = args.binary_sha256, args.actions_helper_sha256
        if approved == (None, None):
            approved = None
        elif None in approved:
            raise ValueError("incomplete executable approval")
        report = execute(*(path.resolve(strict=True) for path in (
            args.binary, args.actions_helper, args.corpus, args.npm_corpus, args.renovate_root)),
            approved=approved, interrupted=lambda: terminated)
        check_interrupted(lambda: terminated)
    except ReplayInterrupted:
        print("Public replay interrupted", file=sys.stderr)
        return 128 + signal.SIGTERM
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError):
        print("Replay inputs or executable verification failed", file=sys.stderr)
        return 2
    finally:
        signal.signal(signal.SIGTERM, previous)
    print(json.dumps(report, sort_keys=True))
    return int(not report["stages"] or report["passed"] != len(report["stages"]))


if __name__ == "__main__":
    raise SystemExit(main())
