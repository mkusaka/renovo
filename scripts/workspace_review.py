"""Recheck one reviewed npm workspace group against a fresh trusted plan."""

import re

from compare import load, normalize, require, updates


def current(plan, request, *, base, config, releases, now, published):
    """The controller owns the clock, policy, release data, base and offline plan callback.

    False or an exception means hold. Never ask a resolver to supply these
    inputs. A positive result is only a policy check. The caller still needs
    the independent archive, approval and Git checks in branch-workspace.
    """
    require(re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", base) and request["revision"] == base)
    require(type(now) is int and now >= 0)
    group = request["group"]
    rows = tuple(sorted(updates(group["updates"])))
    require(1 <= len(rows) <= 256 and all(row[:2] == ("npm", "npm") for row in rows))
    paths = sorted({row[4] for row in rows})
    members = sorted(request["members"])
    require(1 <= len(members) <= 64 and len(members) == len(set(members)))
    require(set(request["files"]) == {"package.json", "package-lock.json", *members})
    snapshot = dict(files=request["files"], revision=base, config=config, releases=releases,
                    time=dict(now=now, published=published))
    report = load(plan(snapshot))
    groups, warnings = normalize(report, reference=False, require_checked_files=True)
    if warnings or groups.total() != 1 or groups[group["name"], rows] != 1:
        return False
    shared = dict(affected_groups={group["name"]: paths}, conflicts=[], blockers=["shared_resolution_disabled"])
    owner = dict(manager="npm", root=".", manifest="package.json", lockfile="package-lock.json",
                 members=members, shared_lock=shared)
    return report["workspaces"] == [owner]
