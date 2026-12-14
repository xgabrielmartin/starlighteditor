<h1 align="center">Starlight Editor</h1>

A mature intuitive terminal text editor built with [rust](https://rustup.rs/) + [ratatui](https://ratatui.rs/) that aims to be somewhere between nano and vim, full mouse support, menus, animated starry backgrounds and 900 themes.
Everything works with the mouse or the keyboard alone.

![Starlight Editor with a Starlight sky behind it](starlight.gif)

- **Menu bar** (File, Edit, View, Theme, Background, About) with drop-down menus that
  light up under the pointer; click, or press-drag-release, or F2 and arrows
- **Full mouse support:** click to place the cursor, drag to select,
  double-click a word, triple-click a line, click or drag line numbers to pick
  whole lines, wheel to scroll (Shift+wheel scrolls sideways)
- **Scrollbar** you can click and drag
- **Syntax highlighting** for 200+ languages (syntect plus two-face), picked from the file name
- **Themes:** all 900+ iTerm2-Color-Schemes built in, with live preview (Ctrl+T).
  Syntax is coloured by ten categories (keywords, commands, types, attributes,
  variables, values, numbers, strings, characters, comments) taken from each
  theme's palette, so every terminal theme gives matching code colours
- **Theme editor:** change any category or the base colours, then save the
  result as your own theme (kept in `~/.config/starlighteditor/themes/`); rename or delete
  your own themes from the Theme menu
- **File browser** for File › Open: Icon, List (click a column to sort) and
  Column views: one click goes into a folder, a double-click opens a file;
  a clickable path bar, a filter box, hidden files on or off;
  pick the default under View › File View
- **Cursor:** a line by default, or a block or underscore (View › Cursor), with
  an adjustable blink speed
- **Line numbers,** undo and redo, cut, copy, paste (system clipboard), find,
  go to line, indent and outdent
- Animated night-sky backgrounds drawn faintly behind the text, with adjustable intensity and speed.

## Platforms

macOS, Linux, the BSDs and Windows. Starlight Editor works out where it is when it's
built and uses the right place for each:

| | Settings and themes | Clipboard |
| --- | --- | --- |
| macOS, Linux, BSD | `~/.config/starlighteditor/` (or `$XDG_CONFIG_HOME/starlighteditor/`) | the system clipboard (X11 or Wayland on Linux/BSD) |
| Windows | `%APPDATA%\starlighteditor\` | the Windows clipboard |

If the system clipboard can't be reached (over SSH, or with no display),
Starlight Editor falls back to `pbcopy`/`wl-copy`/`xclip`/`xsel`/`clip.exe` and, for
copying, to OSC 52, which asks the terminal to set the clipboard. Use a
modern terminal: Windows Terminal on Windows.

## Install

Needs [Rust](https://rustup.rs) 1.90 or newer.

On Linux, install Rust with rustup (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`) and a C linker (`build-essential` on Debian/Ubuntu, `gcc` on Fedora, `base-devel` on Arch). No X11 or Wayland development packages are needed for the clipboard. From a clone of this repo, run `cargo install --path . --locked`; the binary lands in `~/.cargo/bin`.

```sh
cargo install starlight-editor --locked        # from crates.io
cargo install --path . --locked     # or from a clone of this repo
se                                  # an empty file
se file.py                          # open (or start) a file
```

### Homebrew (tap sketch)

Make a tap repo called `homebrew-tap` with `Formula/starlighteditor.rb`:

```ruby
class Starlighteditor < Formula
  desc "Starlight Editor: terminal text editor with menus, mouse support and themes"
  homepage "https://github.com/xgabrielmartin/starlighteditor"
  url "https://github.com/xgabrielmartin/starlighteditor/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "<sha256 of that tarball>"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/se --version")
  end
end
```

Then `brew install xgabrielmartin/tap/starlighteditor`; the command is `se` (`sedit` also works). Get the checksum with
`curl -sL <url> | shasum -a 256` after tagging the release.

## Getting started

Run `se` in a terminal for an empty file, or `se notes.txt` to open a file (or start a new one). `sedit` works the same.

- Type to write; move with the arrow keys or the mouse.
- Ctrl+S saves, Ctrl+O opens another file, Ctrl+Q quits (it asks first if there are unsaved changes).
- Click the menu bar at the top, or press F2, to reach everything else.
- Ctrl+T picks a theme. F5 switches the starry background, F6 and F7 make it fainter or brighter.
- F1 shows every key and mouse action inside the editor; the full list is under [Keys](#keys) below.

## Ports

Use the Starlight background in your editor.

The Starlight background is also ported to other editors. Each port is written in the language its editor is written in or scripted with, so it fits in natively, with no dependencies beyond that language's standard library.

| Editor | Port language |
| --- | --- |
| [Emacs](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#emacs) | Emacs Lisp |
| [Neovim](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#neovim) | Lua |
| [Vim](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#vim) | C |
| [Helix](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#helix) | Rust |
| [Orbiton](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#orbiton) | Go |
| [micro](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#micro) | Go |
| [Kakoune](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#kakoune) | C++ |
| [GNU nano](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#gnu-nano) | C |
| [Tilde](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#tilde) | C++ |
| [VS Code, VSCodium, Cursor](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md#vs-code-also-vscodium-and-cursor) | JavaScript |

Get the files and point `$PORTS` at them, then follow your editor's steps in [ports/INSTALL.md](https://github.com/xgabrielmartin/starlighteditor/blob/main/ports/INSTALL.md):

```bash
git clone https://github.com/xgabrielmartin/starlighteditor.git ~/starlighteditor
export PORTS="$HOME/starlighteditor/ports"
```

## Keys

| Keys | Does |
| --- | --- |
| Ctrl+O, Ctrl+S | open, save |
| Ctrl+Shift+N | new file (plain Ctrl+N is next page) |
| F12 (or Ctrl+Shift+S) | save as |
| Ctrl+Z, Ctrl+R (or Ctrl+Y, Ctrl+Shift+Z) | undo, redo |
| Ctrl+K | cut the line; press again to add the next line to the cut |
| Ctrl+U | uncut: paste what Ctrl+K cut |
| Ctrl+B, Ctrl+N | previous page, next page (PgUp/PgDn too) |
| Ctrl+X, Ctrl+C, Ctrl+V | cut, copy, paste (the whole line when nothing is selected) |
| Ctrl+A | select all |
| Ctrl+F, then Enter / ↑ ↓ | find, next, previous (Alt+C or the Aa button: match case) |
| F3, Shift+F3 | find next, previous |
| Ctrl+H | replace: Tab switches between Find and Replace, Enter replaces one, Alt+Enter (or the All button) replaces all |
| Ctrl+G | go to line |
| Shift+arrows, Shift+Home/End | select |
| Ctrl or Alt + ←/→ | move by word |
| Ctrl+Home, Ctrl+End | start, end of file |
| Tab, Shift+Tab | indent, outdent (whole lines when several are selected) |
| F2 | open the menus from the keyboard |
| F4 | WASD mode: W A S D move, Q E jump a word, Shift selects, letters don't type; Esc (or F4) leaves |
| F10, F11 | cursor blinks slower, faster |
| Ctrl+T | choose a theme: type to filter, ↑↓ previews, Enter keeps, Esc puts the old one back |
| F5 | next background: off, Starlight 1 to 7 |
| F6, F7 | background fainter, brighter |
| F8, F9 | background slower, faster |
| F1 | keys and mouse help |
| Ctrl+L | redraw the whole screen |
| Ctrl+Q | quit (asks about unsaved changes) |


## Enable Opacity

By default Starlight Editor paints the theme's background colour. Turn on
View › Enable Opacity to draw on your terminal's own background instead, so Ghostty or
iTerm2 opacity and blur show through, with the stars and shooting stars drawn on top.
On macOS the nebula glow is drawn too. Linux and BSD terminals keep painted colours
solid, so there the nebula is left out to keep the whole window see-through.

Enable Opacity on Linux is in beta.

## Settings

Background, intensity, speed, line numbers and soft wrap (View ›
Soft Wrap, off by default) are remembered in
`~/.config/starlighteditor/settings` (a plain `key=value` file). Where the cursor was
in each file is kept in `~/.config/starlighteditor/places` (the last 300 files), so a
file reopens where you left it.

## Languages

Menus, dialogs, messages and the F1 help come in the system's language:
Arabic, Basque, Bengali, Bulgarian, Catalan, Chinese (Simplified, Traditional,
Hong Kong), Croatian, Czech, Danish, Dutch, English (US, UK), Estonian, Finnish,
French (France, Canada), Galician, German, Greek, Hebrew, Hindi, Hungarian,
Indonesian, Italian, Japanese, Korean, Latvian, Lithuanian, Malay, Norwegian
Bokmål, Persian, Polish, Portuguese (Brazil, Portugal), Romanian, Russian,
Serbian (Cyrillic, Latin), Slovak, Slovenian, Spanish (Spain, Latin America),
Swedish, Thai, Turkish, Ukrainian and Vietnamese.

The language is found per platform: on macOS from System Settings › Language &
Region, on Windows from the display language, and on Linux and the BSDs from
`LC_ALL`, `LC_MESSAGES`, `LANGUAGE` and `LANG`. `LC_ALL` or `LC_MESSAGES` set by
hand win everywhere. To pick one yourself, put `language=de` (any tag above, such
as `pt-BR` or `zh-Hant`) in the settings file; `language=auto` goes back to the
system's. Anything without a translation stays in English. The translations live
in `src/lang/`, one `English = translation` line each.

Text in any script edits as whole characters: accented letters, Hindi and Thai
syllables, emoji sequences and flags move, select and delete as one, and Chinese,
Japanese and Korean characters take two columns. Arabic, Hebrew and Persian are
stored and edited in reading order; the terminal draws them right to left.

Saves write a temporary file next to the original and rename it into place,
so a failed save never leaves a half-written file; permissions are kept.

## Notes

- Mouse hover needs a terminal that reports pointer motion (any-event
  tracking): iTerm2, Terminal.app, Ghostty, kitty, WezTerm, Alacritty and
  Windows Terminal all do.
- Tabs show as 4 columns; the Tab key inserts spaces. Line endings (LF or
  CRLF) and a missing final newline are kept as they were.
