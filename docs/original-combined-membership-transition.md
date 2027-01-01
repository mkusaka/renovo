# Fixed ordinary current/previous Group transitions

Fixed source and native verification passed. No production behavior change:
existing exact typed candidate/ordinary reconciliation semantics apply.
The fixed independently source-derived all_ready and mixed_age rosters
share exactly 33 ordinary branch names (ESLint15, Pi18), but 13 complete
update collections differ. The existing source pending facts for both
scenarios are independently compared (66 total). Exact aggregate fixture
SHA256 69d444e367e41821d543ac0ea1922b44dde33fd393886260b50c484f643c61a0.

Forward all_ready→mixed_age: 10 ready update intents, 11 unchanged,
12 pending holds (3 with changed membership). Reverse mixed→all_ready:
13 update intents and 20 unchanged. Converged mixed re-observation keeps
21 unchanged and 12 pending hold; converged all-ready all33 unchanged.
Separate ordinary manual-edited existing ready branches and incomplete
readback outcomes retain existing hold semantics. 12 native snapshots
of in-memory previous/current exact source Groups and scoped synthetic
PR heads prepared. No actual SCM/PR operations, artifact execution,
provider/tool/worker/registry/workflow, or authority inference. Remaining
unsupported source groups explicitly held as before. Actual source helper passed 66/66 (exit 0, external 0).
Official stable 1.101.0 jobs1 complete-tree ordinary suite passed 54/54
(20 slow, 0 skipped, run 6e565b94-c7b9-41b8-ab2c-a37bac051be6);
strict lib/bin/test Clippy and debug build passed. Independent 12 native
snapshots / 198 decisions matched all expected counts above. Manual
existing: 2 manual holds, 8 update, 11 unchanged, 12 pending holds;
incomplete readback: all 33 hold_incomplete. Existing same source identity
and previous synthetic head retained. External operations=0.

Verified debug binary SHA256
50f3ea753e41a92a547b8856c36774b96252c5022cf518e8b2fcb57439105102
and reversible gzip SHA256
d53cb33d9beb0990ebf845087178888b2c9591851531ff41d11dd15681e9b68f
(14,752,905 bytes). Decompressed hash and byte-for-byte cmp matched.
Only stopped own compiler target cleaned (656.5 MiB).
