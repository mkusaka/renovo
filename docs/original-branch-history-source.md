# Closed-PR identity: fixed branch-generation inputs

The [history observation](../fixtures/original-complete-tree-source/branch-history.reference.json)
records the values returned by upstream `branchifyUpgrades` on the seven
original `common_currents` branches. It is independent of a user's open or
closed PRs. It does not call a platform adapter or exercise
`prAlreadyExisted`, so it is **not** proof of history handling, a skip,
a recreate decision in a live repository, or a publication.

| Project | Source branch | Members | `recreateWhen` | `recreateClosed` |
| --- | --- | ---: | --- | --- |
| ESLint | `renovate/pin-dependencies` | 10 | `auto` | `true` |
| ESLint | `renovate/definitelytyped` | 2 | `auto` | `true` |
| ESLint | `renovate/lock-file-maintenance` | 1 | `always` | `true` |
| Pi | `renovate/github-actions-non-major-updates` | 1 | `auto` | `false` |
| Pi | `renovate/pin-dependencies` | 3 | `auto` | `true` |
| Pi | `renovate/lock-file-maintenance` | 2 | `always` | `true` |
| Pi | `renovate/jdx-jactionlint-replacement` | 1 | `auto` | `false` |

Observed target branch: `main`. Current prefix: `renovate/`;
old prefix: `renovate/`. Across the seven branches, the generated flag is
true on 5, false on 2 and absent on 0.

The fixture includes the PR title and target branch for each source branch,
both branch prefixes and the flags of every ordered member. Titles alone
are ambiguous: ESLint's `pin-dependencies` and `definitelytyped` branches
both use `Pin dependencies`, and Pi also has that title. The two Pi
maintenance members remain distinct even though they share one displayed
PR table row. Null denotes an absent value, never a guessed default.

## Provenance and recheck

The [source-only oracle](../scripts/original_branch_history_oracle.py)
observes the unmodified generated branch values before the optional
presentation pass. It checks each member against the original full source
identity in order; it never indexes by title or package name. Removing
the new observations had to reproduce the
[previous presentation](original-branch-presentation.md) for all 7 branches
and all 20 members, as well as all six repository/scenario witnesses.
Only the same finite synthetic catalogs and fixed source inputs were used.

- Renovate: `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
- Capture code: `84ef73045ec5c9e4f12c2a210f082d893701cd96f498beb7ecc38b463d1c8b61`. Node 24.22.3, binary compared with its pinned
  Linux x64 archive. Started 2026-12-31T23:47:40Z, finished 2026-12-31T23:48:21Z.
- Raw fixture SHA-256: `8531bd832678600292d5b36b7e440979406d90b0b50a144294997926dfc0d5ac`.
- Previous presentation SHA-256:
  `ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6`.

Use the same `REFERENCE`, `PUBLIC` and `SUPPLIED` values as the presentation
comparison. No native binary or external PR history is needed.

```sh
python3 -B scripts/original_branch_history_oracle.py \
  --reference-root "$REFERENCE" --public-root "$PUBLIC" \
  --tree-json fixtures/original-complete-tree.reference.json \
  --supplied-source-json "$SUPPLIED" \
  --verify fixtures/original-complete-tree-source/branch-history.reference.json
```
