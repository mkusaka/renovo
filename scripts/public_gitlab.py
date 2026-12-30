"""Replay selected public GitLab API example fields against a synthetic ledger."""
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess

from compare import load, require, unique

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
PUBLIC_SHA256 = "f4cb1097379a3b7455131d5bb271a4783627dd96fcf5057d33f42f8ca17cbe32"


def cases():
    # GitLab's documented MR is unrelated to Renovo. No repository name,
    # namespace, bot ownership or target-tip capture is inferred from it.
    data = (FIXTURES / "public-gitlab.json").read_bytes()
    require(hashlib.sha256(data).hexdigest() == PUBLIC_SHA256)
    row = load(data)
    sample = load((FIXTURES / "gitlab-replay.json").read_bytes())
    base = row["diff_refs"]["start_sha"]
    sample.update(repository_id=row["project_id"], bot_id=row["author"]["id"],
                  base=row["target_branch"], base_sha=base, pages=[[row]])
    scope = sample["gitlab_base"]
    scope["project_metadata"]["id"] = row["project_id"]
    scope["branch"] = dict(name=sample["base"], commit=dict(id=base))
    record, = sample["records"]
    record.update(head=row["sha"], number=row["iid"])
    yield deepcopy(sample), "hold_foreign"

    # Align the branch only in the synthetic counterfactuals below.
    row["source_branch"] = record["branch"]
    yield deepcopy(sample), "unchanged"
    for field, value, decision in (
        ("author", {"id": sample["bot_id"] + 1}, "hold_foreign"),
        ("source_project_id", sample["repository_id"] + 1, "hold_foreign"),
        ("diff_refs", dict(row["diff_refs"], start_sha="c" * 40), "hold_incomplete"),
        ("diff_refs", dict(row["diff_refs"], head_sha="d" * 40), "hold_incomplete"),
    ):
        yield dict(sample, pages=[[dict(row, **{field: value})]]), decision
    yield dict(sample, records=[dict(record, head="f" * 40)]), "hold_manual"
    yield dict(sample, pages=[[]]), "hold_incomplete"
    yield dict(sample, pages=[[row], [dict(row)]]), None
    yield dict(sample, pages=[[dict(row, closed_at="present")]]), None
    yield dict(sample, pages=[[dict(row, detailed_merge_status="commits_status")]]), "hold_incomplete"
    yield dict(sample, pages=[[dict(row, rebase_in_progress=True)]]), "hold_incomplete"
    yield dict(sample, pages=[[dict(row, closed_by={"id": 6})]]), None
    yield from recovery_cases(sample)


def recovery_cases(sample):
    """Independent synthetic observations of the same GitLab project-local IID."""
    row, = sample["pages"][0]
    record, = sample["records"]
    require(record["number"] == row["iid"] != row["id"] and record["branch"] == row["source_branch"])
    # An orphaned managed branch or a mismatched ledger cannot prove absence.
    unbound = dict(group="weekly", number=None, expected_head=None)
    yield dict(sample, records=[]), dict(unbound, action="hold_incomplete")
    yield dict(sample, records=[dict(record, number=row["id"])]), dict(unbound, action="hold_incomplete")
    absent = dict(sample, records=[], pages=[[]])
    yield dict(absent, complete=False), "hold_incomplete"
    yield absent, "create"

    retired = dict(sample, desired=[])
    yield dict(retired, complete=False), "hold_incomplete"
    yield dict(retired, pages=[[dict(row, source_project_id=row["project_id"] + 1)]]), "hold_foreign"
    changed = dict(row, sha="d" * 40, diff_refs=dict(row["diff_refs"], head_sha="d" * 40))
    yield dict(retired, pages=[[changed]]), "hold_manual"
    yield dict(retired, pages=[[dict(row, target_branch="release")]]), None
    yield dict(retired, pages=[[dict(row, state="merged")]]), None

    # Keep the original MR and vary a second page independently. A foreign
    # branch can coexist, but its diff may show that this batch is stale.
    other = dict(row, id=row["id"] + 1, iid=row["iid"] + 1, source_branch="another-topic",
                 author={"id": sample["bot_id"] + 1})
    for extra, expected in (
        (dict(other, source_branch=row["source_branch"]), None),
        (dict(other, id=row["id"]), None),
        (dict(other, diff_refs=dict(row["diff_refs"], start_sha="c" * 40)), "hold_incomplete"),
        (other, "close"),
    ):
        yield dict(retired, pages=[[row], [extra], []]), expected


def replay(binary):
    count = 0
    for snapshot, action in cases():
        result = subprocess.run([binary, "scm"], env={}, timeout=10, capture_output=True,
                                input=json.dumps(snapshot).encode())
        if action is None:
            require(result.returncode == 1 and result.stdout == b""
                    and result.stderr == b"renovo: invalid SCM snapshot\n")
        else:
            require(result.returncode == 0 and result.stderr == b"")
            row = next((row for page in snapshot["pages"] for row in page), {})
            expected = action if isinstance(action, dict) else dict(
                group="weekly", number=row.get("iid"), expected_head=row.get("sha"), action=action)
            require(json.loads(result.stdout, object_pairs_hook=unique) == [expected])
        count += 1
    return count


def status_cases():
    sample = load((FIXTURES / "public-gitlab-status.json").read_bytes())
    require("bearer" not in sample["scope"])
    existing = dict(offline=True, observation=dict(head="c" * 40, base="a" * 40,
                                                   merge_request=dict(iid=42, draft=True)))
    stale = b"renovo: GitLab remote state differs from approval\n"
    invalid = b"renovo: invalid GitLab status replay\n"
    yield sample, existing
    observed = deepcopy(sample)
    del observed["scope"]["expectation"]
    yield observed, existing
    absent = deepcopy(sample)
    absent["scope"]["expectation"] = {"mode": "absent"}
    yield deepcopy(absent), stale
    for index in (1, 6):
        absent["responses"][index]["body"] = []
    yield absent, dict(offline=True, observation=dict(head="c" * 40, base="a" * 40, merge_request=None))
    missing = deepcopy(absent)
    missing["scope"]["expectation"] = sample["scope"]["expectation"]
    yield missing, stale
    for key, replacement in (("id", 122), ("iid", 43), ("author_id", 7), ("draft", False)):
        case = deepcopy(sample)
        case["scope"]["expectation"][key] = replacement
        yield case, stale
    for key, replacement in (("target_branch", "other"), ("source_project_id", 8),
                             ("author", {"id": 7}), ("draft", False)):
        case = deepcopy(observed)
        case["responses"][6]["body"][0][key] = replacement
        yield case, stale
    for index in (2, 7):
        case = deepcopy(sample)
        case["responses"][index]["body"] = [{}]
        yield case, stale
    case = deepcopy(sample)
    case["responses"][6]["path"] += "&target_branch=release%2Fmain"
    yield case, invalid
    case = deepcopy(sample)
    case["responses"].pop()
    yield case, invalid
    case = deepcopy(sample)
    case["scope"]["expectation"] = None
    yield case, invalid
    # Identical stale MR summaries on both reads still fail.
    for key, value in (("detailed_merge_status", "preparing"), ("merge_commit_sha", "f" * 40)):
        case = deepcopy(sample)
        for index in (1, 6):
            case["responses"][index]["body"][0][key] = value
        yield case, stale
    for index in (3, 4, 8, 9):
        case = deepcopy(absent)
        case["responses"][index]["body"] = {"message": "404 Branch Not Found"}
        yield case, b"renovo: GitLab inspection failed\n"


def replay_status(binary):
    count = 0
    for case, expected in status_cases():
        result = subprocess.run([binary, "gitlab-status-replay"], env={}, timeout=10, capture_output=True,
                                input=json.dumps(case).encode())
        if isinstance(expected, bytes):
            require(result.returncode == 1 and result.stdout == b"" and result.stderr == expected)
        else:
            require(result.returncode == 0 and result.stderr == b"")
            actual = load(result.stdout)
            require(actual == expected and actual["offline"] is True)
            mr = actual["observation"]["merge_request"]
            if mr is not None:
                require(mr["draft"] is True and type(mr["iid"]) is int)
        count += 1
    return count
