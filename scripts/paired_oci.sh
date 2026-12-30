#!/usr/bin/env bash
# Disposable Linux x86-64 CI only. ldd must only inspect trusted binaries.
# Never relay diagnostics containing the build directory or runtime settings.
set -euo pipefail
fail() {
    printf 'Paired OCI probe failed during %s\n' "$1" >&2
    exit "${2:-1}"
}
quiet() {
    local stage=$1
    shift
    "$@" >/dev/null 2>&1 || fail "$stage"
}

[[ $# == 1 && -x "$1" && $(uname -sm 2>/dev/null) == "Linux x86_64" ]] || fail 'input validation' 2
cli=$(realpath -- "$1" 2>/dev/null) || fail 'input validation'
cd "$(dirname "$0" 2>/dev/null)/.." 2>/dev/null || fail 'source selection'
work=$(mktemp -d 2>/dev/null) || fail 'scratch allocation'
trap 'rm -rf -- "$work" >/dev/null 2>&1 || fail cleanup' EXIT
root="$work/context/root"
quiet 'scratch setup' mkdir -p "$root/usr/bin" "$root/tmp"
quiet 'scratch setup' chmod 1777 "$root/tmp"
flags=(--edition 2024 -C link-arg=-fuse-ld=mold -C strip=symbols --remap-path-prefix="$PWD"=renovo)
quiet 'test compilation' rustc "${flags[@]}" --test verification/paired_oci.rs -o "$work/test"
quiet 'adapter tests' "$work/test"
quiet 'adapter compilation' rustc "${flags[@]}" verification/paired_oci.rs -o "$work/adapter"
quiet 'adapter install' install -m 0755 "$work/adapter" "$root/probe"
quiet 'adapter install' install -m 0755 "$work/adapter" "$root/usr/bin/curl"
quiet 'CLI install' install -m 0755 "$cli" "$root/renovo"
for bin in "$root/probe" "$root/renovo"; do
    env -i PATH=/usr/bin:/bin LC_ALL=C ldd "$bin" 2>/dev/null > "$work/report" || fail 'library inspection'
    if grep -q 'not found' "$work/report" 2>/dev/null; then fail 'library resolution'; fi
    awk '$2 == "=>" { print $3 } $1 ~ /^\// { print $1 }' "$work/report" 2>/dev/null > "$work/libs" ||
        fail 'library enumeration'
    while read -r lib; do
        case "$lib" in
            /lib/x86_64-linux-gnu/*|/lib64/*|/usr/lib/x86_64-linux-gnu/*) ;;
            *) fail 'library path validation' ;;
        esac
        quiet 'library install' install -D -m 0755 "$lib" "$root$lib"
    done < "$work/libs"
done
printf 'FROM scratch\nCOPY root/ /\n' 2>/dev/null > "$work/context/Containerfile" || fail 'image context'
quiet 'image build' podman build --quiet --pull=never --network=none --iidfile="$work/id" "$work/context"
# Allow one optional trailing newline. Reject embedded NULs and extra records.
id=
if [[ ! -f "$work/id" || -L "$work/id" ]] || IFS= read -r -d '' id 2>/dev/null < "$work/id"; then
    fail 'image ID validation'
fi
id=${id%$'\n'}
id=${id#sha256:}
[[ $id =~ ^[0-9a-f]{64}$ ]] || fail 'image ID validation'
quiet 'cleanup' rm -rf -- "$work"
trap - EXIT
printf 'sha256:%s\n' "$id"
