# Original supplied-source joint review (draft)

Base `1ba9f263feba2486458ba5f2c7b34d7b848e303e131769d958b1b491ecc0a178`; pinned source `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. This is **source draft only**, not an accepted native comparison.

- Exact original supplied source fixture inventory: 17 ESLint rows, 13 Pi rows, 28 lookup-eligible and two explicit workflow extraction skips. This does not claim a complete repository listing.
- One common typed response per datasource/package, shared across its declarations, one clock and trusted reviewed limits, explicit missing/stale/future/unobserved response/source hold. Response normalization retains ordered raw release rows. Artifact and execution authority always false.
- Internal typed adapters feed existing ordinary npm/raw pin, peer+engine, packageManager, maintenance and GitHub Actions finite source stages; no caller-supplied stage reports. Joint reconstruction preserves original extraction order and branch first appearance; known same-declaration pin/nonmajor and action ordinary/digest precedence, then ready/pending pruning; unknown cross-lane collision is incomplete.
- Fixed source cache from actual frozen reference: 10 scenarios over 2 original fixtures; 120 unique package responses (140 eligible declaration observations), 221 flattened, 103 branches, 195 retained, 26 drops. Python payload generation reproduced 120; independent lightweight reconstruction of frozen source branch values, names, flags, pending and Node source constraints had no differences. These are **source-only** observations.
- Candidate native comparator: `scripts/original_joint_source_native_oracle.py`, compares full inventory/flattened/branches/drops and 16 negative/ordering/trust controls. Python AST checked, payload dry-run passed, three native branch membership/hold unit tests authored; native gate pending. Rust compile, Clippy, targeted suite, actual CLI comparison, compatibility regression and proof are not claimed.
- Typed literal preview separate branch eee9888: existing cached CLI frozen source/native actual diff0 68 branch previews, 153 literals, 20 old byte controls, 4 negative controls. Separate exact resumed Ohm native gate 611/611 +13 environmental skips, fmt and Clippy pass; fixed preview docs commit `77c3a35f7044b892746742a249c57e9eb564f36649a0f3482624482702b089d0` now cherry-picked. The joint membership gate requests ordinary previews false; composing these previews into the whole report remains a distinct follow-on.
- Remaining: full original config/effects and source/runtime/provider authenticity, whole-repository discovery, actual artifact/runtime/lock/tool/restore and SCM authority remain separate and are not completed by this review.

## First native gate and exact lock correction (2026-12-31 UTC)

- Initial candidate `c6831fc779e05bdae15554afa8d81aefe9a0df1eb249717b33bd2ed1d44dc687`: Ohm fmt, targeted Nextest 655/655 +13 skips, Clippy -D warnings passed. Candidate binary SHA `76bf1a2e2d0ba4c35374427e20af44811cfd32c2cd68029cff2252f43b96052b`.
- Actual source/native ESLint all five cases exact: 124 flattened, 52 branches, 112 retained, 12 drops. Pi current-only whole-joint rejected before complete result; isolated PM, peer-engine, Action/skip and maintenance from the same common payload each completed true. Static cause: validated pnpm exact spec=locked base is not emitted into ranged lock index; new joint inventory incorrectly required range map label for exact dependencies. Narrow existing ordinary-stage fallback after validated graph, plus Python sorted-set comparator repair, in `6234e96b9f3b37bc675ee6b9331cee76137c424186ba348d967608b847b0a586`. Pending corrected native gate, all 10 cases and negative controls: no whole-joint parity claim.

## Final supplied-source joint native gate (2026-12-31 UTC)

- Exact corrected source commit `cc8af7ce8dc3fe397e4e575da93215544d8655990c7f25e333600ee6124a6983`. After exact stable locked fallback, diagnostic `676dd272` identified that the existing range visitor also emits packageManager. Source npm order is engines before packageManager, so the exact Pi declaration is recognized but emitted only once, after the engine. No broader matching/profile weakening. Safe new joint CLI diagnostics use static stage names.
- Exact Ohm native re-verification: fmt and targeted Nextest 655/655 passed, 13 skips; matching Clippy -D warnings passed. Native CLI SHA-256 `1b1eac9c5951fe234eac58ad97de8b87266e7d20ed3e82e2752f91d2554418a3`. Immutable copy and post-test target binary have identical SHA.
- Frozen actual reference versus final local native CLI: 10 scenario comparisons, all 30 extracted declaration identities (28 eligible +2 explicit skips), 120 common unique response observations, 221 flattened, 103 branches, 195 retained, 26 drops, **zero differences**; 16 duplicate/unknown/skip/basis/workflow/runtime/missing/stale/future/unobserved/source absence/order/raw-order/trust controls passed. CLI comparator `scripts/original_joint_source_native_oracle.py`. Source model SHA-256 `38d4eb2854d3997393f503592135f5984ff29dfaced65160ec6d1059fe66ee3e` unchanged.
- **Scope is the original supplied seven files only.** Independent exact complete-tree inventory identifies additional dependency-relevant files in both actual repositories (additional workflow(s), .node-version, examples package/lock, pnpm workspace marker etc.). Those require separate source discovery and candidate/branch/policy comparison; no whole-repository support claim. All registry verification, artifact/runtime/lock/worker/SCM execution authority false. Additional formal models are bounded/abstract, not direct proofs of the whole branch parser/map/serde or actual registry.

## Ordinary Rust regression on the original supplied profiles

The Rust suite now exercises `inspect-best-practices-original-source-joint`
directly. The recorded inputs cover exactly three ESLint files and four
Pi files. They are not the later complete trees: the Pi runner and tool
input retain their two explicit extraction skips without a catalog lookup.
One response supplies all declarations of the same datasource/package.

| Profile, five scenarios each | Responses | Flattened | Branches | Retained | Discarded |
| --- | ---: | ---: | ---: | ---: | ---: |
| ESLint | 70 | 124 | 52 | 112 | 12 |
| Pi | 50 | 97 | 51 | 83 | 14 |

The tests match every inventory field in the earlier source capture,
response identity, URL and observed age. They compare the full ordered
candidate and branch lists by canonical JSON SHA-256, reconstruct the
source members from the returned indices, check all drop winners and
discarded identities, and account for every index exactly once. A passed
review does not authorize a branch, merge, package worker or registry request.

The fixture converter reads the [existing supplied source capture](original-full-lifecycle-source.md)
with SHA-256 `3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da`.
It uses the previous payload builder and the unchanged original profile
strings; no expected candidate, order, or hash comes from Renovo. The
fixed source observations use synthetic catalog rows, not live releases.
When the matching `json.dumps(shared).encode()` snapshot is available:

```sh
python3 -B scripts/original_joint_source_test_fixture.py "$SOURCE_JSON" | cmp - tests/support/original_joint_source_cases.json
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features --test original_joint_source --no-fail-fast --test-threads 2
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

Local source `d9416b2f65ce03cec09d5a1084a83075536ac0de9a9abd732f108b172d5e0b6f`
shares production tree `6fcc73b2cf080918a47265c1f46da35e0277c6fabf0edd2e7deb628d1b3b2df1`
with `ded28606335a2e8aa3d10a3cff1351098497e727d7d330cdf7d94d637eb79f18`.
2027-01-01T23:24:00Z to 2027-01-01T23:30:42Z on rustc 1.101.0 (4fe83d837 2026-12-22):
fixture replay byte-equal, formatting passed, both tests passed (zero
skipped), strict all-target Clippy passed. Aggregate coverage was not
measured by this targeted check.

- Fixture SHA-256: `820b47f286f98765eb9532a2c1238ea04536394d46325fef0cd0d928f54024e8`.
- Input hash list SHA-256: `b1e997896889f84966684a616d62112a301ca9e4f05cc9e21408bf90384ffe72`.
- Nextest log SHA-256: `f4c7e8982a8f6a3ab011c6faead74dfe8a59d6adb4d875b0f94358ce733256c3`.
- Clippy log SHA-256: `8b7af3a86b6a407dec45828a885f3118551b5ff3df13962ef6f336c43f07a4d4`.
