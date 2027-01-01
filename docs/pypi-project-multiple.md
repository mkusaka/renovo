# Two ordinary PyPI pins in the same Python manifest

A release with a yanked file, or one that has just landed, can delay
one dependency while another is ready. The useful question is which
lines change, what is left untouched and whether the next scan finds
any more ready changes. The [single-pin comparison](pypi-project.md)
cannot establish those properties for shared manifests.

The [source driver](../scripts/pypi_project_source.py) has an optional
`--multiple` mode. It runs the pinned extractors on the entire file. In
the order of the extracted dependencies it runs the real lookup against
the two archived project responses, invokes `doAutoReplace` for each
ready update using the extracted index and compares the written file
with the buffer after each edit. A fresh extraction and lookup covers
**both** dependencies even when one or neither changed.

These are the inputs, not an assertion about upstream branch grouping:

| Profile | First declaration | Second declaration | Minimum age |
| --- | --- | --- | --- |
| Age | numpy 1.5.0 | azure-cli-monitor 0.1.4 | 3 days |
| Reverse, no final newline | azure-cli-monitor 0.1.4 | numpy 1.5.0 | 3 days |
| Latest mixed | azure-cli-monitor 0.1.5 | numpy 1.5.0 | unset |
| Current mixed | numpy 1.5.0 | azure-cli-monitor 0.1.6 | unset |
| No-ready control | numpy 1.5.1 | azure-cli-monitor 0.1.5 | 3 days |

Each profile is expressed as exact `==` pins in `requirements.txt`,
`[project].dependencies` and `[packages]`. All use the same group name
and `separateMajorMinor: false`, with the clock fixed at 2018-05-23
00:00 UTC. As in the single-pin input, azure-cli-monitor 0.1.6 has a
yanked file in the archived fixture. Both mixed controls also mark the
first file of 0.1.7 as yanked synthetically.

Initial lookups consume the full archived bodies and fresh ones the
compact projection after comparing both with the upstream schema.
The multi-pin receipt references the single-pin fixture by SHA-256
only after every project projection and raw datasource result matches.
It records the current, ready and pending results from each new lookup.
No network, package installation, project code, solver, lock operation,
Git write, branch or publication is involved.

## Pinned source observations

Source commit `05b027e09368a37dad105e50342fbcee3368e6ff0d7f0c655fe9fbe2ffb1ff98`,
Node 24.22.3, upstream `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

* 2027-01-01T06:39:32Z to 2027-01-01T06:39:40Z: the original 15 files
  produced the same [single-pin bytes](../fixtures/pypi-project.reference.json)
  across 30 in-memory adapter requests, SHA-256
  `fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f`.
* 2027-01-01T06:39:40Z to 2027-01-01T06:39:48Z: 15 [two-pin files](../fixtures/pypi-project-multiple.reference.json),
  60 adapter requests, 12 changed files and 21 literal edits. SHA-256
  `f55d2253410627029e8933b1b00c39f4742750ce1f1047db0d826d6e5398ad07`.

Both pins changed in nine files. Reversing the lines reversed the
observed edit order without adding a final newline. In the three latest
mixed cases the first pin (azure-cli-monitor 0.1.5) stayed put while
NumPy advanced from 1.5.0 to 1.5.1. In the three current mixed cases
azure-cli-monitor advanced from the already deprecated 0.1.6 to 0.1.7.
The no-ready controls had no edited bytes.

The fresh scans included 9 pending updates. No ready update remained.
This records the source lookups and edits, not the display of a pending
check on a particular platform.

```sh
python3 -B scripts/pypi_project_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/pypi-project.reference.json
python3 -B scripts/pypi_project_source.py --multiple \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/pypi-project-multiple.reference.json
```

## Ordinary local plan and patch

Use the same [project JSON input](pypi-project.md#ordinary-offline-input)
as for one pin. For two pins provide both project bodies under their own
`pypi:<name>` keys, each with its own query and observation time. For
example, replay the reversed, multiline project dependencies:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from pypi_project_native import MULTIPLE, pair_request
from pypi_project_source import single_receipt
single = single_receipt()
cases = json.loads(MULTIPLE.read_bytes())["cases"]
case = next(c for c in cases if c["label"] == "reverse:pep621")
print(json.dumps(pair_request(single, case, bodies=single["projects"])))
PY
```

This path covers one ordinary manifest, one Python manager and one or
two distinct direct declarations, with the whole manifest accounted
for. The manager's default age buffer is applied only after matching the
physical entries, extracted dependencies and supplied projects. Each
current version controls its own eligibility for deprecated updates.
The ordinary package rules can still independently keep a sibling fixed.

The comparison checks the ready set by package, not an incidental order
of updates in a CLI job. For each two-edit result it also starts from the
source's first intermediate buffer, requires only the remaining sibling
and compares that second patch with the final file.

```sh
python3 -B scripts/pypi_project_native.py --include-multiple \
  --reference-root "$REFERENCE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS_RENOVO"
```

Native verification is pending.
