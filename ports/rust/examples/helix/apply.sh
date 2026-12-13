#!/bin/sh
# apply.sh: adds the Starlight background to a Helix source checkout.
#
#   sh apply.sh /path/to/helix    then: cd /path/to/helix && cargo install --path helix-term --locked
#
# Needs: git, Rust (cargo), and a Helix checkout (tested on commit ffcec2e).
# It copies backdrop.rs into helix-term/src/ui/, applies helix.patch, points
# helix-term's bgcore dependency at this ports folder's rust/ crate, and adds
# that crate to Cargo.lock (nothing else in the lock file changes, and
# nothing is downloaded for it: the crate has no dependencies).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
h=${1:?usage: sh apply.sh /path/to/helix}
[ -f "$h/helix-term/src/ui/editor.rs" ] || { echo "no Helix source in $h" >&2; exit 1; }
cp "$here/backdrop.rs" "$h/helix-term/src/ui/backdrop.rs"
(cd "$h" && git apply "$here/helix.patch")
# The patch names ../../starlighteditor/ports/rust; use where this folder really is.
sed "s|^bgcore = { path = .*|bgcore = { path = \"$ports/rust\" }|" "$h/helix-term/Cargo.toml" > "$h/helix-term/Cargo.toml.new"
mv "$h/helix-term/Cargo.toml.new" "$h/helix-term/Cargo.toml"
(cd "$h" && cargo metadata --format-version 1 >/dev/null)
echo "Done. Build with: cd $h && cargo install --path helix-term --locked"
echo "Run with:        STARLIGHT=2 hx somefile"
