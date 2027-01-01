# Exact original ordinary source group merge intent

Status: source-only implementation prepared; native compilation and independent comparison are pending.

The existing ordinary complete source candidate review validates the exact
original observation, retained member identities and Group current/target
values. It previously carried source automerge/platform/mode metadata in its
candidate proposals but the lifecycle caller had to separately provide a
manual `group_merge_intents` observation. This addition connects the same
sealed source members to the existing read-only intent fold. It does not
perform a merge, rebase, PR update, or any other external operation.

The already measured full source witness has SHA-256
`271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859`.
The exact ordinary app review covers 38 Groups / 57 retained members across
six scenarios. `scripts/freeze_original_source_merge_intents.py` independently
joins each retained source member to the uniquely matching flattened source
row and compares the branch merge flags. All 57 have exactly one matching
row. ESLint: 25 groups / 31 members, source `automerge=false`, platform true,
PR mode. Pi: 13 groups / 26 members, source true, platform false, PR mode.
The independently derived fixture SHA-256 is
`f3643751df1b966bcc9f2699b2885788c1810706e8d2b9bae162bf5328387495`.
The data is stored adjacent to source; previous source fixtures are unchanged.

The opt-in top-level `source_group_merge_intents` observes source flags only
when the existing `source_internal_checks` is independently reviewed and
complete. It is mutually exclusive with the existing explicit group or
repository merge observation. The exact Group including ordered current and
target values selects the native per-member flags; the fixed source member
flags must agree before calling the existing all-member fold. The independent
trusted `policy.automerge` remains mandatory for any positive request. An
unrepresented or stale Group is not interpreted as a member opt-out, nor as
an authorization; its existing source checks hold the operation. All 41
unrepresented branches remain visible in the previous source summary.

Existing source-less/explicit behavior and response wire remain unchanged
when this optional input is absent. The existing source-auto rebase opt-in
can consume the same merge intent only with all the original trusted source
scope and checked branch observations, unchanged. No new authority or
execution path is added.

The independent native comparator is prepared for all six scenarios under
trusted policy false/true (12 snapshots), with explicit previous member
observations as the comparator; independent expected status from source
flags; three previously measured stale membership groups; and two existing
source-auto rebase ordinary cases using the exact common-current Groups. The
new Rust positive test uses the two actual common-current source Groups under
both trusted policy choices. No new external or source runtime probe is
required. This is not whole-original repository artifact or live SCM parity.
