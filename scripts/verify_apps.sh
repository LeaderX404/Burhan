#!/bin/sh
# Compatibility for historical callers. Direct usage: tools/burhan verify-apps.
set -eu
root=$(CDPATH='' cd -P "$(dirname "$0")/.." && pwd)
exec "$root/tools/burhan" verify-apps "$@"
