#!/usr/bin/env bash
# The fixed archive digest was checked against the signed official release list.
set -euo pipefail
umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
archive=${RENOVO_TERRAFORM_ARCHIVE:-"$work/terraform.zip"}
if [[ -z ${RENOVO_TERRAFORM_ARCHIVE:-} ]]; then
    curl -qfsSL --proto '=https' --max-time 90 --max-filesize 104857600 \
        https://releases.hashicorp.com/terraform/1.17.3/terraform_1.17.3_linux_amd64.zip -o "$archive"
fi
[[ $(stat -c %s "$archive") == 38293010 ]]
echo "c020da3e2b9e6ab1484119034bfe4233aa2b1669fc10e2455edded020ccd0510  $archive" | sha256sum -c - >/dev/null
unzip -q "$archive" -d "$work"
python3 -B scripts/terraform_lock_oracle.py --terraform "$work/terraform" "$@"
