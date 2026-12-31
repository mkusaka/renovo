#!/usr/bin/env bash
# Check a fixed official Go distribution before the independent local replay.
set -euo pipefail
umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
archive=${RENOVO_GO_ARCHIVE:-"$work/go.tgz"}
if [[ -z ${RENOVO_GO_ARCHIVE:-} ]]; then
    curl -qfsSL --proto '=https' --max-time 120 --max-filesize 104857600 \
        https://go.dev/dl/go1.27.5.linux-amd64.tar.gz -o "$archive"
fi
[[ $(stat -c %s "$archive") == 70771336 ]]
echo "174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91  $archive" | sha256sum -c - >/dev/null
tar -xzf "$archive" -C "$work"
python3 -B scripts/go_leaf_oracle.py --go "$work/go/bin/go" "$@"
