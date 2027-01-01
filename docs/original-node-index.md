# Supplied Node distribution index on the original Pi tree

The pinned upstream `node-version` datasource projects each supplied row
to a version, a release timestamp and an explicit stability flag. A list
of names is insufficient: two equally named releases can lead to different
outcomes when their release dates or LTS labels differ. The inputs here
are local files, not a transport test or a claim about the latest Node
version.

## Reference inputs

- [Pinned Renovate `node-version` example](upstream.md),
  `lib/modules/datasource/node-version/__fixtures__/index.json`,
  SHA-256 `43eb79526e33d0ccd4ea9cea04a2d6436278d50c13e69a95289dc96b3631489f`: six release rows from v14/v16.
  The response includes two LTS labels, four explicit non-LTS flags,
  and one row without a date. It cannot establish the original Pi
  project's v24 current release.
- The finite Pi controls combine the same six rows and the [seven
  archive-derived Krypton release days](original-pi-node24-update.md).
  This step does not import the earlier artificial v22 engine baseline.
  Twelve other lookup responses and all twenty original blobs stay the
  same. These thirteen release rows are **not** a complete registry history.
- Two further **synthetic** controls each change only the latest row:
  `lts: false` in one, `date: "2026-12-30"` in the other. Their metadata
  is experimental and must not be interpreted as a real Node release.

[The source driver](../scripts/original_node_index_source.py) supplies the
raw index through an in-memory response and calls the pinned
`NodeVersionDatasource.getReleases` using the default distribution URL.
The real schema and timestamp conversion run in the pinned source. This
is the datasource's raw order, not the later package-level sort. The
driver then gives each of the three combined responses to the original
finite full-tree worker, comparing all declarations, branches, literal
outcomes and sibling holds. No user project is executed.

```sh
python3 -B scripts/original_node_index_source.py \
  --reference-root "$REFERENCE" --tree-json fixtures/original-complete-tree.reference.json \
  --public-root "$PUBLIC" --archive "$NODE_ARCHIVE" --node "$NODE" \
  --verify fixtures/original-complete-tree-source/pi-node-index.reference.json.gz
```

## Observed source behavior

The exact source run used revision
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node v24.22.3 (CLI
SHA-256 `a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`)
and driver `851ecf04a7170c3de1228e1d3a622bd3c1000740ca2d1b4aa8b76883bc1c722e` from
2027-01-01T01:05:13Z to 2027-01-01T01:05:29Z.
The [recorded source result](../fixtures/original-complete-tree-source/pi-node-index.reference.json.gz) has uncompressed
SHA-256 `65f88623892d3d0663f032ed76c99f8639a67fab4a4bf3accef7f0010cb65caf`.

| Finite response | Dated / LTS / total | Selected nodenv target | Pending alternatives |
| --- | --- | --- | --- |
| Original historical sample | 5 / 2 / 6 | Datasource only, not a Pi lookup | Not evaluated |
| Sample plus Krypton train | 12 / 9 / 13 | v24.22.3 | None |
| Same, latest marked non-LTS | 12 / 8 / 13 | v24.22.2 | None |
| Same, latest dated Dec 30 | 12 / 9 / 13 | v24.22.2 | v24.22.3 |

All three full-tree runs kept the same 30 declarations, 13 lookup keys,
five branches and eight members. The npm engine range resolved to
`v24.22.3` in **all three** without a manifest proposal. This raw-current
resolution is distinct from the eligible update to the `.node-version`
literal. The earlier four sibling branches retained their source order,
membership, literal results and worker holds. The source comparison alone
is not a native implementation result or evidence of a local Git action.
