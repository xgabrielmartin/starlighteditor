#!/bin/sh
# build.sh: builds Tilde with the Starlight background, from the release
# tarballs, and installs it under a prefix of your choice.
#
#   sh build.sh DIR [PREFIX]
#
# DIR holds the seven release tarballs from https://os.ghalkes.nl/dist/
# (INSTALL.md has the download command):
#   libtranscript-0.3.4.tar.bz2  libt3config-1.0.0.tar.bz2
#   libt3key-0.2.11.tar.bz2      libt3window-0.4.2.tar.bz2
#   libt3highlight-0.5.0.tar.bz2 libt3widget-1.2.2.tar.bz2
#   tilde-1.1.3.tar.bz2
# PREFIX is where Tilde and its libraries go (default ~/.local): the
# program ends up in PREFIX/bin/tilde. Nothing is installed anywhere else.
#
# It unpacks each tarball in DIR, adds the Starlight background to
# libt3widget with apply.sh (this folder), then configures, builds and
# installs the seven in order, each against the ones before. Needs a C and
# C++ compiler, make, pkg-config, GNU libtool, libunistring, pcre2 and
# ncurses (INSTALL.md lists the packages for each system). Nothing is
# downloaded.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(cd "${1:?usage: sh build.sh DIR [PREFIX]}" && pwd)
prefix=${2:-$HOME/.local}
mkdir -p "$prefix/lib"
prefix=$(cd "$prefix" && pwd)

flags="-I$prefix/include"
libs="-L$prefix/lib"
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
if [ "$(uname)" = Darwin ]; then
    # Homebrew's libraries, its GNU libtool (Apple's libtool is another
    # program), and a linker flag recent macOS needs for libtool's test
    # libraries.
    b=$(brew --prefix)
    flags="$flags -I$b/include -I$b/opt/ncurses/include"
    libs="$libs -L$b/lib -L$b/opt/ncurses/lib -Wl,-not_for_dyld_shared_cache"
    export PKG_CONFIG_PATH="$PKG_CONFIG_PATH:$b/opt/ncurses/lib/pkgconfig:$b/opt/pcre2/lib/pkgconfig"
    export LIBTOOL="$b/bin/glibtool"
    export CC=${CC:-clang} CXX=${CXX:-clang++}
else
    # Find the libraries again at run time, wherever PREFIX is.
    libs="$libs -Wl,-rpath,$prefix/lib"
fi
export CFLAGS="-O2 $flags" CXXFLAGS="-O2 $flags" LDFLAGS="$libs"

for p in libtranscript-0.3.4 libt3config-1.0.0 libt3key-0.2.11 libt3window-0.4.2 \
         libt3highlight-0.5.0 libt3widget-1.2.2 tilde-1.1.3; do
    echo "== $p"
    rm -rf "$dir/$p"
    tar -C "$dir" -xjf "$dir/$p.tar.bz2"
    [ "$p" = libt3widget-1.2.2 ] && sh "$here/apply.sh" "$dir/$p"
    (
        cd "$dir/$p"
        ./configure --prefix="$prefix" --without-gettext > configure.log 2>&1 ||
            { tail -20 configure.log; echo "configure failed in $dir/$p (see configure.log)" >&2; exit 1; }
        make > make.log 2>&1 ||
            { tail -20 make.log; echo "make failed in $dir/$p (see make.log)" >&2; exit 1; }
        make install > install.log 2>&1 ||
            { tail -20 install.log; echo "make install failed in $dir/$p" >&2; exit 1; }
    )
done
echo "Done: $prefix/bin/tilde"
