"""Measure the read-only npm v3 preview on a deterministic synthetic graph."""
import argparse
import base64
import json
import sys
import statistics
import tempfile

from benchmark import invoke


def snapshot(nodes):
    if not 2 <= nodes <= 16384:
        raise ValueError("node count out of bounds")
    root = dict(name="demo", version="1.0.0", devDependencies={"alpha": "^1.0.0"})
    records = {"": root}
    integrity = "sha512-" + base64.b64encode(bytes([42]) * 64).decode()

    def package(name):
        return dict(version="1.0.1", resolved=f"https://registry.npmjs.org/{name}/-/{name}-1.0.1.tgz",
                    integrity=integrity, dev=True)

    first = records["node_modules/alpha"] = package("alpha")
    children = first["dependencies"] = {}
    for index in range(nodes - 1):
        name = f"leaf-{index}"
        children[name] = "^1.0.0"
        records["node_modules/" + name] = package(name)
    lock = dict(name="demo", version="1.0.0", lockfileVersion=3, requires=True, packages=records)
    return json.dumps(dict(schema=1, manifest=json.dumps(root), lock=json.dumps(lock))).encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--baseline")
    parser.add_argument("--nodes", type=int, default=4096)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if sys.platform != "linux" or not 1 <= args.runs <= 25:
        parser.error("Linux and 1 to 25 repeated runs are required")
    data = snapshot(args.nodes)
    result = {"bytes": len(data), "nodes": args.nodes}
    sides = [("candidate", args.binary)]
    if args.baseline:
        sides.insert(0, ("baseline", args.baseline))
    samples = {key: [] for key, _ in sides}
    digest = None
    with tempfile.TemporaryFile() as stream:
        stream.write(data)
        stream.flush()
        for turn in range(args.runs + 1):
            for key, binary in sides:
                metrics, actual = invoke(binary, stream, command="preview-npm-dev-pins")
                if digest is None:
                    digest = actual
                elif digest != actual:
                    raise ValueError("preview bytes changed")
                samples[key].append(metrics)
            sides.reverse()
    for key, rows in samples.items():
        first, repeated = rows[0], rows[1:]
        result[key] = dict(first=first, repeated=repeated, report_sha256=digest,
                           repeated_peak_child_rss_kib=max(m["child_max_rss_kib"] for m in repeated),
                           repeated_median_wall_ns=statistics.median(m["wall_ns"] for m in repeated),
                           repeated_median_cpu_ms=statistics.median(m["child_cpu_seconds"] * 1000
                                                                   for m in repeated))
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError):
        sys.exit("npm pin preview benchmark failed")
