#!/bin/sh
set -eu
test "$HOME" = /tmp
test -z "${DOCKER_CONFIG+x}${BUNDLE_PRIVATE__INVALID+x}${CARGO_REGISTRIES_DEMO_TOKEN+x}"
test -z "${NPM_CONFIG_USERCONFIG+x}${UNRELATED+x}${HTTPS_PROXY+x}"
case "${0##*/}" in
    npm) test -z "${GEM_HOME+x}${GEM_PATH+x}${CARGO_HOME+x}${RUSTUP_HOME+x}" ;;
    bundle)
        test -z "${CARGO_HOME+x}${RUSTUP_HOME+x}"
        test "$GEM_HOME:$GEM_PATH" = "gem home:gem path" ;;
    cargo)
        test -z "${GEM_HOME+x}${GEM_PATH+x}"
        test "$CARGO_HOME:$RUSTUP_HOME" = "cargo home:rustup home" ;;
    *) exit 1 ;;
esac
printf checked
