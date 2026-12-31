# Exact original public tree inventory beyond the supplied source fixture

This is a separate actual read-only source acquisition boundary, **not**
a change to the existing fixed seven-file joint corpus or an acceptance
claim for a complete repository. At the already pinned source revisions:

| Repository | Exact commit | Complete tree | Entries / file blobs |
| --- | --- | --- | --- |
| mkusaka/pi-speed-mode | c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879 | 3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4 | 24 / 20 |
| mkusaka/eslint-plugin-with-tsc-error | 8b38fd0dee9bfccf23cf63b02d4911f1bf218955 | b471052086b802c7adeaeaf07ca51b741f07427f | 28 / 20 |

The recursive GitHub Git tree responses were explicitly nontruncated and
bound to the exact commit tree. The
[`original-complete-tree.reference.json`](../fixtures/original-complete-tree.reference.json)
fixture retains only the tree path/mode/type/size/blob identities and
selected additional dependency-related file bytes; SHA-256
`5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989`.
Every supplied seven-file corpus byte string (Pi4, ESLint3) was
independently rehashed with the correct Git blob algorithm (Pi SHA-256,
ESLint SHA-1) and matched the complete source tree, and all 12 newly
retrieved files (six per repository) likewise matched their exact tree
blob identity and independent SHA-256. No repository source or workflow
commands were executed or changed. Public tree inventory is not manager
extraction, registry observation or runtime verification.

Important additional observed literals and ownership boundaries:

* Pi's actual `.node-version` is exactly `24.19.0\n`. In addition to
  previously supplied CI, the tree contains publish and workflow-lint
  workflows, `.pinact.yaml`, `pnpm-workspace.yaml` and `tsconfig.json`.
  Publish repeats three pinned Action declarations and the separate
  Node version-file reference. Workflow-lint contains repeated checkout
  Actions, runner declarations, a pinned zizmor Action and literal
  tool versions with the original custom regex configuration. Source
  extraction and actual matching must be rerun rather than assuming
  the supplied CI's zero regex rows across these other files.
* ESLint's actual `.node-version` is exactly `14.15.0\n`. The
  previously absent build workflow has a checkout Action and runner,
  and `examples/package.json` with its own Yarn lock binds an additional
  dependency-owner scope and a local `file:..` relationship. This is
  a separate nested project, not evidence a root single-manifest
  branch remains valid for the complete tree.
* The complete metadata also lists every remaining public tracked
  filename; only dependency-related missing file bytes have been
  captured here. Further manager-pattern matching, per-file actual
  extraction, duplicate response reuse, nested graph, raw policy effects
  and runtime/worker/SCM comparisons are required. No external registry,
  tool fetching from workflow scripts, CI invocation or actual release
  operation occurred.

The existing supplied-seven-file 30-declaration/103-source-branch proof
retains its original denominator. Further actual source expansion must
use these exact additional files in a separately named fixture and
record changed inventory/branch counts explicitly, not quietly relabel
old evidence as full repository parity.
