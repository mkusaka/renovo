#!/usr/bin/env bash
# Bootstrap only checksum-fixed official tool wheels; all oracle inputs are inert and offline.
set -euo pipefail
umask 077
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
pip_name=pip-26.3-py3-none-any.whl
uv_name=uv-0.13.15-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl
fetch() {
    local cached=$1 url=$2 name=$3 size=$4 digest=$5
    if [[ -n $cached ]]; then
        cp -- "$cached" "$work/$name"
    else
        curl -qfsS --proto '=https' --max-time 90 --max-filesize "$size" "$url" -o "$work/$name"
    fi
    [[ $(stat -c %s "$work/$name") == "$size" ]]
    echo "$digest  $work/$name" | sha256sum -c - >/dev/null
}
fetch "${RENOVO_PIP_WHEEL:-}" \
    https://files.pythonhosted.org/packages/07/25/ee8c38ae72d66b844ce8eb9711ba905dba21ca1a8a0c960057c41cd23337/pip-26.3-py3-none-any.whl \
    "$pip_name" 1950951 f3b60b20ffaadd4415ed7957212a38ac63fa4c5fa375bd0f4a797777940fad13
fetch "${RENOVO_UV_WHEEL:-}" \
    https://files.pythonhosted.org/packages/3c/02/3b4eb5ec9e7fa1dc7d195a09e46dbc828ba671f728d7fe257ae6ec77c7b5/uv-0.13.15-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl \
    "$uv_name" 18220893 58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28
# The uv witness uses Python 3.12 platform wheels. A copied interpreter keeps
# the private venv even when its caller canonicalizes the executable path.
python3 -I -c 'import sys; assert sys.version_info[:2] == (3, 12)'
python3 -m venv --copies --without-pip "$work/venv"
python="$work/venv/bin/python"
site=$("$python" -I -c 'import sysconfig; print(sysconfig.get_path("purelib"))')
python3 -I -m zipfile -e "$work/$pip_name" "$site"
mkdir "$work/home"
env -i HOME="$work/home" PATH="$PATH" PIP_CONFIG_FILE=/dev/null \
    "$python" -I -m pip --isolated --disable-pip-version-check --no-cache-dir \
    install --no-index --no-deps --only-binary=:all: "$work/$uv_name"
# Only the Pip oracle understands the explicit closed-roster local mode.
# Do not pass the Pip option to the independent uv solver boundary.
pip_args=()
case "${RENOVO_PIP_HASH_SET_BRANCH:-0}" in
    0) ;;
    1) pip_args+=(--branch) ;;
    *) echo 'Invalid Pip hash-set branch replay option' >&2; exit 1 ;;
esac
case "${RENOVO_PIP_HASH_SET_REVIEWED:-0}" in
    0) ;;
    1)
        [[ ${RENOVO_PIP_HASH_SET_BRANCH:-0} == 1 ]] || { echo 'Pip reviewed replay requires branch replay' >&2; exit 1; }
        pip_args+=(--stage-check --restore) ;;
    *) echo 'Invalid Pip hash-set reviewed replay option' >&2; exit 1 ;;
esac
python3 -B scripts/pip_hash_set_oracle.py --pip-python "$python" "$@" "${pip_args[@]}"
python3 -B scripts/uv_lock_boundary_oracle.py --uv "$work/venv/bin/uv" --python "$python" "$@"
# The same independent native CLI can review the distinct old/new pair.
uv_review_args=()
if [[ $# == 2 && $1 == --binary ]]; then
    uv_review_args+=(--review-binary "$2")
fi
python3 -B scripts/uv_leaf_schema_reference.py --uv "$work/venv/bin/uv" --python "$python" --uv-sha256 47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4 --check-capture "$@" "${uv_review_args[@]}"
# Private HTTPS fixture requires explicit provisioned isolated runtime tools.
if [[ -n ${RENOVO_UV_HTTPS_REFERENCE_NODE:-}${RENOVO_UV_HTTPS_REFERENCE_PYTHON:-} ]]; then
    if [[ -z ${RENOVO_UV_HTTPS_REFERENCE_NODE:-} || -z ${RENOVO_UV_HTTPS_REFERENCE_PYTHON:-} ]]; then
        echo 'Incomplete fixed UV HTTPS reference tool inputs' >&2
        exit 1
    fi
    python3 -B scripts/uv_https_mirror_reference.py --uv "$work/venv/bin/uv" --node "$RENOVO_UV_HTTPS_REFERENCE_NODE" --python "$RENOVO_UV_HTTPS_REFERENCE_PYTHON" --check-capture "$@" "${uv_review_args[@]}"
fi
