"""Exercise the read-only GitHub transport on a trusted main push."""
import json
import os
import re
import subprocess
import sys


def check(binary, env):
    if (env["GITHUB_EVENT_NAME"] != "push" or env["GITHUB_REF"] != "refs/heads/main"
            or env["GITHUB_REPOSITORY"] != "mkusaka/renovo"
            or not re.fullmatch("(?:[a-f0-9]{40}|[a-f0-9]{64})", env["GITHUB_SHA"])):
        raise ValueError()
    group = {"name": "read-only", "updates": [{"dep": {
        "manager": "npm", "datasource": "npm", "name": "sample",
        "file": "package.json", "current": "1.0.0"}, "next": "1.0.1"}]}
    approval = dict(repository=env["GITHUB_REPOSITORY"],
                    owner_id=int(env["GITHUB_REPOSITORY_OWNER_ID"]),
                    repository_id=int(env["GITHUB_REPOSITORY_ID"]),
                    bot_id=int(env["GITHUB_ACTOR_ID"]), base="main",
                    base_sha=env["GITHUB_SHA"], desired=[group], records=[],
                    complete=False, bearer=env.pop("SCM_READ_TOKEN"))
    # No writer is invoked for either decision.
    for complete, action in ((False, "hold_incomplete"), (True, "create")):
        approval["complete"] = complete
        result = subprocess.run([binary, "github-scm"], env={}, check=True, timeout=120,
                                input=json.dumps(approval).encode(), capture_output=True)
        if json.loads(result.stdout) != [{"group": "read-only", "number": None,
                                         "expected_head": None, "action": action}]:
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
    print("Verified the remote main snapshot and both read-only planning decisions")
