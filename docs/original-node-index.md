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

## Native input

For a `node-version` / `node` response on the fixed original complete tree,
the existing `inspect-best-practices-original-complete-tree-candidates`
and `inspect-best-practices-original-complete-tree-literals` commands also
accept a supplied Node index. Set the row's source URL to
`https://github.com/nodejs/node`. Set its `response` field to the following
shape (abbreviated to one row to illustrate the syntax):

```json
{
  "kind": "node_index",
  "response": {
    "observed_at": 1798761590,
    "registry_url": "https://nodejs.org/dist",
    "body": "[{\"version\":\"v24.19.0\",\"date\":\"2026-08-03\",\"lts\":\"Krypton\"}]"
  }
}
```

The input is a supplied JSON string, **not** a URL to fetch. This finite
scope requires canonical release labels and optional UTC calendar dates.
An absent date produces no release timestamp. A string in `lts` yields
a positive source flag; `false` yields a negative flag. The planner
still applies its own Node schedule, version/range logic and age policy.
The 512 KiB index limit and existing total budget of 256 releases across
all response keys apply; the input must not be truncated to fit. Broader
schema alternatives and current complete Node history are not claimed.

The observation and response digests still describe what was supplied.
Only raw inputs include `node_index_projection`, which gives the body
digest, the independently derived normalized row digest and total, dated
and stable row counts. Both the npm engine and nodenv use the same
derived releases. The existing normalized `releases` input and the
name-only inventory command retain their separate meanings. A raw
observation is not a verified local file, registry, runtime, stage or
publication receipt.

```sh
python3 -B scripts/original_node_index_native.py \
  --reference-root "$REFERENCE" --tree-json fixtures/original-complete-tree.reference.json \
  --public-root "$PUBLIC" --supplied-source-json "$SUPPLIED" \
  --legacy-binary "$LEGACY" --binary "$BINARY"
```

### Measured native comparison

[The independent comparison output](ordinary-reference-evidence/independent-c407bce1-pi-node-index.json)
(SHA-256 `21ec7a629c649ed696265ff6431324c35fd4abd85cadde92838b5b1209f02954`) records the unmodified upstream sample and the
three finite controls. The sample maps all six releases and holds Pi
with `held_nodenv_current_not_observed`: the data contains no v24 current
row. This is an explicit scope limit, not a full-tree match for that sample.

For each combined case, native planning matched all 30 source declarations,
five branches, eight ordered members and eight literal steps. This includes
the difference between a skipped non-LTS release and an age-pending one.
For each of the four inputs the projected digest matched the independently
constructed release list, including the absent date, and the normalized
request produced byte-identical stdout in the old and new CLIs. The raw
and normalized wrapper digests remained distinct.

- New implementation `c407bce1d41a6cb871979fdc5ba940d3d08d9faad852f68f4e161f0522da073e`,
  Rust tree `611adcd6b18e3d232ea1514fd0de1a1585c5c0b4f8f748dcc5bc621d403db24e`,
  unoptimized CLI SHA-256 `c5e7ccc3c73df19f3ca8c2d0c79af50ef1903590f4701a2cd982cc1fe238b10e`.
- Previous implementation `e365c1fd9ffbcbdd6b4d7b41ce8e2b5e25d58e45bf796c31ae5ea573ee763b92`,
  [previous CLI](original-pi-node24-update.md) SHA-256
  `e5627846b3b9c1658014628ba12fc2f4de00a1b5d2ee25e0280097ffd910103e`. The comparison ran from 2027-01-01T01:26:42Z to 2027-01-01T01:28:06Z.
- Official Rust 1.101.0, Linux x86_64, mold 3.1.0. Gate 2027-01-01T01:22:17Z to
  2027-01-01T01:29:33Z: `cargo fmt --all -- --check`,
  `cargo nextest run --locked --offline --all-features --test original_complete_tree --no-fail-fast --test-threads 4`
  (21 passed, one slow, zero skipped), and
  `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings`.
  This targeted suite is not the full workspace.
- The [Cargo fixture](../tests/support/original_node_index_cases.json)
  retains the fields used by the schema. The independent run additionally
  checks the original unabridged index bytes and the exact source inputs.
  No network, install, runtime validation, external write or Git
  lifecycle was exercised by the new input path.
