#!/bin/sh
# install.sh: installs the Starlight extension in VS Code, VSCodium or Cursor.
#
#   sh install.sh            VS Code
#   sh install.sh codium     VSCodium
#   sh install.sh cursor     Cursor
#   sh install.sh CLI        any other editor of the family: the path of its
#                            command-line tool (the one that takes
#                            --install-extension)
#
# Anything after the first argument goes to that tool as it is (for
# example --extensions-dir DIR, or --profile NAME).
#
# It packs this folder's extension.js, backdrop.js and package.json, the
# JavaScript core (ports/js/bgcore.js), the seven sky photos
# (ports/shared/skies/) and the license into an extension package
# (starlight-background-1.0.0.vsix, in a temporary folder), and has the
# editor install it with --install-extension. Copying the files into the
# extensions folder by hand does not work: the editor keeps a list of its
# extensions and ignores (and later deletes) a folder that is not on it.
#
# Needs: the editor, and zip or python3 to pack the package (macOS has
# both). The editor's tool is found on your PATH (code, codium, cursor) or,
# on macOS, inside the app in /Applications or ~/Applications. Nothing is
# downloaded. Then restart the editor and run
# "Starlight: Install into VS Code" from the Command Palette.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ports=$(cd "$here/../../.." && pwd)
id=starlight-background
which=${1:-code}
[ $# -gt 0 ] && shift

# The editor's command-line tool.
case "$which" in
    code)   app="Visual Studio Code.app"; tool=code ;;
    codium) app="VSCodium.app"; tool=codium ;;
    cursor) app="Cursor.app"; tool=cursor ;;
    *)      app=; tool=$which ;;
esac
cli=
if [ -x "$tool" ] && [ "${tool#*/}" != "$tool" ]; then
    cli=$tool
elif command -v "$tool" > /dev/null 2>&1; then
    cli=$(command -v "$tool")
elif [ -n "$app" ]; then
    for d in /Applications "$HOME/Applications"; do
        if [ -x "$d/$app/Contents/Resources/app/bin/$tool" ]; then
            cli="$d/$app/Contents/Resources/app/bin/$tool"
            break
        fi
    done
fi
if [ -z "$cli" ]; then
    echo "Could not find the '$tool' command. In the editor, run \"Shell Command: Install '$tool' command in PATH\" from the Command Palette, or give its path: sh install.sh /path/to/$tool" >&2
    exit 1
fi

# The package: a zip with the extension under extension/.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
pkg="$tmp/pkg"
mkdir -p "$pkg/extension/skies"
cp "$here/package.json" "$here/extension.js" "$here/backdrop.js" "$ports/js/bgcore.js" "$pkg/extension/"
cp "$ports/LICENSE" "$pkg/extension/LICENSE.txt"
for n in 1 2 3 4 5 6 7; do cp "$ports/shared/skies/starlight$n.bin" "$pkg/extension/skies/"; done
cat > "$pkg/extension.vsixmanifest" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="$id" Version="1.0.0" Publisher="helsing"/>
    <DisplayName>Starlight Background</DisplayName>
    <Description xml:space="preserve">A still nebula with twinkling stars and shooting stars behind your code.</Description>
    <Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="^1.80.0"/></Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation>
  <Dependencies/>
  <Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/></Assets>
</PackageManifest>
EOF
cat > "$pkg/[Content_Types].xml" <<'EOF'
<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension=".json" ContentType="application/json"/><Default Extension=".js" ContentType="application/javascript"/><Default Extension=".txt" ContentType="text/plain"/><Default Extension=".bin" ContentType="application/octet-stream"/><Default Extension=".vsixmanifest" ContentType="text/xml"/></Types>
EOF
vsix="$tmp/$id-1.0.0.vsix"
if command -v zip > /dev/null 2>&1; then
    (cd "$pkg" && zip -qr "$vsix" .)
elif command -v python3 > /dev/null 2>&1; then
    python3 -c 'import shutil, sys; shutil.make_archive(sys.argv[1][:-5], "zip", sys.argv[2]); import os; os.rename(sys.argv[1][:-5] + ".zip", sys.argv[1])' "$vsix" "$pkg"
else
    echo "Need zip or python3 to pack the extension (sudo apt install zip)." >&2
    exit 1
fi

"$cli" --install-extension "$vsix" --force "$@"
echo "Restart the editor, then run \"Starlight: Install into VS Code\" from the Command Palette."
