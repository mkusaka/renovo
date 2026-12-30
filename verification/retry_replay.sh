#!/usr/bin/env bash
# Compile the scheduler with private proof fragments in one disposable crate.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
{
    echo '#![forbid(unsafe_code)]'
    for source in src/budget.rs verification/{interleaving,cancel_refund,conservation,retry,retry_first,retry_release,retry_finish,retry_replay,queue_history,dispatch_bound,refund_window}.rs; do
        cat "$source"
        echo
    done
} > "$work/combined.rs"
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold "$work/combined.rs" -o "$work/combined"
"$work/combined" --test-threads=1

# Run the same admission and refund assertions as the symbolic pair harness.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/kani.rs -o "$work/pair"
"$work/pair" --exact concrete_permit_restoration

# Isolate the real shared budget, destructor and atomic operations without
# pulling the unrelated JSON, worker and registry dependencies into rustc.
{
    echo '#![forbid(unsafe_code)]'
    awk '
        /^pub struct SupervisorBudget / { active = 1 }
        active && /^    pub fn generate_with_stats\(/ { print "}"; done = 1; exit }
        active && !/^[[:space:]]*\/\/\// { print }
        END { if (!done) exit 1 }
    ' src/dispatch.rs
    cat verification/supervisor_replay.rs
} > "$work/supervisor.rs"
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold "$work/supervisor.rs" -o "$work/supervisor"
"$work/supervisor" --test-threads=1
