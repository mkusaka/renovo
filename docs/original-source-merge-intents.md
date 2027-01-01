# Exact original ordinary source group merge intent

Status: exact source-derived fixed data, native compilation, ordinary regressions and independent intent comparison passed. Whole-original artifact and live SCM parity remain unverified.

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

## Actual ordinary native verification

Fixed source data was re-derived from the independently preserved branch
witness and compared byte-for-byte. The first fixture verification wrapper
called the JSON helper on raw bytes; replacing that comparison with exact
byte equality corrected the wrapper; the data and original expectations
are unchanged.

Verified exact production commit
`dd55101f94589c1fab7d3c3b7fccc1a2b3a7f55e3afbeeaf158893fede71ba63`:

- Native ordinary original integration nextest 35/35; three slow; zero skip.
- Strict Clippy and debug build passed.
- Independent existing/derived intent CLI comparison: 12 snapshots, 114
  member observations (57 twice under independent trusted false/true),
  13 requested source-mode intents, 13 disabled by trusted policy, 50
  member opt-out. All 14 pending cases remain held.
- Three actual stale previous Group identities under the mixed-age
  source remain held with no fabricated merge intent.
- Two exact existing PR **intent** cases use the retained common-current
  member source flags instead of duplicate manual flags, and match the
  previous explicit source-auto rebase result exactly.
- Zero external operations; all 41 currently unrepresented source branches
  remain explicit.

The new immutable binary was preserved as deterministic gzip-only archive
(13,788,335 bytes) SHA-256
`b909377ad51994f7c41c3f2cb8d74637c82e44c0bfc8528e8f7910f686994030`.
Decompressed binary SHA-256
`7edcef17f68199b7870b2d78e7c7f8b9e15f1cb30f3df56627b59899269081ba`;
`gzip -dc | cmp` against the independently tested binary succeeded. Only
this run's private stopped compiler outputs were cleaned (604.0 MiB).
Existing preserved raw binaries and source evidence were untouched.
