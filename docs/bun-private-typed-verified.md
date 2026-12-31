# Fixed Bun private mirror source-to-typed local artifact replay

Actual independent ordinary-function verification on production
`efb89fe4815d87a1513778348eb5645fd31854b2cc2e78f469c141289abd5010`.
Official Nextest: **641/641 passed**, 14 existing documented skips
(library, Bun graph/leaf/mirror, Cargo lock-only, ordinary Git,
verified group, npm/Yarn lock-only and Node pending). Targeted official
Clippy denied warnings and passed; formatting and source diff checks passed.

Exact native executable SHA-256
`6d7c9db3fc19b66acf92723add1b9af0a5645eb198c8ef0af4eb48dab8d07f96`.
Mirror production source SHA-256
`b9b9b5ab65c8e7268955f602e1dce22a6f8e4451bf749de1227acc5287bf4a84`.
The [actual typed raw source report](../tests/support/bun_1_5_0_private_typed.json)
is byte-hashed
`0bcd577f153f4be2a0d6ce6c35c87ccdb595902a9c099aeac027714d82770905`.

The pinned official Bun 1.5.0 executable ran in the verified private
loopback-only namespace with read-only runtime/Python/native/script
mounts, no host paths/credentials or routes, no lifecycle script,
package installation or build, and exact synthetic metadata archives.
The source pair and maintenance locks matched the previously frozen
raw fixture, including version 2/configuration version 1, explicit
private tarball locators, complete integrity fields, stable retained
row, exact stale paired frozen rejection and two frozen byte-identical
repeats; only eight synthetic metadata requests occurred. No URI was
normalized. The preceding default-registry-only native command still
correctly declined the actual private lock.

The new native receipt path consumed the same actual generated archive
roster in both paired exact and range-compatible maintenance modes and
two Git object formats. All **4 local branches, 4 typed stage checks,
4 typed restores and 12 invalid/incomplete receipt rejections** passed.
Candidate manifest and lock bytes were exact; maintenance preserved the
original manifest. The explicit private registry control, unrelated
files, checkout and HEAD remained unchanged. Exact recovery and
idempotent branch retry were verified; no remote publication was
authorized. This closes the bounded actual private-mirror typed leaflet
route, not general Bun lock generation, wider graph layouts, production
registry authority, or the full AC-08/09 gates.
