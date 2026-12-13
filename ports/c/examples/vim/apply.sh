#!/bin/sh
# apply.sh: adds the Starlight background to a Vim source checkout.
#
#   sh apply.sh /path/to/vim      then: cd /path/to/vim && ./configure --with-features=huge && make
#
# Needs: git, a C compiler, make, and a Vim checkout (tested on commit
# 76a14c7). It copies backdrop.c and the C core (bgcore.c, bgcore.h) into
# src/ and applies vim.patch (two objects in src/Makefile, one call in
# src/drawscreen.c). Nothing is downloaded.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
v=${1:?usage: sh apply.sh /path/to/vim}
[ -f "$v/src/drawscreen.c" ] || { echo "no Vim source in $v" >&2; exit 1; }
cp "$here/backdrop.c" "$ports/c/bgcore.c" "$ports/c/bgcore.h" "$v/src/"
(cd "$v" && git apply "$here/vim.patch")
echo "Done. Build with: cd $v && ./configure --with-features=huge && make"
