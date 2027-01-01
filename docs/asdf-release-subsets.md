# asdf release data for individual tools and pairs

The [three-tool manifest](asdf-mixed-releases.md) exercises a grouped
Node.js, Terraform and Terragrunt update. A repository may have only
one or two of those tools. In that case a supplied snapshot should need
only the catalogs for the declared tools, not observations for tools
that aren't in the file.

The [source replay](../scripts/asdf_mixed_releases_source.py) starts
from the same four inputs and submits each nonempty proper subset to
the original manager. There are six selections per profile: each of
the three single tools and each of the three pairs. Together, these
are 24 manifests with 36 declarations. Filtering whole rows keeps
comments, spacing, row order and whether the file ends in a newline.

The worker reads the actual subset, requests each declared package,
applies the ready edits at the new declaration indices, then extracts
and queries again. These are new source runs; the complete-file
[observations](../fixtures/asdf-mixed-releases.reference.json) serve
only as inputs and independent expectations. The comparison checks:

* both rounds of queries and the actual returned release data;
* resolved package identity, versioning, publication time and selection;
* every intermediate on-disk buffer, not just the final text;
* remaining ready and pending updates after all edits.

Input data is still the pinned Node test index and synthetic GitHub
release pages. Each request and local write uses the fixed source's
offline harness. The source uses a temporary `.tool-versions` file.
There is no live registry, asdf or project execution, installation,
branch mutation or publication. No coverage of other plugins, aliases,
fallback versions, duplicate owners or multiple files is implied.

```sh
python3 -B scripts/asdf_mixed_releases_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/asdf-mixed-releases.reference.json
python3 -B scripts/asdf_mixed_releases_source.py --subsets \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/asdf-release-subsets.reference.json
```

## Pinned source results

Driver `67aad48e527772edfc48c00347a363eb10bb57a05eb01d589d5e92aeae00cbd5`,
using the same original commit and Node binary as the full run.
On 2027-01-01 at 04:50:18–04:50:30 UTC, the first command reproduced
the four original records byte for byte. The
[subset record](../fixtures/asdf-release-subsets.reference.json)
was captured at 04:50:30–04:50:38 UTC. SHA-256:
`83ed4b07e8e55a144ee42317a9cb475ee4551e4e9969a2e92d0e379809026605`.

There were 12 single-tool and 12 two-tool manifests. Both orders of
each pair occurred. Each of the three tools produced 24 observed
lookups, counting first and fresh together. All 36 file edits and all
fresh lookups matched the corresponding tools in the full record.

| Profile | Node.js | Terraform | Terragrunt |
| --- | --- | --- | --- |
| Stable | 14.17.6 | 1.3.5 | 0.43.4 |
| Mixed | 16.9.0 | 1.3.4 | 0.43.4 |
| Allow unstable | 16.9.0 | 1.3.5 | 0.43.4 |
| Age | 14.17.6 | 1.3.4 | 0.43.3 |

No fresh lookup had a ready update. Terragrunt 0.43.4 was still pending
in the three age cases that declared it. No source record was replaced
by an inferred outcome.

## Ordinary supplied input

Use the existing `plan` and `patch GROUP` commands. For a `.tool-versions`
file containing only plain numeric triples from the three supported
plugins, supply the observations for the tools actually present:

| Declaration | Input |
| --- | --- |
| `nodejs` | `node_index` |
| `terraform` | `github_release_pages["github-releases:hashicorp/terraform"]` |
| `terragrunt` | `github_release_pages["github-releases:gruntwork-io/terragrunt"]` |

Omit unused fields rather than sending an empty page map. Once a
supplied observation matches a declaration in this file, every declared
pin must have a matching observation. A label-only list does not stand
in for a missing page. Another manifest or ambiguous owner still blocks
that binding. An unrelated manager's catalog does not opt the asdf file
into this mode. Existing label-only planning stays separate.

This example supplies the Node index and the Terragrunt page only:

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from asdf_mixed_releases_native import SUBSETS, request
data = json.loads(SUBSETS.read_bytes())
label = "age:nodejs+terragrunt"
case = next(c for c in data["cases"] if c["label"] == label)
row = next(r for r in data["observed"]["rows"] if r["label"] == label)
print(json.dumps(request(data, case, row, observed=True)))
PY
```

The [native comparator](../scripts/asdf_mixed_releases_native.py)
still runs the original four manifests by default. The optional
`--include-subsets` adds the 24 smaller files, with results in a
separate `subsets` object. Supply `--legacy-binary` for paired old-wire
comparisons.

```sh
python3 -B scripts/asdf_mixed_releases_native.py --include-subsets \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS_RENOVO"
```

Native verification is pending.
