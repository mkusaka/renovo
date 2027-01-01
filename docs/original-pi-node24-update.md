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

## Existing native candidate and literal comparison

[The offline native comparison](../scripts/original_pi_node24_native.py)
binds all four request bases to the actual Pi source commit and updates
only the shared Node entry in the existing ordinary request. It checks all
30 occurrence results, every flattened proposal and ordered branch member,
all response keys and all literal steps and changed file bytes against the
independent source reference above.

- Binary build commit `71ab36faf4bbb350b39886e98e91f4d11cf1eccb29163aeeee22e0da97f6d5f4`, Rust source tree `ba1d056b49a9ec27e2472de59be58ffdb41204e3dc90793e0f18283d4ee49437`,
  CLI SHA-256 `33c2b45bbe63fc7c623538440d3b83d44c52bc407fa38d9fdfc8a01b8a7db86f`.
- Comparison script commit `b5cd65f30980dc28d93168ba1b2ee78c85dbf763ea0d76fc3ccc1797d47bd1f5`. The complete-tree candidate and
  literal modules and dependency manifests were unchanged between that
  script checkout and the binary source.
- [Recorded output](ordinary-reference-evidence/independent-b5cd65f3-pi-node24-literals.json)
  (SHA-256 `f04c4bd7c6d3cec6d4671a7a14a2e4fa5475f92160eedda72e910e1a4757a0fc`), 2027-01-01T00:45:31Z to 2027-01-01T00:45:32Z.
- 5 branches, 8 members and 8 literal steps matched. Five steps changed
  source text across three files in separate branches. Two steps still
  held for the lock worker and one for the Docker literal. Only the Node
  branch uses `.node-version`; the npm engine had no manifest proposal.

```sh
python3 -B scripts/original_pi_node24_native.py \
  --reference-root "$REFERENCE" --tree-json fixtures/original-complete-tree.reference.json \
  --public-root "$PUBLIC" --supplied-source-json "$SUPPLIED" --binary "$BINARY"
```

Use the [same supplied source fixture](original-branch-presentation.md).
This comparison used the pre-existing read-only command and did not create
a Git branch, run repository code or establish local lifecycle support.

## One reviewed Node file on the original inert tree

This is a **separate local file operation**, not a promotion of the full
source artifact. Each invocation re-runs the native candidate and literal
review, including the unchanged engine range, the complete ordered roster
and the holds on every branch. It checks the exact synthetic parent and
its source tree. The request has no replacement file map. The reviewed
proposal is constructed from the one observed `.node-version` edit and
is independent of all package-lock and workflow operations.

The [local comparison](../scripts/original_pi_node24_local.py) requires
the same prepared inputs as the read-only comparison. It independently
derives the expected file, tree and receipt from the source observation,
materializes the original 20 blobs in a temporary SHA-256 Git repository
without checking out or running project code, and calls the CLI there.

```sh
python3 -B scripts/original_pi_node24_local.py \
  --reference-root "$REFERENCE" --tree-json fixtures/original-complete-tree.reference.json \
  --public-root "$PUBLIC" --supplied-source-json "$SUPPLIED" --binary "$BINARY"
```

The following commands each take the same JSON request on stdin. The
driver constructs this request from the fixed tree, local base and
candidate inputs. `<review>` is the returned review SHA-256, `<tree>` the
reviewed target tree and `<commit>` the local commit returned on creation.

```text
renovo verify-original-pi-node24
renovo branch-original-pi-node24 <review>
renovo stage-check-original-pi-node24 <review> <tree> <commit>
renovo withdraw-original-pi-node24 <review> <tree> <commit>
renovo restore-original-pi-node24 <review> <tree> <commit>
```

The review covers only `24.19.0\n` → `24.22.3\n` in `.node-version`.
The `v24.22.3` range resolution, finite synthetic release response and
day-level archive dates do **not** prove registry freshness or runtime
support. The remaining four branches stay separate, including the
failed Docker literal, the lock worker not run and the old workflow
command. No dependency or lock worker, remote stage, PR, merge or live
registry observation is included.

### Independent local result

- Implementation `e365c1fd9ffbcbdd6b4d7b41ce8e2b5e25d58e45bf796c31ae5ea573ee763b92`, Rust source tree
  `aa9076c8ff0768f52045b64d64b0d6709a9208e2eb32e905d2d70f53bcfedbed`.
- Official Rust 1.101.0 on x86_64 Linux with mold 3.1.0, Git 2.56.1
  and cargo-nextest 0.9.155. Gate 2027-01-01T00:50:10Z to 2027-01-01T00:56:20Z.
  `cargo fmt --all -- --check`, `cargo nextest run --locked --offline --all-features --test original_complete_tree --no-fail-fast --test-threads 4`
  (19 passed, one slow, zero skipped), and
  `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` passed.
  This was targeted testing, not a full workspace test run.
- The same unoptimized CLI (SHA-256
  `e5627846b3b9c1658014628ba12fc2f4de00a1b5d2ee25e0280097ffd910103e`) reproduced all five source branches and eight literal
  steps in the previous comparison. Only one source branch entered a
  local lifecycle. The review SHA-256 is
  `61dde834fb89f41b241525ebca0e930c2c24053e50d1f15fb54917b02d8f8c17` and its target tree is
  `3db13f5d58c6a0636af62aa7394b3334e4155dab0e73309c355140c3a2161c15`.
- The selected file changed, the other 19 blob IDs and modes did not.
  The retry reused the same commit; stage readback passed both before
  withdrawal and after restoration. Live and recovery refs matched each
  transition. The original HEAD, index and empty working tree were unchanged.
- [Recorded CLI comparison](ordinary-reference-evidence/independent-e365c1fd-pi-node24-local.json)
  (2027-01-01T00:54:08Z to 2027-01-01T00:55:06Z, SHA-256
  `f04dc8bdd777b29dfc79a49e667617a66f4dc52fc7a56d57f881f7ff7922ba76`).
