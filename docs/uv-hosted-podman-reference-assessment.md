# Hosted UV local schema reference: formally supported isolation assessment

Actual Reference119 fixed diagnostic is
`namespace_unavailable/status=1` at the already existing
`unshare -Urn ... --version` preflight, before any solver. No further
retry of that same unavailable hosted path is intended. Existing local
private UV actual and typed evidence are separate and remain valid;
they do not establish hosted environment support.

The existing [offline OCI worker](../src/sandbox.rs) is a formally
supported project isolation mechanism, not a host restriction workaround.
Its rootless cgroup-v2 policy, preloaded exact image, no external
network, read-only root, only writable disposable temporary storage,
unprivileged user, private namespaces, bounded process/memory/time
limits and no host filesystem bind are compatible in principle with
the **file-only, no-registry, no-install, no-build** UV local schema
fixture. Existing hosted ordinary npm/Cargo/Bundler workers demonstrate
that mechanism for their separately provisioned images. They do not
provide the exact UV/Python runtime.

The current fixed official uv wheel SHA
`58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28`,
uv binary SHA
`47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4`,
version 0.13.15, and exact six inert wheel inputs are explicit.
The local schema raw capture
`50db5a3df768dc7a155ad5569549626eb8c7f4f26f72d0eaebd4438608ab8967`
records exact raw manifests/lock files and the network namespace, but
does not identify full Python runtime bytes. Its typed local pair
attestation claims Python 3.12.16 while the existing wrapper's major
minor preflight is 3.12. The separate private HTTPS evidence
independently records Python 3.12.16 executable SHA
`ffa91f4fb142089dcfe1b2b874ce8641ef1a6f55c2505b8a81ca687ed7b8e796`.
No matching verified Python OCI runtime was found among the existing
preloaded Node/Rust/Ruby image identities. No full original Python
tree digest is established. Therefore no claim of exact same Python
runtime or successful hosted UV run can be made now.

A future separately authorized explicit Podman reference mode would
require operator-provisioned exact Python 3.12.16/runtime files and
identity, or an explicitly different fixed Python image labeled as a
separate reference. Verify exact preloaded image ID and digest,
complete interpreter/runtime identities and exact uv binary/wheel
before admission. Prepare only the fixed synthetic fixture and tool
files using the already supported offline image/fixture mechanism.
Use existing full rootless worker policy and exact bounded fixture
code; validate actual read-only/no-route/no-host-bind runtime
preflight and return bounded structured actual evidence. The original
host-unshare comparison remains unavailable, not an automatic
fallback. Native read-only pair comparison separately verifies the
returned exact lock bytes/receipts. Its file-only lock does not bind
hashes or sizes into the lock; no public registry or actual archive
source provenance follows. If the necessary exact pinned runtime or
supported worker policy is not available, retain the open hosted
ordinary gap. No actual mode was implemented or run by this assessment.

Current decision: existing hosted conditions remain unachieved. No
new environment provisioning, alternate mode implementation or
permission request will be undertaken for this gap at this time.
