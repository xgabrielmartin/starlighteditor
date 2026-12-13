# VS Code: the Starlight background

A VS Code extension in plain JavaScript (no npm, no build). It also works
for VSCodium and Cursor.

**Status:** installed, run and removed in VS Code 1.149 on macOS and
VS Code 1.147 on Linux (`.tar.gz` install); both times the page came back
byte for byte.

**Install:** follow [INSTALL.md](../../../INSTALL.md#vs-code-also-vscodium-and-cursor). Short version:

```bash
sh install.sh
```

then restart VS Code and run **Starlight: Install into VS Code** from the Command Palette.

## How it works

An extension cannot draw under the editor's text, so the install command
copies `backdrop.js` and the core next to VS Code's window page
(`out/vs/code/electron-browser/workbench/workbench.html`, inside the app)
and adds two `<script>` tags to it, keeping the original page beside it.
The remove command puts the original back byte for byte. In the window,
`backdrop.js` puts a canvas behind each editor's text, measures each
visible line, keeps the 3-cell margin of the line rule and paints the
sky around it, in the editor's own character cells.

## Files

| File | What |
| --- | --- |
| `package.json` | the extension: two commands and the settings (`starlight.sky` and the others) |
| `extension.js` | the install and remove commands; writes the settings for `backdrop.js` |
| `backdrop.js` | runs in VS Code's window and draws the sky |
| `install.sh` | packs this folder, the JavaScript core (`../../bgcore.js`), the seven sky photos from `shared/skies/` and the license into a `.vsix` package and installs it with the editor's `--install-extension` |

## Limits

* VS Code says **"Your Code installation appears to be corrupt"** after the install, because its page changed. Choose **Don't Show Again**; nothing is broken.
* A VS Code update puts the original page back; the extension then offers to install itself again.
* VS Code must be installed where your account can change its files: macOS may ask for App Management permission; a Linux `.deb`/`.rpm` install is owned by root (INSTALL.md has both fixes).
