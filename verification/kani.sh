#!/usr/bin/env bash
# Run one scheduler harness in a disposable Linux x86-64 toolchain.
set -euo pipefail
umask 077
harness=${1:-single_permit_restoration}
case "$harness" in
    small_pair_restoration) source_file=small_pair.rs ;;
    held_pair_restoration) source_file=held_pair.rs ;;
    held_triple_restoration) source_file=held_triple.rs ;;
    single_permit_restoration|permit_restoration|accepted_pair_restoration|pending_cancellation)
        source_file=kani.rs ;;
    *) echo 'Unsupported Kani harness' >&2; exit 2 ;;
esac
if [[ $(uname -sm) != 'Linux x86_64' ]] || (( $# > 1 )); then
    echo 'Expected one harness name on x86-64 Linux' >&2
    exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -p project/{src,verification}
cp "$root/src/budget.rs" project/src/
if [[ $harness == held_pair_restoration || $harness == held_triple_restoration ]]; then
    # The probe needs the private fields of an already held permit. Append
    # the harness in a disposable crate without changing production visibility.
    {
        echo '#![forbid(unsafe_code)]'
        cat project/src/budget.rs
        echo
        cat "$root/verification/$source_file"
    } > "project/verification/$source_file"
else
    cp "$root/verification/$source_file" project/verification/
fi

version=0.69.0
digest=1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35
toolchain=beta-2026-12-22-x86_64-unknown-linux-gnu
bundle="$work/kani-$version"
curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
    --retry 2 --max-time 240 --output kani.tar.gz \
    "https://github.com/model-checking/kani/releases/download/kani-$version/kani-$version-x86_64-unknown-linux-gnu.tar.gz"
printf '%s  kani.tar.gz\n' "$digest" | sha256sum --check -
tar -xzf kani.tar.gz --no-same-owner
[[ $(cat "$bundle/rust-toolchain-version") == "$toolchain" ]]

export RUSTUP_HOME="$work/rustup" CARGO_HOME="$work/cargo"
rustup toolchain install --profile minimal --no-self-update "$toolchain"
tool="$RUSTUP_HOME/toolchains/$toolchain"
ln -s "$tool" "$bundle/toolchain"
export PATH="$bundle/bin:$tool/bin:$PATH"
export LD_LIBRARY_PATH="$tool/lib"
cd project
sha256sum src/budget.rs "verification/$source_file"
kani-driver --version
cbmc --version
timeout --kill-after=5s 600s kani-driver "verification/$source_file" \
    --harness "$harness" --exact --output-format terse
