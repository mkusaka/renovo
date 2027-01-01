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
  --output "$TEMP/asdf-subsets.json"
```

Source execution and native verification are pending.
