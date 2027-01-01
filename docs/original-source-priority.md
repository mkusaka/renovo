# Original ordinary branch processing priority — implementation checkpoint

Status: source-only comparison prepared; no runtime parity or native result has been established for this addition.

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
