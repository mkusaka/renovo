# Old C generated dependency cache reclamation

Before native gate, workspace capacity was 32,108 KiB. Read-only verified
the old C dedicated ignored target/debug/build cache (old C source head
493e114dc13fdc2ee375778152afd770907ab2aa4e858270cfbcfaf137934940, clean).
A confirmed no active host process used that target and all other active
compiler targets were different. Exactly 242 locked registry dependency
compiler outputs (85 .rlib / 157 .rmeta) matched the per-file manifest.
Each was a regular unlinked-sharing file (nlink 1), matching relative
path, type, size, inode, allocated blocks, SHA256, exact own source
dep-info path/hash and fingerprint presence. All six .so files,
renovo output, other unknown/provenance/raw/source and metadata were
excluded. No directory removal.

Persisted manifest: old-c-generated-dependency-cache-manifest.json
(115,393 bytes), SHA256
0dc156b5e6b0e3cf814bab2f4f11672993fe469cbd97978abe05befb1d76bd46.
The manifest hash and each selected file were rechecked before individual
unlink; same SHA after. Allocated reclaimed bytes 179,707,904
(171.38 MiB). Actual workspace free increase 175,496 KiB,
to 207,604 KiB. Other generated compiler metadata and all prior
immutable evidence/source left unchanged. Old C Git worktree remained clean.
