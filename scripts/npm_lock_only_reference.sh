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
mkdir "$work/npm" "$work/bin"
tar -xzf "$archive" --strip-components=1 -C "$work/npm"
ln -s "$work/npm/bin/npm-cli.js" "$work/bin/npm"
ln -s "$(realpath "$(command -v node)")" "$work/bin/node"
python3 -B scripts/npm_lock_only_artifacts.py --npm "$work/bin/npm" "$@"
