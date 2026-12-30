"""Replay selected public GitLab API example fields against a synthetic ledger."""
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess

from compare import load, require, unique

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
PUBLIC_SHA256 = "126f02db6999072953f8bdc3362636ba9f8ee28fce0d73bd3f5d9155ad3b54ef"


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
            expected = dict(group="weekly", number=row.get("iid"), expected_head=row.get("sha"), action=action)
            require(json.loads(result.stdout, object_pairs_hook=unique) == [expected])
        count += 1
    return count
