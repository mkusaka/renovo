#!/usr/bin/python3 -I
"""Rehearse GitHub publication and lost responses with a trusted local Linux build.

The mount namespace contains a synthetic curl and an ephemeral Git repository.
The driver requires a private network namespace and uses no real tokens.
Run only with an independently reviewed executable.
"""
import argparse
from collections import Counter
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys


REPO = "example/fixture"
STATE = Path("/tmp/exchange")
CURL = Path("/usr/bin/curl")
OPTIONS = [
    "--disable", "--silent", "--globoff", "--proto", "=https", "--max-redirs", "0",
    "--connect-timeout", "5", "--max-time", "20", "--config", "-",
    "--header", "Accept: application/vnd.github+json",
    "--header", "Content-Type: application/json", "--write-out", "%{http_code}",
]


def require(ok):
    if not ok:
        raise ValueError("publication rehearsal mismatch")


def valid_actor(value):
    return type(value) is int and 0 < value < 1 << 64


def verify_json(data, expected):
    # Python equality treats true as 1. Neither coercion nor last-key wins
    # can establish the type of an actor, draft flag or permissions field.
    def unique(pairs):
        mapping = dict(pairs)
        require(len(mapping) == len(pairs))
        return mapping

    actual = json.loads(data, object_pairs_hook=unique)
    require(json.dumps(actual, sort_keys=True, allow_nan=False) == json.dumps(expected, sort_keys=True))


def transport():
    """Validate one scripted HTTP exchange and exit. Retain no header or body log."""
    state = json.loads(STATE.read_bytes())
    # Record every attempt before checking even the working directory and
    # environment. Failed transports share a CLI diagnostic with preflight.
    state["calls"].append([os.getppid(), os.getpid()])
    STATE.write_text(json.dumps(state))
    require(os.getcwd() == "/" and set(os.environ) <= {"LC_CTYPE"})
    require(state["pending"])
    path, body, reply = state["pending"].pop(0)
    require(sys.argv[1:] == [*OPTIONS, f"https://api.github.com/repos/{REPO}{path}"])
    lines = sys.stdin.read().splitlines()
    role = state["role"]
    require(role in ("draft", "stage", "status"))
    require(lines.pop(0) == f'header = "Authorization: Bearer synthetic-{role}"')
    if body is not None:
        require((role == "draft" and path == "/pulls")
                or (role == "stage" and path in ("/git/trees", "/git/commits", "/git/refs")))
        require(len(lines) == 1 and lines[0].startswith("data-binary = "))
        verify_json(json.loads(lines[0].removeprefix("data-binary = ")), body)
        state["posts"].append(path)
    else:
        require(not lines)
    STATE.write_text(json.dumps(state))
    if reply is None:
        # The write was accepted but curl never received the response.
        require(body is not None)
        raise SystemExit(28)
    print(json.dumps(reply), end="201" if body is not None else "200")


def confirmed_creates(stage, draft, head_get, base_get, pull, listing):
    """Replay the two lost writes with acknowledgments and fresh observations."""
    ref_path, ref_body, lost_ref = stage[-1]
    pr_path, pr_body, lost_pr = draft[-1]
    require(ref_path == "/git/refs" and lost_ref is None)
    require(pr_path == "/pulls" and lost_pr is None)
    require(ref_body == {"ref": head_get[2]["ref"], "sha": head_get[2]["object"]["sha"]})
    require(pull["head"]["ref"] == pr_body["head"] and pull["base"]["ref"] == pr_body["base"])
    require(pull["head"]["sha"] == ref_body["sha"] and pull["base"]["sha"] == base_get[2]["object"]["sha"])
    require(pull["draft"] is True and pr_body["draft"] is True and pr_body["maintainer_can_modify"] is False)
    require(valid_actor(pull["id"]) and valid_actor(pull["number"]) and valid_actor(pull["user"]["id"]))
    require(listing == [(listing[0][0], None, [pull]), (listing[0][0] + "&page=2", None, [])])
    confirmed_stage = [*stage[:-1], (ref_path, ref_body, head_get[2]), head_get, base_get]
    confirmed_draft = [*draft[:-1], (pr_path, pr_body, dict(pull, merged=False)), head_get, base_get, *listing]
    return confirmed_stage, confirmed_draft


def stale_retries(recovered, moved_head, moved_base):
    """Stop on the first mismatching ref during a read-only stage retry."""
    require(len(recovered) == 6 and all(body is None for _, body, _ in recovered))
    for index, moved in ((3, moved_base), (4, moved_head), (5, moved_base)):
        original = recovered[index]
        require(original[:2] == moved[:2] and moved[1] is None)
        require(original[2]["ref"] == moved[2]["ref"]
                and original[2]["object"]["sha"] != moved[2]["object"]["sha"])
        yield [*recovered[:index], moved]


def client_for(role, steps, switch):
    """Only the original unacknowledged writes can use the prior build."""
    if not steps or steps[-1][2] is not None:
        return "/renovo"
    require((role, steps[-1][0]) in (("stage", "/git/refs"), ("draft", "/pulls")))
    require(steps[-1][1] is not None)
    return "/previous" if switch else "/renovo"


PAIR_SHA256 = "15e1d7e38bbff1c221f0f0312a52c2db54937ea1c46097197982ca304fecaa9d"


def paired_fixture(raw):
    require(len(raw) <= 16384 and hashlib.sha256(raw).hexdigest() == PAIR_SHA256)
    fixture = json.loads(raw)
    original, changed = fixture["request"]["files"], fixture["expected"]
    require(set(original) == set(changed) == {"package.json", "package-lock.json"})
    require(all(original[path] != changed[path] for path in original))
    return fixture


def exercise(object_format, *, switch=False, paired=None):
    require(CURL.read_bytes() == Path(__file__).read_bytes())
    repo = Path("/tmp/repo")
    repo.mkdir()
    env = {"PATH": "/usr/bin", "HOME": "/tmp", "GIT_CONFIG_NOSYSTEM": "1",
           "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_TERMINAL_PROMPT": "0"}

    def run(*args, data=None):
        return subprocess.run(args, env=env, cwd=repo, input=json.dumps(data).encode(),
                              capture_output=True, timeout=20, check=True).stdout

    def git(*args):
        return run("git", *args).decode().strip()

    if paired is None:
        original = {"package.json": '{"dependencies":{"tool":"1.2.3"}}\n'}
        changed = {"package.json": original["package.json"].replace("1.2.3", "1.2.4")}
    else:
        original, changed = paired["request"]["files"], paired["expected"]
    for path, body in original.items():
        (repo / path).write_text(body)
    git("init", "--template=", "-q", "-b", "main", "--object-format=" + object_format)
    git("add", *sorted(original))
    git("-c", "user.name=Fixture", "-c", "user.email=test@example.invalid",
        "commit", "-qm", "Initial manifest")
    base = git("rev-parse", "HEAD")
    require(len(base) == {"sha1": 40, "sha256": 64}[object_format])
    root = git("rev-parse", "HEAD^{tree}")
    if paired is None:
        snapshot = dict(revision=base, files=original, config="{}",
                        releases={"npm:tool": ["1.2.4"]})
        local = json.loads(run("/renovo", "branch", "npm:tool", base, data=snapshot))
    else:
        request = dict(paired["request"], revision=base)
        verify_json(run("/renovo", "verify-npm-update", "weekly", base, data=request), changed)
        local = json.loads(run("/renovo", "branch-npm-update", "weekly", base, data=request))
    commit = local["commit"]
    tree = git("rev-parse", commit + "^{tree}")
    head = f"renovo/{base}/{tree}"
    require(local == dict(created=True, branch=head, commit=commit))
    require(git("diff-tree", "--no-commit-id", "--name-only", "-r", base, commit).splitlines() == sorted(changed))
    for path, body in changed.items():
        require(run("git", "show", commit + ":" + path) == body.encode())
    require(json.loads(run("/renovo", "stage-check", base, tree, commit)) ==
            dict(files=len(changed), revision=base, tree=tree, commit=commit))
    remote = "a" * len(base)
    require(remote != commit)
    clients, transports, posts = set(), set(), Counter()

    identity = dict(full_name=REPO, id=7, owner=dict(id=3), archived=False, disabled=False)
    observed = ("", None, identity)
    previous_writers = []

    def exchange(role, steps, expected=None, *, stale=False, mismatch=None, bot_id=4, pin=None):
        writer = client_for(role, steps, switch)
        if writer == "/previous":
            require(expected is None and mismatch is None)
            previous_writers.append(role)
        preflight = role != "stage" and not valid_actor(bot_id)
        guarded = [] if preflight else [observed]
        for entry in steps:
            if entry[1] is not None:
                guarded.append(observed)
            guarded.append(entry)
        if expected is not None:
            guarded.append(observed)
        if mismatch is not None:
            index, wrong = mismatch
            require(guarded[index] == observed)
            guarded = guarded[:index] + [("", None, wrong)]
            expected = None
            stale = True
        steps = guarded
        approval = dict(repository=REPO, repository_id=7, owner_id=3, base="main", revision=base, tree=tree,
                        commit=commit if role == "stage" else remote, bearer="synthetic-" + role)
        if role != "stage" and bot_id is not None:
            approval["bot_id"] = bot_id
        if pin is not None:
            approval["expected_pull"] = pin
        STATE.write_text(json.dumps(dict(role=role, pending=steps, posts=[], calls=[])))
        with subprocess.Popen([writer, "github-" + role], cwd=repo, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as client:
            try:
                out, err = client.communicate(json.dumps(approval).encode(), timeout=20)
            except subprocess.TimeoutExpired:
                client.kill()
                client.communicate()
                raise
            require(client.pid not in clients)
            clients.add(client.pid)
            if expected is None:
                message = b"remote state differs from approval" if stale else b"GitHub publication failed"
                require(client.returncode == 1 and not out and err == b"renovo: " + message + b"\n")
            else:
                require(client.returncode == 0 and not err)
                verify_json(out, expected)
        result = json.loads(STATE.read_bytes())
        require(not result["pending"] and len(result["calls"]) == len(steps))
        require(result["posts"] == [path for path, body, _ in steps if body is not None])
        for parent, child in result["calls"]:
            require(parent == client.pid and child not in transports)
            transports.add(child)
        posts.update(result["posts"])

    def ref(name, sha):
        return {"ref": "refs/heads/" + name, "object": {"type": "commit", "sha": sha}}

    base_get = ("/git/ref/heads/main", None, ref("main", base))
    head_get = ("/git/ref/heads/" + head, None, ref(head, remote))
    matching = "/git/matching-refs/heads/" + head
    meta = ("/git/commits/" + remote, None,
            dict(sha=remote, tree=dict(sha=tree), parents=[dict(sha=base)]))
    title = "Update dependency manifests"
    entries = [dict(path=path, mode="100644", type="blob", content=changed[path])
               for path in sorted(changed)]
    lost_stage = [
        base_get, (matching, None, []),
        ("/git/commits/" + base, None, dict(sha=base, tree=dict(sha=root))),
        ("/git/trees", dict(base_tree=root, tree=entries), dict(sha=tree)),
        ("/git/commits", dict(message=title, tree=tree, parents=[base]), dict(sha=remote)),
        meta, base_get, ("/git/refs", dict(ref="refs/heads/" + head, sha=remote), None),
    ]
    exchange("stage", lost_stage)
    recovered_stage = [
        base_get, (matching, None, [ref(head, remote)]), meta, base_get, head_get, base_get,
    ]
    exchange("stage", recovered_stage, dict(commit=remote, branch=head, created=False))
    listing = f"/pulls?state=all&head=example:{head}&per_page=2"
    terminal = (listing + "&page=2", None, [])

    def seen(*rows):
        return [(listing, None, list(rows)), terminal]

    empty = [meta, *seen(), head_get, base_get, *seen()]
    status = dict(head=remote, base=base, pull_request=None)
    exchange("status", empty, status)
    draft = dict(title=title, head=head, base="main", draft=True, maintainer_can_modify=False)
    lost_draft = [*empty, ("/pulls", draft, None)]
    exchange("draft", lost_draft)
    pr = dict(id=101, number=7, user=dict(id=4, login="fixture[bot]", type="Bot"), state="open", draft=True,
              closed_at=None, merged_at=None,
              base=dict(ref="main", sha=base, user=dict(id=3), repo=identity),
              head=dict(ref=head, sha=remote, user=dict(id=3), repo=identity))
    found = [meta, *seen(pr), head_get, base_get, *seen(pr)]
    status["pull_request"] = dict(number=7, draft=True)
    exchange("status", found, status)
    pin = dict(id=pr["id"], number=pr["number"])
    exchange("draft", found, dict(number=7, created=False), pin=pin)
    exchange("status", found, status, pin=pin)
    one_creation = Counter(["/git/trees", "/git/commits", "/git/refs", "/pulls"])
    require(posts == one_creation)
    recovery = dict(clients=len(clients), requests=len(transports), posts=dict(posts))
    if switch:
        recovery["previous_writers"] = previous_writers
    posts.clear()

    # Independent baseline. A writer that always fails after a successful
    # POST must not pass merely because lost-response recovery works.
    stage_ok, draft_ok = confirmed_creates(lost_stage, lost_draft, head_get, base_get, pr, seen(pr))
    exchange("stage", stage_ok, dict(commit=remote, branch=head, created=True))
    exchange("draft", draft_ok, dict(number=pr["number"], created=True))
    require(posts == one_creation)
    acknowledged = dict(clients=len(clients) - recovery["clients"],
                        requests=len(transports) - recovery["requests"], posts=dict(posts))
    posts.clear()
    completed_clients, completed_requests = len(clients), len(transports)
    # A controller with an independent receipt must never replace a lost PR.
    for mode in ("draft", "status"):
        exchange(mode, [meta, *seen()], stale=True, pin=pin)
        exchange(mode, [meta, *seen(dict(pr, id=102))], stale=True, pin=pin)
        exchange(mode, [meta, *seen(dict(pr, number=8))], stale=True, pin=pin)
    require(not posts)

    # All malformed actor IDs must be rejected before the first GET.
    for mode in ("draft", "status"):
        for actor in (None, 0, -1, True, "4", 1 << 64):
            exchange(mode, [], bot_id=actor)

    # A changed target can still point to the approved base commit.
    changed_target = dict(pr, base=dict(pr["base"], ref="other"))
    for mode in ("draft", "status"):
        exchange(mode, [meta, (listing, None, [changed_target])], stale=True)
    require(not posts)

    # A reviewer can change draft state while the writer recovers a lost response.
    ready = seen(dict(pr, draft=False))
    exchange("draft", [meta, *ready], stale=True)
    exchange("status", [meta, *ready, head_get, base_get, *ready],
             dict(status, pull_request=dict(number=7, draft=False)))
    # Contradictory terminal metadata, a different author or a changing list
    # must never cause a fresh write or establish recovery.
    for mode in ("draft", "status"):
        for wrong in (dict(pr, id=0), dict(pr, user=dict(id=5)), dict(pr, closed_at="present"),
                      dict(pr, merged_at="present"), dict(pr, merged=True), dict(pr, merged_by={"id": 4})):
            exchange(mode, [meta, (listing, None, [wrong])], stale=True)
        # Deleted actors and display-only profiles cannot prove identity.
        for user in (None, {"login": "fixture[bot]", "type": "Bot"}):
            exchange(mode, [meta, (listing, None, [dict(pr, user=user)])])
        for missing in ("id", "closed_at", "merged_at"):
            incomplete = {key: value for key, value in pr.items() if key != missing}
            exchange(mode, [meta, (listing, None, [incomplete])])
        exchange(mode, [meta, (listing, None, [dict(pr, merged=None)])])
        for side in ("base", "head"):
            wrong_owner = {**pr, side: dict(pr[side], user=pr["user"])}
            exchange(mode, [meta, (listing, None, [wrong_owner])], stale=True)
        exchange(mode, [*empty[:-2], *seen(pr)], stale=True)
        exchange(mode, [*found[:-2], *seen(dict(pr, id=102))], stale=True)
        exchange(mode, [*found[:-2], *seen(dict(pr, number=8))], stale=True)
        exchange(mode, [*found[:-1], (terminal[0], None, [pr])], stale=True)
    require(not posts)

    # Refuse a recycled repository name, ownership changes before the
    # draft POST, and a final identity mismatch after otherwise valid reads.
    exchange("status", found, status, mismatch=(0, dict(identity, id=8)))
    exchange("draft", [*empty, ("/pulls", draft, pr)], mismatch=(
        1 + len(empty), dict(identity, owner=dict(id=8))))
    exchange("status", found, status, mismatch=(1 + len(found), dict(identity, id=8)))
    require(not posts)

    for flag in ("archived", "disabled"):
        exchange("draft", [*empty, ("/pulls", draft, pr)], mismatch=(
            1 + len(empty), dict(identity, **{flag: True})))
    require(not posts)

    # Independent controls. Identical SHAs on other refs and non-commit objects
    # must be rejected before writing, even with otherwise valid PR metadata.
    wrong_base = (base_get[0], None, ref("unrelated", base))
    wrong_type = ref("main", base)
    wrong_type["object"]["type"] = "tree"
    exchange("stage", [wrong_base], stale=True)
    exchange("stage", [(base_get[0], None, wrong_type)], stale=True)
    exchange("status", [*found[:3], (head_get[0], None, ref("unrelated", remote))], stale=True)
    exchange("draft", [*empty[:4], (base_get[0], None, wrong_type)], stale=True)
    require(not posts)

    # A successful POST can race a branch move. Neither the writer nor the
    # independent read-only retry may report an approved draft in this state.
    moved = (head_get[0], None, ref(head, "b" * len(base)))
    moved_base = (base_get[0], None, ref("main", remote))
    for retry in stale_retries(recovered_stage, moved, moved_base):
        exchange("stage", retry, stale=True)
    require(not posts)
    exchange("draft", [*empty, ("/pulls", draft, pr), moved], stale=True)
    exchange("status", [*found[:3], moved], stale=True)
    # A matching creation response still needs an independent list after the
    # postcondition ref checks. A missing PR is an uncertain write, never a retry.
    exchange("draft", [*empty, ("/pulls", draft, pr), head_get, base_get, *seen()], stale=True)
    # Matching names and branch tips cannot substitute for a numeric bot ID.
    # Either observation may reveal the mismatch after the one allowed POST.
    impostor = dict(pr, user=dict(pr["user"], id=5))
    exchange("draft", [*empty, ("/pulls", draft, impostor)], stale=True)
    exchange("draft", [*empty, ("/pulls", draft, pr), head_get, base_get,
                       (listing, None, [impostor])], stale=True)
    # A replacement object with the same local number must also hold.
    exchange("draft", [*empty, ("/pulls", draft, pr), head_get, base_get,
                       *seen(dict(pr, id=102))], stale=True)
    # An approved author cannot substitute for the owner of the source
    # repository. A PR may close between a valid creation and its relist.
    wrong_owner = dict(pr, head=dict(pr["head"], user=pr["user"]))
    exchange("draft", [*empty, ("/pulls", draft, wrong_owner)], stale=True)
    exchange("draft", [*empty, ("/pulls", draft, dict(pr, merged=False)), head_get, base_get,
                       (listing, None, [dict(pr, closed_at="present")])], stale=True)
    exchange("draft", [*empty, ("/pulls", draft, dict(pr, merged_by=None)), head_get, base_get,
                       (listing, None, [dict(pr, merged_by={"id": 4})])], stale=True)
    require(posts == Counter({"/pulls": 8}))
    require(previous_writers == (["stage", "draft"] if switch else []))
    require(clients.isdisjoint(transports))
    require(git("rev-parse", "HEAD") == base)
    require(all((repo / path).read_text() == body for path, body in original.items()))
    if paired is not None:
        recovery["paired_artifact"] = dict(files=2, fixture_sha256=PAIR_SHA256)
    require(not git("status", "--porcelain"))
    print(json.dumps(dict(simulated=True, object_format=object_format, **recovery,
                          lost_responses=2, recovered=True, acknowledged=acknowledged, held=dict(
                              clients=len(clients) - completed_clients,
                              requests=len(transports) - completed_requests, posts=dict(posts)))))


def checked_summary(raw, object_format, *, switch=False, paired=False):
    """Only publish fixed counts for the reviewed synthetic transcript."""
    require(0 < len(raw) <= 4096 and object_format in ("sha1", "sha256"))
    writes = {key: 1 for key in ("/git/trees", "/git/commits", "/git/refs", "/pulls")}
    expected = dict(simulated=True, object_format=object_format, clients=7, requests=66,
                    posts=writes, lost_responses=2, recovered=True,
                    acknowledged=dict(clients=2, requests=30, posts=writes.copy()),
                    held=dict(clients=79, requests=364, posts={"/pulls": 8}))
    if switch:
        expected["previous_writers"] = ["stage", "draft"]
    if paired:
        expected["paired_artifact"] = dict(files=2, fixture_sha256=PAIR_SHA256)
    verify_json(raw, expected)
    return expected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--previous", type=Path,
                        help="use a distinct reviewed build for the two lost responses")
    parser.add_argument("--object-format", choices=("sha1", "sha256"), default="sha1")
    parser.add_argument("--paired-npm", action="store_true", help="rehearse the fixed reviewed paired npm graph")
    args = parser.parse_args()
    if sys.platform != "linux" or os.getuid() == 0:
        parser.error("run as an unprivileged Linux user")
    # Isolated Python omits the script directory. Only the outer driver
    # needs the helper, which is intentionally absent in the child mount.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import rehearsal_namespace

    switch = args.previous is not None
    child = [args.object_format, "--switch"] if switch else [args.object_format]
    if args.paired_npm:
        fixture = (Path(__file__).resolve().parents[1] / "tests/support/npm_graph.json").read_bytes()
        paired_fixture(fixture)
        child += ["--paired-npm", base64.b64encode(fixture).decode("ascii")]
    raw = rehearsal_namespace.run(args.binary, Path(__file__), ("curl",), child, previous=args.previous)
    print(json.dumps(checked_summary(raw, args.object_format, switch=switch, paired=args.paired_npm)))


if __name__ == "__main__":
    try:
        if Path(__file__) == CURL:
            transport()
        elif Path(__file__) == Path("/exercise.py") and sys.argv[1:2] == ["--child"]:
            require(sys.argv[2] in ("sha1", "sha256"))
            tail = sys.argv[3:]
            switch = tail[:1] == ["--switch"]
            if switch:
                tail = tail[1:]
            require(not tail or (len(tail) == 2 and tail[0] == "--paired-npm" and len(tail[1]) <= 21848))
            paired = paired_fixture(base64.b64decode(tail[1], validate=True)) if tail else None
            exercise(sys.argv[2], switch=switch, paired=paired)
        else:
            main()
    except (OSError, ValueError, KeyError, IndexError, TypeError, RecursionError, subprocess.SubprocessError):
        raise SystemExit("Simulated publication failed") from None
