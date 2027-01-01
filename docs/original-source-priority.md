# Original ordinary branch processing priority — implementation checkpoint

Status: fixed upstream ordinary source comparison passed on all six scenarios. Native production connection and independent comparison are prepared but are **not yet compiled or measured**.

The pinned source `lib/workers/repository/process/extract-update.ts` sorts the
result of `branchifyUpgrades` through `sortBranches` before processing branches.
The raw branch roster is therefore not the actual processing priority. The
ordinary sort helper orders by descending `prPriority`, then its update-type
sequence, then the generated PR title (numeric locale comparison). This work
only evaluates the fixed ordinary non-alert source branches.

The complete-tree source comparison already covers all six baseline source
scenarios, 79 branch records, and 38 represented ordinary npm application
Groups / 57 members. It explicitly retains 41 unrepresented branches. Pi's
fixed policy has an hourly PR limit of two. The current caller-supplied order
can handle this when correct; the default name order cannot assume the source
priority. The first two ready typed Groups by raw branchify order differ from
lexical names in Pi all-ready and mixed-age. The raw order is not proposed as
an implementation substitute. `scripts/original_source_priority_oracle.py`
observes the actual ordinary source sorting, all priority/type/title inputs,
and verifies the entire old witness unchanged once the new observation is removed.

Proposed implementation after actual measurement:

- Bind a fixed known processing order to the existing exact typed source
  observation hash and complete branch roster; reject inconsistent observation
  or incomplete roster instead of assuming alphabetical source priority.
- Derive ranks for desired ordinary Groups only when the existing typed
  source review is present and explicit `pr_creation_order` is absent.
  Pending or unrepresented branches remain held under the existing checks.
  Reconciliation decisions remain canonical by name in output, even though
  quota uses source priority; established caller-supplied order and source-less
  lifecycle behavior remain unchanged.
- Demonstrate Pi hourly limit 2 and remaining capacity boundaries in all-ready
  and mixed-age with the same fixed source data, alongside ESLint unlimited
  and existing update/rebase/dashboard behavior. Compare automatic source
  order with the independently measured explicit source order through the
  existing intent evaluator. No new SCM or issue operation is performed.
- All 41 currently unrepresented source branches stay visible in the existing
  summary; only the 38 represented ordinary Groups can participate in this
  scoped intent. This cannot establish whole-repository quota or live SCM
  parity. No worker/runtime/registry/artifact or remote operation is implied.

## Fixed upstream evidence

The actual fixed source replay passed all 79 branch records with the entire
previous source witness unchanged, with 38 ordinary app Groups and 41 held
unrepresented branches. The source reference bytes SHA-256 is
`63448f75c7b5b2dbbd6a7fe6f4d573fd024c570682addd1a44c62355cafea8fd`
(`fixtures/original-complete-tree-source/branch-priority.reference.json`).
The first attempt reached both Node source results, but the wrapper tried
to serialize Python sets when comparing branch membership and exited 1.
After comparing sorted JSON sequences instead, the same scope and unchanged
expectations passed. No hosted or platform operation was performed.

The measured Pi all-ready and mixed-age first two **represented ready**
Groups are `renovate/pin-dependencies` then
`renovate/npm-non-major-development-dependencies`. These differ from default
lexical admission. The complete source order also places an unrepresented
replacement ahead of them in both cases, so scoped adoption is not a claim
of complete repository admission parity. ESLint has no hourly quota; its
actual priority starts `renovate/definitelytyped`,
`renovate/major-definitelytyped` in both advanced scenarios.

Native fixed data is adjacent to source (`source_priority_data.json`), SHA-256
`cce63dccf850f85d355fbab6770fd34220d7b8e0042a3df47f18c799f09898b0`.
The independent comparison reads the measured source reference and checks
all six scenarios and hourly usage 0/1/2, comparing automatic intent to the
source explicit order plus independent expected ready/pending/quota classes.
The added frozen Rust ordinary positive test fixes Pi's exact order and
quota choices; previous explicit and legacy tests are unchanged.

The first native compile succeeded, and the initial ordinary regression found
an unnecessary new `source_priority` response field. It was removed from the
public report; the priority remains an internal ranking of the existing typed
response. Previous wire shape, actual ordinary decisions, and fixed tests
are not modified. Native re-test remains pending.
