#!/usr/bin/env bash
# Run bounded UB/data-race checks on exact production pure modules.
set -euo pipefail
umask 077
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
compiler='rustc 1.103.0-nightly (528ecff3e 2026-12-30)'
fixed=nightly-2026-12-31
# Reuse the official local nightly only if it is the exact pinned compiler
# with the matching component; otherwise provision an isolated fixed toolchain.
toolchain=nightly
if [[ $(rustup run "$toolchain" rustc --version 2>/dev/null || true) != "$compiler" ]] || ! rustup run "$toolchain" cargo miri --version >/dev/null 2>&1; then
    toolchain="$fixed"
    export RUSTUP_HOME="$work/rustup" CARGO_HOME="$work/cargo"
    timeout --kill-after=5s 240s rustup toolchain install --profile minimal --component miri --component rust-src --no-self-update "$toolchain"
fi
[[ $(rustup run "$toolchain" rustc --version) == "$compiler" ]]
rustup run "$toolchain" cargo miri --version
mkdir src
cp "$root/src/budget.rs" src/budget.rs
cp "$root/src/reconcile/lifecycle/merge_intent/condition.rs" src/merge_condition.rs
cp "$root/src/reconcile/lifecycle/repository_policy/condition.rs" src/repository_condition.rs
cp "$root/verification/miri_contracts.rs" src/lib.rs
sha256sum src/budget.rs src/merge_condition.rs src/repository_condition.rs src/lib.rs
cat > Cargo.toml <<'EOF'
[package]
name = "renovo-miri-contracts"
version = "0.0.0"
edition = "2024"
[workspace]
EOF
export CARGO_TARGET_DIR="$work/target" XDG_CACHE_HOME="$work/cache"
# Do not propagate native linker optimizations, compiler wrappers or an
# inherited Miri seed into the interpreter. Isolation remains enabled.
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER MIRIFLAGS MIRI_SYSROOT
rustup run "$toolchain" cargo generate-lockfile --offline
timeout --kill-after=5s 240s rustup run "$toolchain" cargo miri setup
for seed in 0 1 2; do
    status=0
    report=$(MIRIFLAGS="-Zmiri-seed=$seed" timeout --kill-after=5s 120s rustup run "$toolchain" cargo miri test --locked --offline --lib miri_ -- --test-threads=1) || status=$?
    printf '%s\n' "$report"
    (( status == 0 )) || exit "$status"
    grep -Fq '3 passed; 0 failed' <<< "$report"
done
