# Fixed private Helm HTTPS reviewed local pair (ordinary next component)

Source-only design. The existing actual fixed Helm v3.19.0 private
synthetic HTTPS solver and independent read-only pair remain separate
from this proposed local lifecycle. No new Helm process, external
registry, package execution, remote publication, or generic guard
change is included.

## Fixed fixture and scope

The closed fixture request is the actual frozen
`tests/support/helm_https_pair.json` SHA256
`7c8d9370d9b3fb1fddcd673665db5b62e6f19be025eed9d59c34d7860d102526`.
It supplies exactly:

- explicit authority `https://charts.example.invalid:18443/stable`,
  index SHA256 `b48606bfa5472f389d025c5042cb25f8b6a6547f0d9d7fbc1fdcae807768dbd8`;
- pinned Helm 3.19.0 archive and executable identities already checked
  by `review-helm-chart-lock-pair`;
- one strict version update fixture-a 1.0.0 -> 1.1.0, retained fixture-b
  2.0.1; three index releases, four complete old/new archive receipts
  incl. identical retained receipt; content hash and size checks remain;
- exact original/candidate chart SHA256
  `48d8c6d464f147dfceb2881f73c2c5608741ca6a5ed399aa702cff6bf600a040` ->
  `2a870aa9f250709887949a6091af9d44e994a0dbad8adc9bb2c89e532ab24945`;
  original/candidate lock SHA256
  `0c578d518cf6a0b3990c2c4c5a0cc5974e29f87884a47ea36838f36c6fd0de72` ->
  `5bf8552f436b16b130650ce7a7398d61466888c3546fdf5584822a249c050ece`.

The actual independent solver generated exact inert archives in a
temporary charts directory and compared all old/new hashes, including
the retained release. Those compressed bytes are independent supplied
receipts, **not** committed files in the local pair route. The typed
route admits only a closed disposable committed tree of exactly two
regular canonical root files, `Chart.yaml` and `Chart.lock`, whose
original contents equal the frozen request. Nested charts, additional
tracked files, dependencies, vendored archives, values/templates and any
other configuration are not this initial finite component. The ordinary
larger chart/project paths are unchanged and remain open where they
require broader exact receipts.

## Typed local proposal and review lifecycle

- A distinct command family consumes a revision-bound typed nested
  `Review`, not the existing read-only command output. Parse and run
  the existing complete review exactly; then require the fixed
  authority, index, original and candidate text digests, count/roster
  and tool/receipt results. The hardcoded fixed hashes bind the captured
  dependency and archive content identities; a different generated
  timestamp is a different local receipt and is not silently admitted.
- Sealed original/changed maps contain exactly both root file bytes;
  require full lowercase exact revision, current HEAD and exact
  committed base tree contents, full roster/modes, no partial or stale
  target. Reuse existing private index, deterministic exact parent/tree
  and CAS branch create/retry; no generic publish path change.
- Separate typed stage checking and local restore use the same fresh
  nested receipt and exact expected tree/commit, regular modify-only
  candidate roster and exact bytes. Withdraw uses the already existing
  reversible local ref lifecycle; no remote stage is authorized.
- Verify returns the exact reviewed pair only and explicitly states
  `runtime_verified=false`, `source_verified=false`,
  `archive_metadata_verified=false`, `artifact_verified=false`,
  `publication_authorized=false`. Neither compressed metadata nor
  actual source authenticity follows from the native review. Actual
  solver evidence remains the separate fixed bounded reference.
- Independent test reconstructs both original files in isolated
  disposable SHA-1 and SHA-256 repositories, verifies old and new
  hashes and exact tree/contents, branch create/idempotent repeat,
  stage, withdraw/restore, unchanged HEAD/index. Controls cover
  wrong fixed receipt/authority/digest/mode/roster, hidden charts or
  extra tracked files, stale base, missing file and ordinary existing
  guard. Actual hosted/runtime rerun is not needed for this frozen
  local fixture unless separately requested.

The local component is not complete until official targeted Rust,
Clippy and independent exact local lifecycle pass. No broader Helm
manager, installed runtime or full chart artifact publication claim.

## Actual native and independent local lifecycle result

Exact production source `ed617f16`, test candidate
`db78b6e2f09d28aa673bc81d1c812c46a67eb2f152d146be9b934f38829603c4`
was built using official Rust 1.101.0 from a fresh isolated E target.
Nextest **637/637** plus 13 pre-existing skips, targeted Clippy
with `-D warnings` passed. The independent local replay first found a
test-only root snapshot expectation error (the ordinary fixture has
exactly two working-tree files, not zero); correction `6884b1d4`
and same native executable replay passed.

Immutable executable SHA256
`c7a5c3c226080284ed3f817af6b041102c7092234c7ac172e9e48ea5f8f056d0`.
Independent raw result
[fixture](../tests/support/helm_https_local_actual.reference.json)
SHA256 `c1e785094cfc48e04ec0a0659d232a8d04a7dba5fc7d816aa9b7e261a7ab907e`.

For both Git object formats independently derived exact candidate tree
hashes matched the actual typed native branch:

| Format | Tree |
|---|---|
| SHA1 | `16c7f189b565a5019fca2b786a34ada8e7bdc80b` |
| SHA256 | `191af8e6e79a5e4f25e5c104a11bdbba50cd574d75a1a087671b76962f929c65` |

Two create/idempotent retry/withdraw/restore lifecycles, four typed
stage checks, ten ordinary unsupported-scope holds, exact source and
target content, unchanged HEAD/index and exact closed two-file roster
passed. The distinct read-only valid-timestamp case remains valid but
outside the frozen typed local scope. No additional Helm solver or
registry was run for this local comparison; the earlier actual fixed
solver/archives remain independently documented. Every runtime, source,
archive-metadata, artifact, publication and remote flag remains false.
