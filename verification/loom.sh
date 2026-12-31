#!/usr/bin/env bash
# Run a locked, dependency-isolated Loom model without changing main Cargo.lock.
set -euo pipefail
umask 077
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/src"
cp "$root"/verification/loom/{Cargo.toml,Cargo.lock} "$work/"
cp "$root"/verification/loom/src/{main,pressure}.rs "$work/src/"
source="$root/src/budget.rs"
[[ $(grep -Fxc 'use std::sync::Arc;' "$source") == 1 ]]
[[ $(grep -Fxc 'use std::sync::atomic::{AtomicU64, Ordering};' "$source") == 1 ]]
sed -e 's/^use std::sync::Arc;$/use loom::sync::Arc;/' \
    -e 's/^use std::sync::atomic::{AtomicU64, Ordering};$/use loom::sync::atomic::{AtomicU64, Ordering};/' \
    "$source" > "$work/src/budget.rs"
# Reversing exactly the two substitutions must recover the production source
# byte for byte. No arithmetic, conditions, orderings or tests are rewritten.
sed -e 's/^use loom::sync::Arc;$/use std::sync::Arc;/' \
    -e 's/^use loom::sync::atomic::{AtomicU64, Ordering};$/use std::sync::atomic::{AtomicU64, Ordering};/' \
    "$work/src/budget.rs" | cmp "$source" -
# The same independent extraction boundary used by retry_replay.sh:
# import the real shared supervisor budget, permit and destructor, not
# the unrelated dispatcher JSON, registry or runtime functions.
dispatch="$root/src/dispatch.rs"
awk '
    /^pub struct SupervisorBudget / { active = 1 }
    active && /^    pub fn generate_with_stats\(/ { print "}"; done = 1; exit }
    active && !/^[[:space:]]*\/\/\// { print }
    END { if (!done) exit 1 }
' "$dispatch" > "$work/supervisor.original"
[[ $(grep -Fxc '    pub const fn new(capacity_mib: NonZeroU64) -> Self {' "$work/supervisor.original") == 1 ]]
{
    echo 'use std::num::NonZeroU64;'
    echo 'use loom::sync::atomic::{AtomicU64, Ordering};'
    # Loom's atomic new is instrumented at runtime, not const. No body,
    # ordering or condition changes; only the constructor qualifier.
    sed 's/^    pub const fn new(/    pub fn new(/' "$work/supervisor.original"
} > "$work/src/supervisor.rs"
tail -n +3 "$work/src/supervisor.rs" \
    | sed 's/^    pub fn new(/    pub const fn new(/' \
    | cmp "$work/supervisor.original" -
output="$root/src/sandbox/supervisor/unix/output.rs"
[[ $(grep -Fxc 'use std::sync::atomic::{AtomicUsize, Ordering};' "$output") == 1 ]]
sed 's/^use std::sync::atomic::{AtomicUsize, Ordering};$/use loom::sync::atomic::{AtomicUsize, Ordering};/' \
    "$output" > "$work/src/output.rs"
sed 's/^use loom::sync::atomic::{AtomicUsize, Ordering};$/use std::sync::atomic::{AtomicUsize, Ordering};/' \
    "$work/src/output.rs" | cmp "$output" -
sha256sum "$source" "$work/src/budget.rs" "$work/src/main.rs" "$dispatch" "$work/supervisor.original" \
    "$work/src/supervisor.rs" "$output" "$work/src/output.rs" "$work/src/pressure.rs" "$work/Cargo.lock"
# The verification-only lockfile must contain only checksum-pinned registry
# dependencies and the locally reviewed harness package.
python3 - "$work/Cargo.lock" <<'PYLOCK'
import re
from pathlib import Path
import sys
import tomllib
packages = tomllib.loads(Path(sys.argv[1]).read_text())["package"]
local = [row for row in packages if "source" not in row]
assert [(row["name"], row["version"]) for row in local] == [("renovo-loom-verification", "0.0.0")]
for row in packages:
    if row in local:
        continue
    assert row["source"] == "registry+https://github.com/rust-lang/crates.io-index"
    assert re.fullmatch("[0-9a-f]{64}", row["checksum"])
loom, = [row for row in packages if row["name"] == "loom"]
assert (loom["version"], loom["checksum"]) == (
    "0.7.3", "f1611ddbf89dc6ae42cfbd51fc207836140130257646eab8d6d2fb16577db2d2")
PYLOCK
# Keep the real production build and any user default targets untouched.
export CARGO_TARGET_DIR="$work/target"
cd "$work"
timeout --kill-after=5s 120s cargo fetch --locked
timeout --kill-after=5s 300s cargo build --locked --offline
# Model limits are explicit; discard any environment checkpoints that could
# resume only a subset of the histories.
for name in $(compgen -e | grep '^LOOM_' || true); do unset "$name"; done
timeout --kill-after=5s 120s "$work/target/debug/renovo-loom-verification"
timeout --kill-after=5s 120s "$work/target/debug/renovo-loom-pressure"
