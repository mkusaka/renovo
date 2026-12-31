# Original Pi workflow extraction inventory

Pinned Renovate source `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and
exact original `.github/workflows/ci.yml` SHA-256
`84ca36f25785dc4fc9ee430097131ff93855a7dbf728aa0e06ec04fcda376ddf`.
Actual source extraction emits **five** rows: the three already verified
SHA/tag Actions and two additional explicit skip rows:

- `github-runner`, `ubuntu`, `github-runners`, current `latest`,
  `invalid-version`.
- `uses-with`, `node`, package `actions/node-versions`, `github-releases`,
  Node versioning, no inline current version, `unspecified-version`,
  `skipStage=extract`. Source's `extractVersion` is
  `^(?<version>\d+\.\d+\.\d+)(-\d+)?$`.

The actual source extraction was run on the exact fixed file and all five
rows observed. Neither skip supplies a candidate dependency version. The
actual worker fetch returns these extraction skips before lookup. The
workflow's `.node-version` is only a path reference; the target file is
not present in the pinned public corpus and no value/runtime is inferred.
This is the fixed original workflow inventory, not a repository-wide file
inventory or a generic update rule for all runner/input labels. No
registry, SCM, runtime, artifact or actual write is used.

```sh
python3 -B scripts/original_workflow_inventory_oracle.py RENOVATE_ROOT PUBLIC_CORPUS
```

The native read-only action-stage request has opt-in
`include_extraction_skips` (default false). Its true mode checks fixed
workflow bytes and exact literals and adds only the two source skip rows
and their inventory-completeness marker. The original action lookup and
branch assembly, numeric scanner and provider behavior are unchanged.
The inventory is bound into the outer and branch review identity, and
neither a caller's source skip claim nor a tampered workflow is accepted.
The old/default/explicit-false output shape and identities remain
unchanged, not a schema migration. The skipped setup-node input does not
read or assert the referenced `.node-version` file.

```sh
python3 -B scripts/original_workflow_inventory_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --binary target/debug/renovo --old-binary OLD_VERIFIED_RENOVO
```

The independent actual source oracle passed 5/3/2 rows with source result
SHA-256 `fa3a99c9771b2f951bb7011bc9e22d9d20df461933f1d96599adf41a230d7d9e`.
The actual native comparator passed **all 11** previously verified Action
source scenarios, **22** source skip rows (2 per scenario), **22 legacy
exact-byte controls** (default vs explicit false and immutable older
Action executable) and **3 rejected malformed/tampered controls**, zero
differences. Combined peer/engine and workflow current source exact Ohm
606/606 +13 environment skips, Clippy passed; immutable checked binary
SHA-256 `92d47e06d6543bf9b1b3ba7591749c9a5a6df09315a3ca6f9428d0b3cbc38a6f`.
Actual target runtime, source file not provided, artifacts and execution
remain outside this read-only inventory.
