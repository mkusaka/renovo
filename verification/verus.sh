#!/usr/bin/env bash
# Verify independent executable specifications with an official Verus release.
set -euo pipefail
umask 077
if [[ $(uname -sm) != 'Linux x86_64' ]]; then
    echo 'Expected x86-64 Linux' >&2
    exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"

version=0.2026.12.27.fb52791
digest=5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75
toolchain=1.100.1-x86_64-unknown-linux-gnu
compiler='rustc 1.100.1 (20ddd0171 2026-11-25)'
# Local callers may reuse a trusted cached archive, but it is always
# checked against the same pinned official release digest.
if [[ -n ${RENOVO_VERUS_ARCHIVE:-} ]]; then
    cp -- "$RENOVO_VERUS_ARCHIVE" verus.zip
else
    curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --retry 2 --max-time 180 --output verus.zip \
        "https://github.com/verus-lang/verus/releases/download/release/$version/verus-$version-x86-linux.zip"
fi
printf '%s  verus.zip\n' "$digest" | sha256sum --check -
unzip -q verus.zip

# Reuse the exact installed toolchain when available, without changing the
# host's default. Otherwise install only into this disposable environment.
if [[ $(rustup run "$toolchain" rustc --version 2>/dev/null || true) != "$compiler" ]]; then
    export RUSTUP_HOME="$work/rustup" CARGO_HOME="$work/cargo"
    timeout --kill-after=5s 240s rustup toolchain install --profile minimal --no-self-update "$toolchain"
fi
[[ $(rustup run "$toolchain" rustc --version) == "$compiler" ]]
export RUSTUP_TOOLCHAIN="$toolchain"
verus="$work/verus-x86-linux/verus"
"$verus" --version
cp "$root/verification/verus_logic.rs" verus_logic.rs
sha256sum verus_logic.rs
status=0
report=$(timeout --kill-after=5s 120s "$verus" --num-threads 1 --time verus_logic.rs) || status=$?
printf '%s\n' "$report"
(( status == 0 )) || exit "$status"
# Do not accept an empty or accidentally reduced proof suite.
grep -Fqx 'verification results:: 20 verified, 0 errors' <<< "$report"
