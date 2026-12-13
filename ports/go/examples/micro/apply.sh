#!/bin/sh
# apply.sh: adds the Starlight background to a micro checkout.
#
#   sh apply.sh /path/to/micro       then: cd /path/to/micro && make build
#
# Needs: git, Go 1.19 or newer, a micro checkout (tested on commit
# 6897560). It copies backdrop.go into internal/display/, the Go core into
# internal/bgcore/ and the sky photos into internal/display/skies/, then
# applies micro.patch (one line). Nothing is downloaded: the core becomes
# part of micro's own module.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
m=${1:?usage: sh apply.sh /path/to/micro}
[ -f "$m/internal/display/bufwindow.go" ] || { echo "no micro source in $m" >&2; exit 1; }
mkdir -p "$m/internal/bgcore" "$m/internal/display/skies"
cp "$here/backdrop.go" "$m/internal/display/backdrop.go"
cp "$ports/go/bgcore/bgcore.go" "$m/internal/bgcore/bgcore.go"
cp "$ports/shared/skies/"starlight[1-7].bin "$m/internal/display/skies/"
(cd "$m" && git apply "$here/micro.patch")
echo "Done. Build with: cd $m && make build"
echo "Then in micro:   set starlight 2"
