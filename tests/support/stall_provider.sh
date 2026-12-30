#!/bin/sh
set -eu
test "$#" -eq 1 && test "$1" = provider || exit 2
exec /bin/sleep 30
