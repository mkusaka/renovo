# Reviewing upstream changes

The [source inventory](upstream.md) records module names at the reviewed
Renovate pin. The [provider inventory](provider-inventory.md) compares
names with the offline fixtures. Run `python3 -B scripts/drift.py` to read
the upstream main commit and compare both recursive trees. The summary
reports aggregate counts. No upstream code runs and no credential or
repository write is required.

## Reproducing a comparison offline

Obtain each public GitHub recursive tree response independently for the
exact commit being reviewed. For this observation the two inputs are
the [reviewed tree](https://api.github.com/repos/renovatebot/renovate/git/trees/f9ee0f07010bbb1d12c10a3119d24c4d916ff114?recursive=1)
and the [candidate tree](https://api.github.com/repos/renovatebot/renovate/git/trees/d20d23f28f297b4ff3308e6bb60e7effc05e2a58?recursive=1).
Save the JSON responses as `reviewed.json` and `candidate.json` outside
the checkout. Supply their paths in `REVIEWED` and `CANDIDATE`.

```sh
python3 -B scripts/upstream.py --tree "$REVIEWED"
python3 -B scripts/upstream.py --tree "$REVIEWED" \
  --compare d20d23f28f297b4ff3308e6bb60e7effc05e2a58 \
  --compare-tree "$CANDIDATE"
```

The first command should return 0. The second returns 1 for a difference,
0 for identical inventories and 2 on invalid input. It compares module
tree IDs even when the module's `index.ts` is unchanged. Both responses
must carry the requested revision in `sha`, an explicit `truncated: false`
and unique paths with nonzero object IDs. Duplicate JSON fields and
responses over 16 MiB are rejected. The revision check catches accidentally
swapped captures. It cannot establish the authenticity of a supplied file.

## Observed comparison

The [comparison](https://github.com/renovatebot/renovate/compare/f9ee0f07010bbb1d12c10a3119d24c4d916ff114...d20d23f28f297b4ff3308e6bb60e7effc05e2a58)
covered 4,865 reviewed paths and 4,869 candidate paths. Both recursive
responses were complete. The commit-addressed endpoints returned the
requested commit SHA in the top-level `sha`. Separate requests using the
underlying [reviewed root tree](https://api.github.com/repos/renovatebot/renovate/git/trees/cfe68a24cda5f5ef0d3503d06a457fb59153b607?recursive=1)
and [candidate root tree](https://api.github.com/repos/renovatebot/renovate/git/trees/39e73872fd65ccfaea7c29b92d13fbff18304acd?recursive=1)
returned the respective tree IDs and identical entry arrays. Use the
commit-addressed responses for this check. The reviewed tree reproduced
the checked-in inventory. All ten changed roots were modifications.

| Family | Changed roots |
| --- | --- |
| Manager | `nuget` |
| Datasource | `helm`, `python-version`, `terraform-provider` |
| Platform | `bitbucket`, `bitbucket-server`, `gerrit`, `gitlab` |
| Shared | `lib/config`, `lib/modules` |

No versioning root changed. Under `lib/`, two test-named TypeScript files
were added and two modified. Among the remaining TypeScript files two
were added and ten modified. No TypeScript paths were removed.

Exact identifiers matched 117 of 124 upstream managers and all 86
datasources. The four changed manager and datasource identifiers all
had a fixture entry. Fixture membership cannot establish equivalent
behavior. Review the affected adapters, test shared configuration changes
and rerun the [reference comparisons](oracle.md) before advancing the pin.
This observation did not update the pin or authorize a migration.
