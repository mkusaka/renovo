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

Source and native verification are pending.
