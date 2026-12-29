#!/usr/bin/env bash
# Disposable Linux x86-64 CI only. ldd must only inspect trusted binaries.
# Write just the locally built image ID to stdout for the ignored test.
set -euo pipefail
[[ $# == 1 && -x "$1" && $(uname -sm) == "Linux x86_64" ]] || exit 2
cli=$(realpath "$1")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
root="$work/context/root"
mkdir -p "$root/usr/bin" "$root/tmp"
chmod 1777 "$root/tmp"
flags=(--edition 2024 -C link-arg=-fuse-ld=mold -C strip=symbols --remap-path-prefix="$PWD"=renovo)
rustc "${flags[@]}" --test verification/paired_oci.rs -o "$work/test"
"$work/test" >&2
rustc "${flags[@]}" verification/paired_oci.rs -o "$work/adapter"
install -m 0755 "$work/adapter" "$root/probe"
install -m 0755 "$work/adapter" "$root/usr/bin/curl"
install -m 0755 "$cli" "$root/renovo"
for bin in "$root/probe" "$root/renovo"; do
    env -i PATH=/usr/bin:/bin LC_ALL=C ldd "$bin" > "$work/report"
    if grep -q 'not found' "$work/report"; then exit 1; fi
    awk '$2 == "=>" { print $3 } $1 ~ /^\// { print $1 }' "$work/report" > "$work/libs"
    while read -r lib; do
        case "$lib" in
            /lib/x86_64-linux-gnu/*|/lib64/*|/usr/lib/x86_64-linux-gnu/*) ;;
            *) echo 'unexpected runtime library' >&2; exit 1 ;;
        esac
        install -D -m 0755 "$lib" "$root$lib"
    done < "$work/libs"
done
printf 'FROM scratch\nCOPY root/ /\n' > "$work/context/Containerfile"
podman build --quiet --pull=never --network=none --iidfile="$work/id" "$work/context" >/dev/null
id=$(cat "$work/id")
id=${id#sha256:}
[[ $id =~ ^[0-9a-f]{64}$ ]]
printf 'sha256:%s\n' "$id"
