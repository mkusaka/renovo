# Mixed asdf runtime and infrastructure pins

This is a check of one `.tool-versions` file, not three independent
one-line manifests. The [source driver](../scripts/asdf_mixed_releases_source.py)
keeps the three declarations in the same buffer. It asks the original
asdf manager to extract every row, looks up each resolved package, then
applies each ready edit at its original dependency index. Every edit
must match the actual file in the temporary directory. The final text
is re-extracted and all three lookups are repeated with fresh caches.

| Tool key | Source identity | Data supplied |
| --- | --- | --- |
| nodejs | node-version:node | The upstream six-release test index, including its LTS flags |
| terraform | github-releases:hashicorp/terraform | Synthetic complete page starting at 1.3.3 |
| terragrunt | github-releases:gruntwork-io/terragrunt | Synthetic complete page starting at 0.43.2 |

The two infrastructure starting pins come from the upstream asdf
manager test. Their release histories use the fixed GraphQL adapter's
shape, **not** actual registry listings. Each includes a higher
unprefixed label and a draft, plus controls for a flagged or young
patch. The Node starting pins are from the distribution fixture.
Clock: 2024-10-01T00:00:00Z. The source is Renovate
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114` with Node 24.22.3.

The four profiles rotate tool order and preserve comments, spacing and
the presence or absence of a final newline:

1. Stable current, plain GitHub releases.
2. A current Node version marked non-LTS by its index; only Terraform's
   latest non-draft patch is flagged.
3. A stable Node current with explicitly allowed unstable updates;
   both GitHub packages have a flagged patch.
4. A three-day age plus thirty-minute buffer. Terraform's latest patch
   is flagged while Terragrunt's is too recent.

The intended native comparison is ordinary `plan`, a single grouped
`patch`, then a fresh `plan`. Check the three ready choices, exact
edited bytes and remaining **ready** updates. Keep pending source
updates in the evidence without equating them to native UI. This does
not compare branch naming or upstream grouping.

The candidate scope requires all three observations to be explicit
and bound to a supported literal owner. Existing label-only callers
and existing holds for unreviewed shared consumers must not change.
Fallback chains, ignore directives, unresolved aliases, multiple
versions for one tool and unobserved sibling declarations are outside
this scope. No asdf command, tool installation, project execution,
network operation, Git or branch mutation is part of the replay.

## Pinned source observations

[Source record](../fixtures/asdf-mixed-releases.reference.json)
SHA-256 `568705952d864b80a3f257827e17d9b344d1665c1337660cf102d7700ce8c143`.
Driver `be4e6f7c51bd0ddfd71ce23849dc2d916d8bce1976a669e26beb2672903d9d0c`,
Node 24.22.3, 2027-01-01 04:11:23–04:11:32 UTC.

| Profile | Node | Terraform | Terragrunt | Fresh lookup after all three edits |
| --- | --- | --- | --- | --- |
| Stable | 14.17.6 | 1.3.5 | 0.43.4 | None |
| Mixed | 16.9.0 | 1.3.4 | 0.43.4 | None |
| Allow unstable | 16.9.0 | 1.3.5 | 0.43.4 | None |
| Age | 14.17.6 | 1.3.4 | 0.43.3 | 0.43.4 pending for Terragrunt only |

All 12 observed edits changed only the intended pin, including the
case without a final newline. There were eight Node index reads and
sixteen GitHub page reads, all supplied in memory. The four final
manifests had no ready updates. The asdf plugin's Node comparator
returned `v`-prefixed registry versions but unprefixed file values.
Both infrastructure tools used `semver-coerced` with the leading
`v` stripped by the upstream extractor. This is evidence for canonical
numeric triples, not all spellings accepted by that comparator.

```sh
python3 -B scripts/asdf_mixed_releases_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/asdf-mixed-releases.reference.json
```

## Ordinary plan and patch

The optional input uses the existing `node_index` and
`github_release_pages` fields. Only `plan` and `patch GROUP` accept
these snapshots. For a mixed asdf input, supply **all three** of:

* `node_index`: the Node distribution JSON text and observation time,
  with registry URL `https://nodejs.org/dist`.
* `github_release_pages["github-releases:hashicorp/terraform"]`
* `github_release_pages["github-releases:gruntwork-io/terragrunt"]`

Every current literal must be in its supplied catalog. A page cannot
stand in for a different manager's file. A second `.tool-versions`,
`.nvmrc`, `.node-version`, `.terraform-version` or
`.terragrunt-version` makes that ownership ambiguous. Use only plain
numeric triples on one line per plugin, separated by spaces. A comment
may follow a space. Repeated version tokens, fallback chains, inline
ignore directives, plugin aliases and unsupported sibling rows are held.
Filter by the registry package identity, not an assumed local dependency
name. This adds no new JSON field or grant to modify a repository.

To reproduce the age example from the fixed data, pipe this JSON to the
ordinary command. The same input can be passed to `renovo patch GROUP`
using the name returned by `plan`.

```sh
PYTHONPATH=scripts python3 -B - <<'PY' | "$RENOVO" plan
import json
from asdf_mixed_releases_native import FIXTURE, request
data = json.loads(FIXTURE.read_bytes())
case = next(c for c in data["cases"] if c["label"] == "age")
row = next(r for r in data["observed"]["rows"] if r["label"] == "age")
print(json.dumps(request(data, case, row, observed=True)))
PY
```

[Integration tests](../tests/asdf_mixed_releases.rs) also start from
each intermediate source edit to check that remaining updates do not
undo an earlier edit. The [CLI comparison](../scripts/asdf_mixed_releases_native.py)
replays the four combined inputs, with optional label-only controls:

```sh
python3 -B scripts/asdf_mixed_releases_native.py \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS_RENOVO"
```

Native verification is pending.
