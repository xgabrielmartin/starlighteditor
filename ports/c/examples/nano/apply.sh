#!/bin/sh
# apply.sh: adds the Starlight background to nano's source.
#
#   sh apply.sh /path/to/nano-9.3    then: cd /path/to/nano-9.3 && ./configure && make
#
# Needs: patch, od and awk (part of every Unix), and nano's source unpacked
# from the 9.3 release (nano-9.3.tar.xz; a git checkout lacks the generated
# build files the patch touches). It copies backdrop.c and the C core
# (bgcore.c, bgcore.h) into src/, writes src/starlight_skies.h (the seven
# sky photos as byte arrays, so they are built into nano) and applies
# nano.patch. Nothing is downloaded.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
n=${1:?usage: sh apply.sh /path/to/nano-9.3}
[ -f "$n/src/winio.c" ] && [ -f "$n/src/Makefile.in" ] || { echo "no nano release source in $n" >&2; exit 1; }
cp "$here/backdrop.c" "$ports/c/bgcore.c" "$ports/c/bgcore.h" "$n/src/"
out="$n/src/starlight_skies.h"
{
    echo "/* starlight_skies.h: written by apply.sh from ports/shared/skies (168 x 112 RGB each). */"
    for k in 1 2 3 4 5 6 7; do
        echo "static const unsigned char starlight_sky$k[] = {"
        od -An -v -tu1 "$ports/shared/skies/starlight$k.bin" | awk '{ s = ""; for (i = 1; i <= NF; i++) s = s $i ","; print s }'
        echo "};"
    done
    echo "static const unsigned char *const starlight_skies[7] = {"
    echo "    starlight_sky1, starlight_sky2, starlight_sky3, starlight_sky4,"
    echo "    starlight_sky5, starlight_sky6, starlight_sky7,"
    echo "};"
} > "$out"
(cd "$n" && patch -p1 < "$here/nano.patch")
echo "Done. Build with: cd $n && ./configure && make"
echo "Run with:        NANO_STARLIGHT=2 src/nano somefile"
