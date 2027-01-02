# Ordinary Bun and Yarn single selected leaf regression

The existing paired leaf fixture intentionally contains two direct exact
versions (`demo` and `@org/two`, the latter a scoped development dependency).
Existing pure tests already verify a single selected version with the sibling
unchanged, while the previous ordinary local CLI positive selects both in
SHA1. This distinct positive case runs only the selected runtime dependency
through each existing leaf verify/branch API, retaining the scoped dev leaf
and independently generated exact `files("new", "old")` bytes. Both Git
object formats are required, including exact changed manifest/lock roster,
parent, unchanged original HEAD, index bytes and tree, and idempotent retry.
These are checked-in synthetic archive receipts, not actual registry/worker
observations; no resolver, new runtime, remote operation, production or
coverage policy change. Actual native gate pending its allocated slot.

Actual official stable locked-offline Nextest 14/14 (zero skips, both full
leaf suites), full lib/bin and both tests strict Clippy and debug build
passed on a1b4af03. The new ordinary Bun and Yarn tests each exercised
both Git formats (0.520s and 0.481s); all four new local transactions
verified exact expected bytes, unchanged worktree/HEAD/index, and retry.
Executable SHA256 `50f3ea753e41a92a547b8856c36774b96252c5022cf518e8b2fcb57439105102`,
separate deterministic gzip 14,752,905 bytes SHA256
`d53cb33d9beb0990ebf845087178888b2c9591851531ff41d11dd15681e9b68f`,
restored SHA/cmp and post-own-clean archive SHA exact, 646.9 MiB of own
regenerable compiler output cleaned. No aggregate measurement here.
