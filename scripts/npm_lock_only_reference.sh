#!/usr/bin/env bash
# Use a fixed, independently checksummed npm CLI for the synthetic replay.
set -euo pipefail
umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
archive="$work/npm.tgz"
curl -qfsSL --proto '=https' --max-time 60 --max-filesize 33554432 \
    https://registry.npmjs.org/npm/-/npm-11.21.3.tgz -o "$archive"
expected='5Cf+jE+XctbhH/zjOOqXC+ity7eec/Tkk4Ql38tf6w+1htp2wYPHmE4c1R1Es3DY227Ac14+SLrlYJwkBicbTg=='
actual=$(openssl dgst -sha512 -binary "$archive" | openssl base64 -A)
[[ "$actual" == "$expected" ]]
mkdir "$work/bin"
python3 -B scripts/npm_lock_only_tool_pin.py --archive "$archive" --destination "$work/npm" > "$work/npm-pin.json"
ln -s "$work/npm/bin/npm-cli.js" "$work/bin/npm"
ln -s "$(realpath "$(command -v node)")" "$work/bin/node"
review_args=()
if [[ $# == 2 && $1 == --binary ]]; then
    review_args+=(--review-binary "$2")
fi
# Existing fixed synthetic local loopback comparison remains mandatory.
# When explicitly provisioned, the stronger private network/mount
# witness is separate and must never silently fall back.
if [[ -n ${RENOVO_NPM_PRIVATE_NODE:-}${RENOVO_NPM_PRIVATE_PYTHON:-} ]]; then
    if [[ -z ${RENOVO_NPM_PRIVATE_NODE:-} || -z ${RENOVO_NPM_PRIVATE_PYTHON:-} || $# != 2 || $1 != --binary ]]; then
        echo 'Incomplete fixed private npm reference inputs' >&2; exit 1
    fi
    python3 -B scripts/npm_lock_only_private_reference.py --archive "$archive" --npm-root "$work/npm"         --node "$RENOVO_NPM_PRIVATE_NODE" --python "$RENOVO_NPM_PRIVATE_PYTHON" --binary "$2"
else
    python3 -B scripts/npm_lock_only_artifacts.py --npm "$work/bin/npm" "$@" "${review_args[@]}"
fi
