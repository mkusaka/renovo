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

## Native verification (2027-01-01 UTC)

[Independent CLI evidence](ordinary-reference-evidence/independent-87fac929-asdf-release-subsets.json)
SHA-256 `b315157702889434de9c8570efc496732139fa26a70025809ac339f85ce26444`.

The 24 smaller snapshots selected all 36 ready source pins. Each grouped
patch matched the exact final source buffer and re-planning found no more
ready updates. The tests also replayed the intermediate state of every
pair. They checked that the single Terragrunt age buffer does not depend
on a Node index and that an unrelated Terraform page does not take over
a separate asdf label-only pin. The three pending source decisions were
preserved as observations, not claims about pending-report formatting.

The old release and candidate returned identical stdout for the original
four supplied snapshots (12 pairs), and for the three earlier GitHub,
Node and setup-action suites (108 pairs). The documented two-tool example
reproduced the same plan, patch and fresh stdout digests as its recorded
case. Label-only stdout also matched in 10 original and 66 subset
pairs. The original age profile and each of the three age subsets with
Node.js had a plan only: the old label input has no publication time for
Node 16.0.0 and both binaries reported
`node-version:node: missing release timestamp` without a ready group.
No date was invented. The remaining label-only profiles each had a
plan, patch and replan. Counting both binaries, the four original and 24 smaller
cases, earlier controls and example took **467 CLI invocations**.
This is a functional comparison, not a benchmark.

* Candidate `87fac92968dde302a55b9d7da6ca8f271cf0e18af6500522bc2b4d1f3bbc0407`, source tree `5f6354404619540e8dc0a327b3f6323c3fce977e72ab35c9eb614128b41653ff`.
  Production change from `6b85172abf02df2d716ace8352b974bde9b84848f74f8a80e5e653f7c48fa315`:
  `src/planner/release_owners.rs` only. Candidate debug CLI SHA-256
  `51f3a16529b49d4bd3e77c650cf01da3ed407a1b535166d0a36349678784a0a2`; local gzip archive SHA-256
  `d24bf9d30b2f4659b9a18e9eab35ace9f1fd4d6e4ee54e18ded31ae62d763a99`.
* Previous optimized CLI from `581e6ad6a3b6f4e4c5481ca5af3a4b879eeb0cbd801d05e0d3867401e0b33896`.
  Release SHA-256 `476b2907042c318a7022d9a3c6b95b52cf6c860ff7a41e4cb53727007337d0f0`; gzip SHA-256
  `5d17fdd4c8c7060985b6a70c012d9ade23b73ff7dc8a02583589644c0dd41dd7`. Relative to the candidate's base,
  the additional NuGet repository and closed-history changes did not
  alter the ordinary planner, providers, registry, snapshot model,
  Cargo manifests, or the earlier source comparators.
* Both archived binaries were restored and checked by byte comparison
  and SHA-256. The candidate archive was checked again after cleaning
  only the dedicated compiler target. The recorded interval is
  2027-01-01T05:18:36Z to 2027-01-01T05:24:14Z.

Stable Rust 1.101.0, mold 3.1.0, one build job, no incremental compilation
or debug symbols. Formatting, all 33 tests in six selected binaries (no
skips), and strict all-target Clippy passed:

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test asdf_mixed_releases --test actions_runtime_pages \
  --test github_release_literals --test node_literal_index \
  --test planner_manager_age --test provider_matrix \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
