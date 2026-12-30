"""Check historical GitHub PR ownership with a simulated migration to Renovo branches."""
from copy import deepcopy
import json
import subprocess

from compare import require, unique
from public_action_lifecycle import controls, evidence

# Minimal public repository metadata also observed on the base and head
# of both PRs. The independent branch observation is a historical simulation.
REPO = dict(id=1035362841, owner=dict(id=24956031), full_name="mkusaka/ghactivity",
            archived=False, disabled=False)
BAD = b"renovo: invalid SCM snapshot\n"
IDENTITY = b"renovo: GitHub snapshot failed\n"


def cases(data, scope):
    row = deepcopy(data["pull"])
    require(data["repository"] == REPO["full_name"] and scope["repository_id"] == REPO["id"])
    for side in ("base", "head"):
        require(row[side]["repo"]["id"] == REPO["id"])
        row[side]["repo"] = deepcopy(REPO)
    target = dict(repository=data["repository"], owner_id=REPO["owner"]["id"], repository_metadata=REPO,
                  branch=dict(name=scope["base"], commit=dict(sha=scope["base_sha"])))
    record = {key: scope[key] for key in ("number", "branch", "head", "group")}
    sample = dict(platform="github", repository_id=REPO["id"], bot_id=row["user"]["id"], base=scope["base"],
                  base_sha=scope["base_sha"], github_base=target, desired=[scope["group"]], records=[record],
                  pages=[[row]], complete=True)
    yield deepcopy(sample), BAD
    row.update(state="open", merged=False)
    yield deepcopy(sample), "hold_foreign"
    row["head"]["ref"] = scope["branch"]
    yield deepcopy(sample), "unchanged"
    yield dict(sample, pages=[[dict(row, user={"id": row["user"]["id"] + 1})]]), "hold_foreign"
    for repo, action in (
        (dict(REPO, id=REPO["id"] + 1, full_name="example/other"), "hold_foreign"),
        (dict(REPO, id=REPO["id"] + 1), IDENTITY),
        (dict(REPO, owner={"id": REPO["owner"]["id"] + 1}), IDENTITY),
        (dict(REPO, archived=True), IDENTITY),
    ):
        yield dict(sample, pages=[[dict(row, head=dict(row["head"], repo=repo))]]), action
    yield dict(sample, records=[dict(record, head=data["merge"])]), "hold_manual"
    yield dict(sample, pages=[[dict(row, base=dict(row["base"], sha=data["merge"]))]]), "hold_incomplete"
    moved = dict(target, branch=dict(target["branch"], commit=dict(sha=data["merge"])))
    yield dict(sample, github_base=moved), "hold_incomplete"
    yield dict(sample, pages=[[row], [row]]), BAD


def replay(binary, key, case, current, target):
    data = evidence(key, case)
    initial, _ = next(controls(data, case["path"], current, target))
    scope = initial["expected"]
    count = 0
    for request, expected in cases(data, scope):
        result = subprocess.run([binary, "scm"], env={}, timeout=10, capture_output=True,
                                input=json.dumps(request).encode())
        if isinstance(expected, bytes):
            require(result.returncode == 1 and not result.stdout and result.stderr == expected)
        else:
            require(result.returncode == 0 and not result.stderr)
            decision = dict(group=scope["group"]["name"], number=scope["number"],
                            expected_head=scope["head"], action=expected)
            require(json.loads(result.stdout, object_pairs_hook=unique) == [decision])
        count += 1
    return count
