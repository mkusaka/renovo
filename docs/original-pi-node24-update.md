# Pi: isolated Node 24 minor update on the original tree

This is a **finite, offline reference**, not a live registry or project
runtime test. The selected branch is separate from the existing
[common-current roster](original-whole-lifecycle-roster.md); no member of
that roster is silently replaced or treated as operationally complete.

## Source of the labels

The fixed Node.js Linux x64 archive
`node-v24.22.3-linux-x64.tar.xz`
has SHA-256 `4f2b175a6d53a5c617a80dba2676238a0688cef28c6da4eba35c7d844e66fcfb`. The
[driver](../scripts/original_pi_node24_source.py) checks this value,
checks that the interpreter hosting the upstream probe matches the
archive's executable, and reads the bundled ChangeLog (SHA-256
`a521eab29f57d2b59af048a0a1e8b30fe72e19cb4b6ea08960f407f5a6b300c0`) without installing anything. It uses these seven
consecutive Krypton LTS entries, inclusive:

| Label | ChangeLog day |
| --- | --- |
| `v24.19.0` | 2026-08-03 |
| `v24.20.0` | 2026-08-26 |
| `v24.21.0` | 2026-09-08 |
| `v24.22.0` | 2026-10-14 |
| `v24.22.1` | 2026-10-21 |
| `v24.22.2` | 2026-10-28 |
| `v24.22.3` | 2026-11-11 |

The pinned source's `NodeReleases` schema and `asTimestamp` normalize
each date to UTC midnight. That is **day precision only**. The labels
and dates come from the checked archive; this is not a downloaded
`index.json`, an exact publication time, or evidence that the last label
is current. The original synthetic v22.18.0 engine baseline and the
other twelve response keys remain unchanged. The finite clock, response
observations and synthetic rows are not live availability checks.

## Source observation

The upstream extractor and planner saw the original Pi tree (all 20
verified blobs), 30 declarations and 13 lookup keys. Only the mocked
Node version response changes. The package's `engines.node` range
`>=22.18.0` now resolves to v24.22.3 in this catalog but has no manifest
proposal. The two Action declarations with unspecified Node versions
remain skipped. The original literal worker generated a single change
for `renovate/node-24.x`: `.node-version`, from `24.19.0\n` to
`24.22.3\n`. The source branch's runtime constraint is a planning
value, not proof that the repository works on that runtime.

| Ordered source branch | Members | Source literal result |
| --- | ---: | --- |
| `renovate/github-actions-non-major-updates` | 1 | Source literal edit held |
| `renovate/node-24.x` | 1 | Changed only the Node version file |
| `renovate/pin-dependencies` | 3 | Manifest pin edits only |
| `renovate/lock-file-maintenance` | 2 | Lock worker not run |
| `renovate/jdx-jactionlint-replacement` | 1 | Directive edit only; old workflow command remains |

After accounting for the extra nodenv branch and the changed engine
resolution, the report must exactly reproduce the original four-branch
reference. This includes all non-target lookups, ordered members, failed
literal edits, lock worker holds and file bytes. A literal replacement
does not verify the corresponding workflow or run any package worker.

- Source revision: `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
- Pi source commit: `c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879`; tree: `3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4`.
- Capture driver commit: `ed24d36e05e4cac1a3deb85e14e5bc29e5ce67e10c8f097d23d4ffd6295da99a` (2027-01-01T00:29:31Z to 2027-01-01T00:29:45Z).
- Catalog SHA-256: `aaa6a993d97f331d98fab7919298fef21eb0d20176c802c08c35f2d2a0f28212`.
- [Complete observation](../fixtures/original-complete-tree-source/pi-node24-lts.reference.json.gz) (uncompressed JSON SHA-256
  `543eafaefe27c61c45eb955bf1def98c8d63640862dcfcf4b9fb3427cd3dae3f`).

Use the same prepared reference checkout and pinned public corpus as
[the original complete-tree source run](original-complete-tree-source-discovery.md).
Set `NODE_ARCHIVE` to the checked archive above and `NODE` to the path
of its interpreter. They are not fetched by the script.

```sh
python3 -B scripts/original_pi_node24_source.py \
  --reference-root "$REFERENCE" --tree-json fixtures/original-complete-tree.reference.json \
  --public-root "$PUBLIC" --archive "$NODE_ARCHIVE" --node "$NODE" \
  --verify fixtures/original-complete-tree-source/pi-node24-lts.reference.json.gz
```

The source observation alone does not verify Renovo behavior or grant
branch, recovery, merge or publication authority.
