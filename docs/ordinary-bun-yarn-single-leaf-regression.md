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
