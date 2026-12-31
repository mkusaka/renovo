# Original mixed ESLint observed Action: exact official source tree/archive design

This is a read-only source metadata checkpoint. The existing
[observed checkout tag reference](original-eslint-checkout-tag-reference.md)
and actual mixed local literal/component remain distinct. No source archive
body was retrieved, extracted, installed or executed.

The official commit metadata for the existing observed checkout v1
commit `50fbc622fc4ef5163becd7fab6573eac35f8462e` gives tree
`307d33d181251d838b8ef89662c16b05ad6f9b59`, parent
`e8bd1dffb6451bb0d84dbcd3ed059daca1371180`. GitHub reports the commit
verification flag true; this is observed platform metadata, not an
independent cryptographic signature verification. The official
recursive tree metadata is nontruncated, seven rows (two subtrees and
five regular mode 100644 blobs), total 5682 bytes, largest 2832 bytes.
There are no submodule, symlink or executable entries. The exact
observed roster and URLs are preserved in
[tree metadata](../fixtures/original-complete-tree-source/checkout-v1-tree-metadata.reference.json).
The canonical roster SHA256 is
`b80dc5e0706023db032e080b041d6ee73f87f1bfa9e25d976b8feb55ce2bd7dd`;
an independent Git tree-object reconstruction matched both subtree
identities and the root hash using these official path/mode/blob IDs.
That establishes metadata consistency, not file content bytes yet.

An official commit-keyed codeload tar archive HEAD returned HTTP 200,
filename `checkout-50fbc622fc4ef5163becd7fab6573eac35f8462e.tar.gz`.
Its ETag is opaque provider metadata, **not a published independent
SHA256 archive checksum**. No archive body was retrieved. GitHub
generated archive compression/metadata may differ while Git tree
contents remain constant.

After explicit scope confirmation a finite immutable source archive
witness can read the exact commit-keyed codeload archive, bounded to
64 KiB compressed and the complete tiny official blob roster.
Independently compare every exact relative file path, regular file mode,
size, Git blob SHA1 and nested Git tree object SHA1 against the separately
captured official metadata. Admit only the known complete roster,
reject omitted/extra entries and unknown archive type/layout. Read
bytes as inert data, without extracting the archive or interpreting
workflow/code, executing/installing an Action or reading any external
source dependency. Preserve the specific observed archive SHA256
separately alongside verified immutable source tree identity; do not
interpret a generated archive SHA as a publisher-provided checksum.

The existing exact mixed ESLint literal source candidate workflow
SHA256 `c74977821d1628084623e60415bf771bd3cb8b7ec78b1ed6b0d863831f38d640`
pins that same checkout commit. A new source-archive observation may
bind the verified tree/observed archive SHA and this exact workflow
candidate to the existing **distinct** mixed component receipt, while
keeping runtime, worker, actual registry, whole artifact and remote
authority explicitly false. No arbitrary Actions, digest matching
generalization, source runtime or generic branch authority is implied.
If actual archive identity cannot match all independent metadata,
retain the source archive component open.
