#!/bin/sh
# apply.sh: adds the Starlight background to libt3widget, the library Tilde
# draws its windows with.
#
#   sh apply.sh /path/to/libt3widget-1.2.2
#   then build and install libt3widget as usual (see INSTALL.md):
#   cd /path/to/libt3widget-1.2.2 && ./configure && make && make install
#
# Needs: patch and od (part of every Unix) and libt3widget's 1.2.2 release
# source (libt3widget-1.2.2.tar.bz2). It copies backdrop.h and the C++ core
# (bgcore.hpp) into src/widgets/, writes src/widgets/starlight_skies.hh (the
# seven sky photos as byte arrays, so they are built into the library) and
# applies libt3widget.patch. Nothing is downloaded.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
t=${1:?usage: sh apply.sh /path/to/libt3widget-1.2.2}
[ -f "$t/src/widgets/editwindow.cc" ] || { echo "no libt3widget source in $t" >&2; exit 1; }
cp "$here/backdrop.h" "$ports/cpp/bgcore.hpp" "$t/src/widgets/"
out="$t/src/widgets/starlight_skies.hh"
{
    echo "// starlight_skies.hh: written by apply.sh from ports/shared/skies (168 x 112 RGB each)."
    echo "#pragma once"
    for n in 1 2 3 4 5 6 7; do
        echo "static const unsigned char starlight_sky$n[] = {"
        od -An -v -tu1 "$ports/shared/skies/starlight$n.bin" | awk '{ s = ""; for (i = 1; i <= NF; i++) s = s $i ","; print s }'
        echo "};"
    done
    echo "static const unsigned char* const starlight_skies[7] = {"
    echo "    starlight_sky1, starlight_sky2, starlight_sky3, starlight_sky4,"
    echo "    starlight_sky5, starlight_sky6, starlight_sky7,"
    echo "};"
} > "$out"
(cd "$t" && patch -p1 < "$here/libt3widget.patch")
echo "Done. Build and install libt3widget, then run Tilde with: TILDE_STARLIGHT=2 tilde somefile"
