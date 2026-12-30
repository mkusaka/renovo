"""Exercise the read-only GitHub transport on a trusted main push."""
import json
import os
import re
import subprocess
import sys


def identity(value, *, control=False):
    if not re.fullmatch("[1-9][0-9]{0,19}", value):
        raise ValueError()
    number = int(value)
    # Negative controls must remain representable by the Rust reader.
    if number + int(control) >= 1 << 64:
        raise ValueError()
    return number


def check(binary, env):
    # Consume the inherited credential even if event validation or a pipe
    # write fails. Never create a temporary credential file for retries.
    token = env.pop("SCM_READ_TOKEN")
    if (not re.fullmatch(r"[A-Za-z0-9._~+/=-]{1,4096}", token)
            or env["GITHUB_EVENT_NAME"] != "push" or env["GITHUB_REF"] != "refs/heads/main"
            or env["GITHUB_REPOSITORY"] != "mkusaka/renovo"
            or not re.fullmatch("(?:[a-f0-9]{40}|[a-f0-9]{64})", env["GITHUB_SHA"])
            or not env["GITHUB_SHA"].strip("0")):
        raise ValueError()
    group = {"name": "read-only", "updates": [{"dep": {
        "manager": "npm", "datasource": "npm", "name": "sample",
        "file": "package.json", "current": "1.0.0"}, "next": "1.0.1"}]}
    approval = dict(repository=env["GITHUB_REPOSITORY"],
                    owner_id=identity(env["GITHUB_REPOSITORY_OWNER_ID"], control=True),
                    repository_id=identity(env["GITHUB_REPOSITORY_ID"], control=True),
                    bot_id=identity(env["GITHUB_ACTOR_ID"]), base="main",
                    base_sha=env["GITHUB_SHA"], desired=[group], records=[],
                    complete=True, bearer=token)
    # The reader must observe the probe as absent. A matching PR, even
    # a foreign one, populates number and expected_head and fails the run.
    probe = dict(number=(1 << 64) - 1, group=group,
                 branch="renovo/read-only/" + approval["base_sha"], head=approval["base_sha"])
    for request, action in (({**approval, "complete": False}, "hold_incomplete"),
                            (approval, "create"),
                            ({**approval, "records": [probe]}, "hold_incomplete")):
        result = subprocess.run([binary, "github-scm"], env={}, check=True, timeout=120,
                                input=json.dumps(request).encode(), capture_output=True)
        expected = dict(group="read-only", number=None, expected_head=None, action=action)
        if result.stderr or json.loads(result.stdout) != [expected]:
            raise ValueError()

    # Exercise the same repository and same read-only credential. Change
    # exactly one approval field per control. A transport error or a
    # partial decision on stdout must not count as a successful denial.
    tip = approval["base_sha"]
    wrong_tip = ("a" if tip[0] != "a" else "b") + tip[1:]
    for name, value in (("repository_id", approval["repository_id"] + 1),
                        ("owner_id", approval["owner_id"] + 1), ("base_sha", wrong_tip)):
        data = json.dumps({**approval, name: value}).encode()
        result = subprocess.run([binary, "github-scm"], env={}, input=data, timeout=120, capture_output=True)
        if (result.returncode != 1 or result.stdout
                or result.stderr != b"renovo: GitHub snapshot is stale or incomplete\n"):
            raise ValueError()


if __name__ == "__main__":
    try:
        check(sys.argv[1], os.environ)
    except KeyError:
        sys.exit("Missing GitHub event metadata")
    except subprocess.CalledProcessError:
        sys.exit("Remote snapshot did not match or could not be read")
    except Exception:
        sys.exit("GitHub observation failed or main moved")
    print("Verified the remote main snapshot and missing-ledger hold")
