# Fixed Bun 1.5.0 private leaf artifact reference

The source probe uses the official fixed npm-distributed Linux x64
Bun executable, version 1.5.0, archive SHA-256
`ad27ca7de655a39872dbc6827bb41cd1bdc321eeeacb6d84861d28908784f7b6`
and pinned executable SHA-256
`323303f7f3d43ff465f76d452a6a3a4a95c1493f76a4441b3f819f9a4e197f63`.
See the [complete pin](../scripts/bun_leaf_private_reference.py).
The [actual captured report](../tests/support/bun_1_5_0_private_leaf.json)
SHA-256 is
`0b49f71f3d1228bd1666d58d767d2cb76e8561f6e4c3f1649d5aa9cf75a76bdd`.

The runner independently verified both tool hashes, mounted runtime,
interpreter, source scripts and existing native comparator read-only in
a separate user/network/mount/PID namespace, verified only private
loopback and no routes, zero effective capabilities, no-new-privileges,
no visible host credential paths or site-packages, and used private
writable scratch. The synthetic registry at
`http://127.0.0.1:18444/` served only generated inert archive metadata.
No package-manager install of package code, lifecycle script, build,
external registry request or real repository was involved.

Actual Bun observations:

- Two original and two new raw text locks used lockfileVersion 2 /
  configVersion 1. Both direct rows carried exact private tarball
  locators and SHA-512 integrities; the unrelated retained row had
  identical bytes/metadata.
- Exact paired update 1.0.0 to 1.1.0 succeeded after changing the
  selected manifest declaration. A mismatched frozen original lock
  returned status 1 and preserved both submitted bytes; frozen target
  repeat returned success with identical lock bytes.
- Range maintenance used an unchanged `^1.0.0` declaration, deleted the
  old lock as the fixed Renovate maintenance path does, then generated
  the target 1.1.0 lock. A frozen repeat preserved the new bytes.
- The four raw locks contained explicit private URI authority, with
  eight synthetic metadata requests and no unexpected request. The
  existing default-registry-only native `verify-bun` returned 1 (no
  candidate) for the actual paired raw lock. No normalization was applied
  or treated as byte parity.

This is actual bounded source/solver evidence, not integrated native
artifact parity. An explicit private-mirror receipt must bind the exact
authority/control, all original and resulting package identities,
integrity values and retained bytes, then independently establish typed
local publication/stage/recovery before calling this lifecycle closed.
Unsupported authorities, workspace/transitive layouts, broader solver
operations and remote publication remain separate.
