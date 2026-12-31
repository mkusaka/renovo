# Original raw dev pin and ordinary replace: source-stage evidence

The initial evidence is **source-only** on the exact original public raw profiles,
not the existing reviewed `node-locked-pin` extension, not a native full
lookup, and not a branch/artifact action. The pinned upstream source
revision is `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

`lookup/index.ts` resolves the current release from the original range and
locked value, generates a separate `pin` update for a non-exact value,
then uses `replace` for ordinary updates. The source's current release
may be a sole satisfying release instead of the installed lock (including
if the installed release is absent from the finite catalog). Filtering,
bucketing and age validation use this **lookup current**. `generateUpdate`
uses `lockedVersion ?? currentVersion` separately when generating the
ordinary manifest value and final update type. At the end the reported
`currentVersion` and `fixedVersion` are the installed lock when present.
`stripNoopUpdates` removes ordinary same-value candidates unless another
explicit source mutation (for example `isLockfileUpdate`) is present.
An unchanged manifest under replace is not automatically lock-only.

The fixture runs the actual pinned `lookupUpdates` with a strictly local
synthetic `NpmDatasource.getReleases` response (the pinned source test
style of replacing the datasource method), dark network permission and
memory-cache reset for each lookup. It independently replays the actual
current/range/age/filter/bucket/generate/no-op helpers to check intermediate
and final rows. Source metadata is reused only as a finite synthetic
candidate context from the exact current public observed source fixture;
no registry was queried, archive fetched or package executed.

## Measured stage differences

2026-12-31 UTC: 2 original profiles, 5 actual root dev declarations,
29 synthetic finite scenarios, exactly 29 actual intercepted full source
lookup calls and 53 actual filtered release age checks. 29 separate pin candidates. The lookup current differs from
the observed lock in **7** rows. 38 generated ordinary candidates become
35 final ordinary updates; 3 unchanged-manifest rows are stripped. In
5 final ordinary rows the new literal **range floor** differs from the
selected target release. No ordinary row has the explicit source
`isLockfileUpdate` flag. The tested final update types match the bucket
classification in these 29 scenarios, but the source passes distinct
lookup and installed values to the respective computations.

- Pi `@types/node`, raw `^26.6.11` installed `26.6.12`: a sole catalog
  release at `26.6.11` generates a pin to `26.6.11`, while final reported
  current remains `26.6.12`. A sole future satisfying `26.6.13` similarly
  changes the raw pin but not the observed installed version. A pending
  higher minor leaves ordinary target `26.6.13` with manifest `^26.6.12`.
- Pi `@earendil-works/pi-coding-agent`, raw `^1.8.0` installed `1.11.0`:
  ordinary eligible `1.12.0` produces `^1.11.0`, not `^1.12.0`. A sole
  floor `1.8.0` generates a raw pin below the actual installed version.
- Pi TypeScript raw `^7.0.2` installed `7.1.2`: ordinary target `7.1.3`
  can produce `^7.1.2`; a sole floor or a sole future range release can
  also change the raw pin independently.
- ESLint raw `^7.27.0` installed `7.27.0`: non-major target `7.28.0`
  generates `^7.27.0`, then disappears from final updates because the
  manifest is unchanged and the source did not mark it lockfile-only.
- ESLint `@types/estree` raw `^0.0.47` is a zero-major boundary: caret
  admits no advancing patch within this exact zero-prefix range, but an
  ordinary next bucket can still propose a different range under replace.

## Independent native review boundary

Do not pass these rows through the existing ordinary `Update.next ==
reviewed target with unchanged operator` validator. Its current verified
patch/non-major composition assumes manifest value and selected release
identity agree. Preserve a separate raw transition type tied to the
original `ReviewBasis`, exact raw declaration, verified actual lock graph,
source observation and finite release timestamp context:

- `declared_current`, `actual_locked`, `lookup_current`, `reported_current`,
  and configured versus ordinary effective range strategy;
- pin intent: source proposed pin value, exact pinned release, age-exempt
  status and whether it agrees with the independently verified lock;
- per source bucket: raw current classification, selected release,
  final ordinary update type, proposed literal manifest value, timestamp
  eligibility/pending releases, explicit source lockfile-update flag,
  intermediate versus final no-op retention;
- independent summaries for pin/current conflict and distinct manifest
  floor/target identity; a conflicting raw pin may be reported for parity,
  never promoted into an installed-lock review or approved pin;
- every output read-only, no branch, worker, manifest rewrite or external
  operation. Scope and rule completeness remain distinct from this raw
  range-transition evidence.

The next implementation can validate a narrowly accepted caret grammar and
source replace tuple rules against these measured outputs. A full
`update-lockfile` strategy, peer widening, tilde/codename cases, aliases,
custom external metadata and artifact authorization remain separately
classified; do not infer them from these pin/replace observations.


The dedicated candidate CLI `inspect-best-practices-raw-pin-stage` accepts
`{schema:1,profile,observed}` using the same byte-bound `ReviewBasis` and
`Observed` records as the composite inspection, but no trusted operation
policy or supplied desired group. Named observations are an explicit finite
subset of ordinary root `devDependencies`, with canonical stable caret
requirements and the actual verified direct graph. No other range or
version syntax is admitted. Unlike a reviewed installed-lock update, this
stage does not require the raw lookup current to equal the installed lock
or appear in the supplied finite catalog; those differences are its subject.
`lookup_conflicts_installed_lock`, `lookup_current_in_finite_catalog`,
`pin.conflicts_installed_lock` and the immutable reported lock expose them.
A conflicting source proposal is never converted into installed identity.

Every ordinary candidate records its raw range/current-stage kind, its
selected release and strict publication-age pending state separately. The
source's stable raw Node rule is recognized only for exact npm dev
`@types/node` in this raw-stage lane; neither the ordinary composite nor
other versioning gets a new exception. Pre/source rule applicability uses
no update type, so UpdateType-only selectors do not become prematurely
matched. The exact pinned full arrays and their default bucket separation
are checked before stage admission. The pinned pin age-exemption rule includes a PR-body warning: its
`prBodyNotes` stays unmodeled presentation, not a candidate hold or an
approval to bypass age checks. Unknown candidate-affecting rules or
missing observation coverage hold the stage rather than synthesize a
replacement. All source-context status and rule coverage remains explicit.

The non-major and major intermediate rows retain both raw bucket
classification and final classification from actual installed current,
`release`, `manifest_value`, `range_floor_target_equal`,
`explicit_lockfile_update`, `pending`, `pending_versions` and
`survives_noop`. `final_ordinary_indices` refer to retained rows rather
than inventing a second unrelated group. Every pin, ordinary row and
outer report is `executable:false`; no group name, executable patch or
worker authorization is emitted. `finite_named_raw_stage_complete` means
only those supplied finite source-stage observations were modeled; it
can coexist with a raw pin conflict and is not permission to apply it.

An independent closed-form arithmetic fixture also matched every one
of the 29 actual source stage rows: caret membership/current resolution,
replacement-floor formula, source bucket and strict age selection. This
adds a separate source control, not a native result. Native parity is independently verified below using the actual
29 source lookup rows, the two separate kinds of current identity,
intermediate versus final no-op membership, range floor versus release,
and negative scope/metadata/lock controls. The existing ordinary composite
and reviewed `node-locked-pin` extension keep their own verified contracts.

## Native verification evidence

2026-12-31 UTC, final combined Ohm executable: 584/584 targeted nextest
passed (13 existing environment skips) and Clippy `-D warnings` passed the
same library/binary/integration targets. Independently fixed source versus
native raw stage: **29/29** actual lookup stage rows, all **53** source
filtered candidate age/pending checks, **20** negative/refusal controls;
zero differences. The previously measured source distinctions are retained
exactly: 29 distinct pin intents, 7 raw lookup/installed conflicts, 38
intermediate ordinary rows and 35 surviving final ordinary rows, 3 same
literal-value no-op removals, 5 surviving target/range-floor mismatches, and
zero explicit lockfile-only flags. No pin or ordinary candidate is
executable. The old patch and new mixed non-major native/source comparisons
also independently passed on the same final build (10 scenarios each,
14/16 selected members respectively, 28/10 negative controls); neither
path silently gained the raw Node source rule exception.

Source-driver tests of basis, source metadata fixture tamper and exact
actual-lock identity 3/3 passed. The raw source catalog/graph remained
bound to the exact original profiles. The pin PR-body warning is explicitly
unmodeled presentation; it is not interpreted as a candidate-affecting
rule or approval. Missing or held raw stages do not populate a source final
reported current merely because an installed lock is known. No live
network, provider, worker, branch or artifact change was run.

Pure production `raw_pin/condition.rs` source SHA-256:
`e6292bfc17381f6dbc915ed5252b802a2af47de35e1ecd785987ea239f0709f5`.
Follow-up Kani/Verus proof properties are tracked separately; the actual
source/native differential above is not an assertion of formal proof.

## Opt-in explicit raw source metadata (whole fixed root caret scope)

The separate raw-pin stage now accepts the **same** optional
`source_catalog` shape as the ordinary source metadata mode. It verifies
same-basis observation and freshness policy, raw source identity, exact
legacy stable projection, latest present/absent/unobserved, publication
and deprecation/stability fields, and ordered raw release records. The
legacy stage remains the default, with unchanged response shape and bytes.
The full raw source review is returned with each explicit declaration,
including the difference between its raw current and independently
observed installed lock. The raw pin lane is specifically allowed to
report a verified canonical stable source-current conflict; the ordinary
installed-lock stage is not changed. It **never** admits an advancing
prerelease into the existing canonical stable raw replace algorithm,
including a conflicting raw current with an admitted prerelease. Stale,
unknown, mismatched, missing or unsupported evidence holds or rejects; no
pin or ordinary preview is derived from a withheld explicit metadata row.

Unlike feeding a prefiltered list to the old raw stage, the full observed
catalog is retained and checked first. Actual raw-current resolution and
admitted source metadata rows feed the existing age/bucket/replace/no-op
projection. The selected release and proposed literal floor remain
separate; source lockfile update flags and artifact/provider authority
are not inferred. This is an independently reviewed raw stage, not whole
branch grouping or combined runtime/artifact completeness.

The fixed original joint source oracle documents all 14 root caret dev
identities (11 ESLint, 3 Pi), all 10 simultaneous finite source scenarios,
and the source's actual full lookup and branch outcomes. An independent
native comparator is prepared for those **70 raw pin lookups / 70 pins /
61 final ordinary lookups (0 raw-current conflicts in the joint finite
catalog)** and the
older **29 raw-source rows /7 actual raw-current conflicts**, with explicit
freshness/latest/deprecation, missing metadata, admitted prerelease,
conflict+prerelease, source-basis and raw-order controls. Existing
immutable legacy raw-pin response bytes are checked rather than assuming
new metadata processing preserves the old mode.

```sh
python3 -B scripts/original_full_raw_pin_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json --binary target/debug/renovo --old-binary OLD_VERIFIED_RENOVO
```

Exact Ohm 1.100.0-18 targeted Nextest on 2026-12-31 passed
**606/606 +13 environment-dependent skips**; Clippy `-D warnings` passed.
Actual pinned source/native opt-in comparison: **70 source rows /70 pins /
61 ordinary /137 admitted filters /0 joint raw-current conflicts**, the
prior 29 actual source rows and 7 independently observed raw-current
conflicts, 20 negative/identity controls, 4 exact older legacy response
byte checks, **zero differences**. The new production getter unit covers
conflict+admitted prerelease and stale/unknown presence separately.
Immutable checked binary SHA-256
`9ce02df4b42bd4d57bec5b863123425a9a0ee946fb4f0152b1350a96e169cea2`.
Actual joint source-only evidence is in `docs/original-full-lifecycle-source.md`;
native whole-source branch membership and the independent runtime/lock
artifact/worker/SCM authority boundaries remain open.

The same immutable explicit raw-source binary separately passed the full
prior default raw-pin source comparison (29 rows, 7 current conflicts,
53 source candidate checks, 35 final ordinary updates, 20 negative
controls) and prior explicit ordinary source catalog (247/428/35+1 hold/
87 member rows, 28 controls and 6 older exact bytes), with no prior behavior
weakened.
