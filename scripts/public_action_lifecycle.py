"""Use historical public GitHub Actions check evidence in offline lifecycle comparisons."""
from copy import deepcopy
import hashlib

from compare import load, require
from public_lifecycle import FIXTURES, SHAPE, check

DIGEST = "b06799e618099efcc857aa453a31169f8084c8e87e8e59faf3b7b410af56ea82"
REQUIRED = {(15368, name) for name in ("ci", "codeql-actions", "ghalint", "jactionlint", "pinact", "zizmor")}
REQUIRED.add((85455, "Workers Builds: ghactivity"))


TAGS = {
    "trending-pr374": ("actions/checkout", "v3", "v4"),
    "trending-pr379": ("actions/setup-go", "v4", "v5"),
}


def evidence(key, case):
    raw = (FIXTURES / "public-action-lifecycle.json").read_bytes()
    require(hashlib.sha256(raw).hexdigest() == DIGEST)
    data = load(raw)[key]
    pull, runs = data["pull"], data["runs"]
    parents = load((FIXTURES / "public-refs.json").read_bytes())["parents"]
    repo = "trending" if key in TAGS else "ghactivity"
    require(data["repository"] == "mkusaka/" + repo and data["merge"] == case["merge"])
    require(key == f"{repo}-pr{pull['number']}" and pull["base"]["sha"] == parents[data["merge"]])
    require(pull["base"]["repo"] == pull["head"]["repo"] and pull["head"]["ref"].startswith("renovate/"))
    require({k: pull[k] for k in SHAPE} == SHAPE and data["reviews"] == [])
    if key in TAGS:
        require(pull["id"] > 0 and pull["base"]["repo"]["id"] == 231072455)
        name, _, target = TAGS[key]
        require(pull["head"]["ref"] == f"renovate/{name.replace('/', '-')}-{target[1:]}.x")
        require(runs == dict(total_count=0, check_runs=[]))
        return data
    rows = runs["check_runs"]
    require(len(rows) == runs["total_count"] == len(REQUIRED) == len({row["id"] for row in rows}))
    require({(row["app"]["id"], row["name"]) for row in rows} == REQUIRED)
    require(all(row["head_sha"] == pull["head"]["sha"] and row["status"] == "completed"
                and row["conclusion"] == "success" for row in rows))
    return data


def projection(data, updates):
    # The ledger, check requirements and supervisor approval are synthetic.
    pull = data["pull"]
    request = load((FIXTURES / "github-lifecycle.json").read_bytes())
    scope = dict(repository_id=pull["base"]["repo"]["id"], number=pull["number"],
                 base=pull["base"]["ref"], base_sha=pull["base"]["sha"], head=pull["head"]["sha"],
                 branch="renovo/actions", group=dict(name="actions", updates=updates))
    request.update(expected=scope, bot_id=pull["user"]["id"])
    request["approval"]["scope"] = deepcopy(scope)
    observed = dict(scope=deepcopy(scope), before=deepcopy(pull), after=deepcopy(pull),
                    runs=deepcopy(data["runs"]), review_pages=[data["reviews"]], complete=True)
    request["observed"] = observed
    return request


def tag_controls(key, case, change):
    require(change == TAGS[key] and case["path"] == ".github/workflows/daily.yml")
    name, current, target = change
    data = evidence(key, case)
    update = dict(dep=dict(manager="github-actions", datasource="github-tags",
                           file=case["path"], name=name, current=current), next=target)
    request = projection(data, [update])
    observed = request["observed"]
    yield deepcopy(request), "hold_changed"
    for phase in ("before", "after"):
        observed[phase]["head"]["ref"] = request["expected"]["branch"]
    yield deepcopy(request), "hold_pull_request"
    for phase in ("before", "after"):
        observed[phase].update(state="open", merged=False, mergeable=True, mergeable_state="clean")
    yield deepcopy(request), "hold_checks"
    # Even a synthetic approval on this head cannot replace missing runs.
    review = dict(id=1, user=dict(id=request["required_reviewers"][0], type="User"),
                  commit_id=request["expected"]["head"], state="APPROVED")
    observed["review_pages"] = [[review], []]
    yield deepcopy(request), "hold_checks"
    yield dict(deepcopy(request), approval=None), "hold_approval"
    observed["complete"] = False
    yield request, "hold_incomplete"


def controls(data, path, current, target):
    updates = [dict(dep=dict(manager="github-actions", datasource="github-tags", file=path,
                             name="github/codeql-action/" + step, current=current), next=target)
               for step in ("init", "analyze")]
    request = projection(data, updates)
    request["required_checks"] = [dict(app_id=app, name=name) for app, name in sorted(REQUIRED)]
    scope = request["expected"]
    observed = request["observed"]
    yield deepcopy(request), "hold_changed"
    for phase in ("before", "after"):
        observed[phase]["head"]["ref"] = scope["branch"]
    yield deepcopy(request), "hold_pull_request"
    for phase in ("before", "after"):
        observed[phase].update(state="open", merged=False, mergeable=True, mergeable_state="clean")
    yield deepcopy(request), "hold_reviews"

    # A synthetic approval isolates the check gate. No reviewer identity
    # is taken from the public responses.
    review = dict(id=1, user=dict(id=request["required_reviewers"][0], type="User"),
                  commit_id=scope["head"], state="APPROVED")
    observed["review_pages"] = [[review], []]
    yield deepcopy(request), "checks_passed"
    for field, value in (("app", dict(id=99)), ("conclusion", "failure"), ("head_sha", scope["base_sha"])):
        changed = deepcopy(request)
        changed["observed"]["runs"]["check_runs"][0][field] = value
        yield changed, "hold_checks"
    missing = deepcopy(request)
    missing["observed"]["runs"]["check_runs"].pop()
    missing["observed"]["runs"]["total_count"] -= 1
    yield missing, "hold_checks"
    stale = deepcopy(request)
    other = next(c * 40 for c in "abc" if c * 40 not in (current, target))
    for update in stale["approval"]["scope"]["group"]["updates"]:
        update["next"] = other
    yield stale, "hold_approval"
    observed["complete"] = False
    yield request, "hold_incomplete"


def replay(binary, key, case, current, target):
    data = evidence(key, case)
    count = 0
    for snapshot, status in controls(data, case["path"], current, target):
        check(binary, snapshot, status)
        count += 1
    return count
