#!/usr/bin/env bash
# Compile the scheduler with private proof fragments in one disposable crate.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
{
    echo '#![forbid(unsafe_code)]'
    for source in src/budget.rs verification/{interleaving,cancel_refund,conservation,retry,retry_first,retry_release,retry_finish,retry_replay,queue_history,refund_window}.rs; do
        cat "$source"
        echo
    done
} > "$work/combined.rs"
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold "$work/combined.rs" -o "$work/combined"
"$work/combined" --test-threads=1

# Run the same admission and refund assertions as the symbolic pair harness.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/kani.rs -o "$work/pair"
"$work/pair" --exact concrete_permit_restoration
