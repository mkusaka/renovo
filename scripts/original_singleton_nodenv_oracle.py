"""Fixed original singleton nodenv ordinary lifecycle compatibility."""
import argparse
import hashlib
import json
from pathlib import Path
from best_practices_oracle import PI, equal
from compare import require
from original_source_internal_checks_oracle import fixtures, app_table, actual_source, checked
from original_app_internal_checks_oracle import snapshot, expected_review
from original_source_auto_rebase_oracle import evaluate

ROOT = Path(__file__).resolve().parents[1]
DATA_SHA = "561dbadc974a8b06faaf4d486af20cb9e54a753082372dc7b6f038a8f3f0e1ec"
CAPACITY_SHA = "6dff134c1c46ffc6b9a40ee4445ca4aee5b66a122aee1e090d3fec2fbfb01cca"


def points(source, app):
    scope, = [s for s in app["scopes"] if s["project"] == PI]
    capacity = checked(ROOT / "fixtures/original-complete-tree-source/branch-capacity.reference.json", CAPACITY_SHA)
    rows = []
    for p in source["results"][PI]["branch_witness"]:
        point, = [s for s in scope["scenarios"] if s["scenario"] == p["scenario"]]
        limits, = [s["rows"] for s in capacity["projects"][PI]["cases"] if s["scenario"] == p["scenario"]]
        for b in p["branches"]:
            if len(b["members"]) != 1 or b["members"][0]["manager"] != "nodenv":
                continue
            m = b["members"][0]
            f, = [f for f in p["flattened"] if f["source_branch_name"] == b["name"] and all(f[k] == v for k, v in m.items())]
            equal((b["pending"], m["pending"], m["pending_versions"], m["dep_type"], m["file"], m["datasource"], m["name"]), (False, False, [], None, ".node-version", "node-version", "node"))
            equal((f["source_automerge"], f["source_platform_automerge"], f["source_automerge_type"]), (True, False, "pr"))
            u, = [u for u in point["unrepresented"] if u["source_branch"] == b["name"]]
            equal((u["reason"], u["member_count"]), ("runtime_tool_graph", 1))
            l, = [l for l in limits if l["source_branch"] == b["name"]]
            rows.append(dict(source_observation_sha256=point["observation_sha256"], name=b["name"],
                current=m["current_value"], current_version=m["current_version"], kind=m["type"],
                release=m["release"], target=m["value"], branch_limit=l["ordinary_branch_limit"]))
    equal(len(rows), 3)
    raw = (ROOT / "src/planner/operations/composite/original_singleton_nodenv_data.json").read_bytes()
    equal(hashlib.sha256(raw).hexdigest(), DATA_SHA)
    equal(rows, json.loads(raw))
    return scope, rows


def group(row):
    return {"name": row["name"], "updates": [{"dep": {"current": row["current"], "datasource": "node-version",
        "file": ".node-version", "manager": "nodenv", "name": "node"}, "next": row["target"]}]}


def native(binary, original, scope, rows):
    count = 0
    for point in scope["scenarios"]:
        selected = [r for r in rows if r["source_observation_sha256"] == point["observation_sha256"]]
        if not selected:
            continue
        for r in selected:
            g = group(r)
            req = snapshot(original, scope, point, [{"group": g}])
            old = evaluate(binary, req)
            equal(old["decisions"][0]["source_internal_checks"], expected_review(point, None))
            equal(old["decisions"][0]["action"], "hold_checks")
            req["source_internal_checks"]["include_original_singleton_nodenv"] = True
            req["source_group_merge_intents"] = True
            report = evaluate(binary, req)
            s = report["source_internal_checks_summary"]
            equal(s["source_nodenv"], dict(represented_groups=len(selected), represented_members=len(selected),
                local_artifact_equivalent=False, actual_runtime_verified=False))
            equal(s["represented_app_groups"], len(point["groups"]))
            equal(len(s["unrepresented_source_branches"]), len(point["unrepresented"]) - len(selected))
            item, = report["decisions"]
            equal(item["source_internal_checks"], expected_review(point, False))
            equal(item["action"], "create")
            equal(item["merge_intent"], {"status": "disabled_by_trusted_policy", "mode": "renovo_managed_pr"})
            roster = point["source_roster_order"]
            existing = [n for n in roster if n != r["name"]][:r["branch_limit"]]
            require(len(existing) == r["branch_limit"])
            req["source_branch_capacity"] = dict(base=scope["local_base"],source_observation_sha256=point["observation_sha256"],
                complete=True,ordinary_dashboard_request_absent=True,branches=[dict(source_branch=n,exists=n in existing) for n in roster])
            item, = evaluate(binary, req)["decisions"]
            equal(item["action"], "hold_quota")
            equal(item["source_branch_capacity"]["source_branch_limit"], r["branch_limit"])
            equal(item["source_branch_capacity"]["status"], "branch_limit_reached")
            count += 3
    # The old 26.x path is not the mixed-age npm engines prerelease.
    ready26, = [r for r in rows if r["target"] == "26.0.0"]
    point, = [p for p in scope["scenarios"] if p["scenario"] == "mixed_age"]
    req = snapshot(original, scope, point, [{"group": group(ready26)}])
    req["source_internal_checks"]["include_original_singleton_nodenv"] = True
    item, = evaluate(binary, req)["decisions"]
    equal(item["action"], "hold_checks")
    equal(item["source_internal_checks"], expected_review(point, None))
    return count + 1


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root", type=Path, required=True)
    p.add_argument("--source-reference", action="store_true")
    p.add_argument("--binary", type=Path)
    a = p.parse_args()
    original, _, source = fixtures(a.reference_root)
    scope, rows = points(source, app_table())
    source_cases = [dict(name=r["source_observation_sha256"] + ":" + r["name"], pending=False) for r in rows]
    print(json.dumps(dict(fixed_nodenv_records=len(rows),
        source_cases=actual_source(a.reference_root, source_cases) if a.source_reference else None,
        native_cases=native(a.binary, original, scope, rows) if a.binary else None,
        artifact_equivalent=False, actual_runtime_verified=False, external_operations=0)))


if __name__ == "__main__":
    main()
