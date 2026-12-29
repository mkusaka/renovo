# Full-width blocked retry in three transitions

The one-shot arbitrary-size proof exceeded the local 1,950,000 KiB
virtual memory limit. A split after the first refund still exceeded that
limit. Three smaller Kani harnesses verified the sequential operations
below. They keep the same numeric domain and assertions as the full-width
attempt. The [fixed case](retry.rs) remains a separate end-to-end check.

Let `C` be capacity, `H` the retained reservation, `R` the reservation to
refund and `Q` the waiting request. Select arbitrary unsigned 64-bit values
satisfying all of the following.

- `0 < H < C < u64::MAX`. The largest integer must be strictly oversized.
- `0 < R <= C - H`. Initially `C - H - R` is available, possibly zero.
- `C - H - R < Q <= C - H`. The request is initially blocked and must fit
  after the refund. Both exact and partial fits are included.

## Composition

1. [First admission](retry_first.rs) creates a production scheduler and
   two valid permits sharing its counter. The real enqueue succeeds, the
   dispatch attempt returns no permit, and the queue still holds exactly
   one job of size `Q`. Capacity, free space, both reservations and their
   counter identities remain intact.
2. [Rejection and release](retry_release.rs) reconstructs that abstract
   state. Enqueuing `u64::MAX` fails with one pending job and the balance
   unchanged. Dropping the designated permit leaves `C - H` available.
   The queue still holds exactly the original request, and the surviving
   permit reserves `H` against the same counter. The proof checks
   `0 < Q <= available`, establishing the next admission condition.
3. [Retry and release](retry_finish.rs) admits any state with
   `0 < H < C` and `0 < Q <= C - H`. This includes every handoff from
   step 2. It recreates the pending job using one enqueue into a fresh
   queue and checks the balance and single head before retrying dispatch.
   Dispatch succeeds and leaves zero pending jobs and `C - H - Q` free.
   An arbitrary Boolean chooses the next release. Both orders restore
   exactly `C` minus the remaining reservation, then all of `C`.

This composition is a manual argument over the checked handoffs. The
three solver calls do not transfer a live allocation. Step 2 uses a
single-element deque, whose spare capacity may differ from step 1.
The production oversized check returns before accessing the deque.
The subsequent refund only touches the shared counter. Step 3 recreates
the original one-enqueue layout. This reasoning depends on those source
properties. Revisit it if admission or queue representation changes.
The proofs assume two initially valid permits and exclude concurrent
interleavings, failures to allocate and reachability of the initial state.
The scheduler carries unit payloads. No worker code runs in this model.

## Reproduction and results

Use the standalone toolchain pinned in [kani.sh](kani.sh) on Linux x86-64.
This replay appends each private-state harness to the unmodified production
module. Run from the repository root with `rustc`, mold and `kani-driver`
on the appropriate tool paths.

```bash
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
for name in retry_first retry_release retry_finish; do
    { echo '#![forbid(unsafe_code)]'; cat src/budget.rs; echo; cat "verification/$name.rs"; } > "$work/$name.rs"
    sha256sum "$work/$name.rs"
    rustc --edition 2024 --test -C link-arg=-fuse-ld=mold "$work/$name.rs" -o "$work/test"
    "$work/test" --test-threads=1
    (ulimit -v 1950000; timeout --kill-after=5s 240s kani-driver "$work/$name.rs" --harness "$name" --exact --output-format regular)
done
```

Local results on 2026-12-29 used Kani 0.69.0, CBMC 6.11.0, the default
solver and unwind 2. All three harnesses completed successfully. Ohm Rust
and mold passed the concrete edge cases and scheduler unit tests for
each composed source.

| Harness | Failed checks | Unreachable | Verification time |
|---|---:|---:|---:|
| retry_first | 0 of 867 | 15 | 24.22 s |
| retry_release | 0 of 770 | 17 | 13.71 s |
| retry_finish | 0 of 840 | 16 | 27.12 s |

Composed source SHA-256 values in table order follow.

```text
e61be11855aaa07f3482af4ff6ac6cf2e46757ddf7c5a30a998b988d20e5ffab
4000fda29ab255fedaaa31202ee5f7e2c4e6fc68011c33c50c0c5252ff454013
1ef572270413c4308da7f57294b097a92444ae49e23d3012b25f23acdb142b14
```
