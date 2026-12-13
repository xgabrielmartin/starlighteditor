#!/bin/sh
# apply.sh: adds the Starlight background to a Kakoune checkout.
#
#   sh apply.sh /path/to/kakoune     then: cd /path/to/kakoune && make
#
# Needs: git, od (part of every Unix), a Kakoune checkout (tested on commit
# 4599227) and the compiler Kakoune needs. It copies backdrop.hh and the C++
# core (bgcore.hpp) into src/, writes src/starlight_skies.hh (the seven sky
# photos as byte arrays, so they are built into kak) and applies
# kakoune.patch. Nothing is downloaded.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
k=${1:?usage: sh apply.sh /path/to/kakoune}
[ -f "$k/src/terminal_ui.cc" ] || { echo "no Kakoune source in $k" >&2; exit 1; }
cp "$here/backdrop.hh" "$ports/cpp/bgcore.hpp" "$k/src/"
out="$k/src/starlight_skies.hh"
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
(cd "$k" && git apply "$here/kakoune.patch")
echo "Done. Build with: cd $k && make"
echo "Then in kakrc:   set-option global ui_options starlight=2"
