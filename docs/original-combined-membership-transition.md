# Fixed ordinary current/previous Group transitions

Source-only verification draft. No production behavior change anticipated:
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
unsupported source groups explicitly held as before. Source and native
actual verification pending.
