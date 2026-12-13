# Installing the Starlight background

Step by step, for each editor: getting the files, building or loading,
turning the sky on, changing its settings and taking it out again.

| Editor | How it goes in | Tested |
| --- | --- | --- |
| [Emacs](#emacs) | a package of two `.el` files, no compiling | macOS (app and terminal), Linux (app and terminal) |
| [Neovim](#neovim) | a Lua plugin | macOS, Linux |
| [Vim](#vim) | a small patch, then build Vim | macOS, Linux |
| [Helix](#helix) | a small patch, then build Helix | macOS |
| [Orbiton](#orbiton) | a small patch, then build Orbiton | macOS, Linux |
| [micro](#micro) | a small patch, then build micro | macOS, Linux |
| [Kakoune](#kakoune) | a small patch, then build Kakoune | macOS, Linux |
| [GNU nano](#gnu-nano) | a small patch, then build nano (256 colours) | macOS, Linux |
| [tilde](#tilde) | a patch to its drawing library, then build Tilde (256 colours) | macOS, Linux |
| [VS Code](#vs-code-also-vscodium-and-cursor) | an extension (it changes VS Code's own files, see its section) | macOS, Linux |

"Tested" means the steps on this page were followed as written, on fresh
copies, in December 2026. BSD and Windows are untested for every editor:
where they differ, the notes say what should change.

## Before you start

### 1. Get the files

Clone or download the repository that holds this `ports` folder and keep
it somewhere permanent: the editors read the sky photos from it while they
run. Every command below calls that folder `$PORTS`, so set it once in the
terminal you work in (use your own path):

```bash
export PORTS="$HOME/starlighteditor/ports"
```

On Windows, in PowerShell:

```powershell
$env:PORTS = "$HOME\starlighteditor\ports"
```

Check it points at the right place: `ls "$PORTS/shared/skies"` should list
`starlight1.bin` to `starlight7.bin`.

### 2. Use a terminal with 24-bit colour

The nebula needs 24-bit ("truecolor") colour. kitty, WezTerm, Ghostty,
iTerm2, Alacritty, GNOME Terminal, Konsole and Windows Terminal all have
it. Check with:

```bash
echo $COLORTERM
```

It should print `truecolor` or `24bit`. If it prints nothing but your
terminal does have 24-bit colour, add `export COLORTERM=truecolor` to your
shell's startup file (`~/.zshrc` or `~/.bashrc`). Inside tmux, also add
`set -as terminal-features ",*:RGB"` to `~/.tmux.conf`.

## Emacs

Works in the Emacs app and in `emacs -nw`. Pure Emacs Lisp: nothing to
build, nothing from ELPA.

**You need** Emacs 27.1 or newer; 29.1 or newer in the app (older versions
cannot keep the columns exactly straight there). Tested on Emacs 31.1
(macOS) and 30.1 (Debian 13).

| System | Install Emacs |
| --- | --- |
| macOS | `brew install --cask emacs` (the app) or `brew install emacs` (terminal) |
| Debian, Ubuntu | `sudo apt install emacs` |
| Fedora | `sudo dnf install emacs` |
| Arch | `sudo pacman -S emacs` |
| FreeBSD (untested) | `sudo pkg install emacs` |
| Windows (untested) | `winget install GNU.Emacs` |

**Steps**

1. Byte-compile the two files once (they run several times faster that
   way). Do it again whenever you update them:

   ```bash
   cd "$PORTS/elisp" && emacs --batch -Q -L . -f batch-byte-compile starlight-core.el starlight-backdrop.el
   ```

2. Open your init file (`~/.emacs.d/init.el`, `~/.config/emacs/init.el`
   or `~/.emacs`, whichever you use) and add these lines. Emacs does not
   read `$PORTS`, so write the folder out in full:

   ```elisp
   (add-to-list 'load-path "~/starlighteditor/ports/elisp")
   (require 'starlight-backdrop)
   (setq starlight-backdrop-sky 2)        ; Starlight 1..7
   (starlight-backdrop-mode 1)
   ```

3. Restart Emacs. The sky is drawn in the selected window.

**Turn it on and off:** `M-x starlight-backdrop-mode`.

**Settings** (in the init file, before the mode line, or with
`M-x customize-group RET starlight-backdrop`):

| Setting | Values |
| --- | --- |
| `starlight-backdrop-sky` | 1..7, default 2 |
| `starlight-backdrop-intensity` | nebula strength, 1..10, default 10 |
| `starlight-backdrop-speed` | twinkle and meteor speed, 1..10, default 3 |
| `starlight-backdrop-fps` | frames a second, default 24; 12 uses less CPU |
| `starlight-backdrop-merge` | colour merging, default 6; 0 draws every cell exactly |
| `starlight-backdrop-sky-directory` | where the sky photos are; only if you moved the `.el` files away from `ports/` |

To change a setting while it runs, set it and toggle the mode off and on.

**In a terminal:** if the nebula looks banded, start Emacs with
`COLORTERM=truecolor emacs -nw`.

**Remove it:** delete the lines from your init file.

## Neovim

A Lua plugin: nothing to build.

**You need** Neovim 0.10 or newer, and `termguicolors`. Tested on Neovim
0.12 (macOS) and 0.10.4 (Debian 13).

| System | Install Neovim |
| --- | --- |
| macOS | `brew install neovim` |
| Debian 13, Ubuntu 25.04 and newer | `sudo apt install neovim` |
| Ubuntu 24.04 and older | its package is too old (0.9): use the release from github.com/neovim/neovim/releases |
| Fedora | `sudo dnf install neovim` |
| Arch | `sudo pacman -S neovim` |
| FreeBSD (untested) | `sudo pkg install neovim` |
| Windows (untested) | `winget install Neovim.Neovim` (see the note below) |

**Steps**

1. Open `~/.config/nvim/init.lua` (on Windows
   `~\AppData\Local\nvim\init.lua`) and add, with your own path:

   ```lua
   vim.opt.termguicolors = true
   vim.opt.rtp:prepend(vim.fn.expand("~/starlighteditor/ports/lua/examples/neovim"))
   require("starlight_backdrop").setup({ sky = 2 })
   require("starlight_backdrop").start()
   ```

2. Restart Neovim. Leave out the `start()` line if you would rather turn
   it on by hand.

**Turn it on and off:** `:Backdrop` toggles, `:Backdrop on`, `:Backdrop off`.

**Settings:** `:Backdrop 3` switches to Starlight 3, `:Backdrop intensity 6`,
`:Backdrop speed 5`. In `init.lua`, pass them to `setup`:

| Setting | Values |
| --- | --- |
| `sky` | 1..7, default 1 |
| `intensity` | 1..10, default 10 |
| `speed` | 1..10, default 3 |
| `fps` | default 24 |
| `sky_dir` | where the sky photos are; only if you moved the plugin |

**If you move the plugin folder** out of `ports/`: copy `$PORTS/lua/bgcore.lua`
over `lua/starlight_backdrop/bgcore.lua` inside it (in `ports/` that file
is a link to the shared core) and set `sky_dir` to `$PORTS/shared/skies`.
Do the same on Windows, where git may not check links out.

**Remove it:** delete the lines from `init.lua`.

## Vim

Terminal Vim has no way for a script to paint where the sky goes, so this
is a small patch to Vim's C source and a Vim built from it.

**You need** git, a C compiler, make and the ncurses headers:

| System | Install the tools |
| --- | --- |
| macOS | `xcode-select --install` |
| Debian, Ubuntu | `sudo apt install git build-essential libncurses-dev` |
| Fedora | `sudo dnf install git gcc make ncurses-devel` |
| Arch | `sudo pacman -S --needed git base-devel ncurses` |
| FreeBSD (untested) | `sudo pkg install git gmake`, and type `gmake` where it says `make` |
| Windows | use WSL and follow the Debian, Ubuntu steps; native Windows Vim is not covered |

**Steps**

1. Get Vim's source. The patch was made on commit `76a14c7`; newer
   commits usually work too, and if the patch does not apply, check out
   that one:

   ```bash
   git clone https://github.com/vim/vim.git ~/src/vim-starlight
   ```

   ```bash
   cd ~/src/vim-starlight && git checkout 76a14c7
   ```

2. Add the patch:

   ```bash
   sh "$PORTS/c/examples/vim/apply.sh" ~/src/vim-starlight
   ```

3. Build it and install it into `~/.local` (no `sudo`, and the system Vim
   stays as it is):

   ```bash
   cd ~/src/vim-starlight && ./configure --with-features=huge --prefix="$HOME/.local" && make && make install
   ```

4. Make sure `~/.local/bin` comes first in your `PATH`
   (`export PATH="$HOME/.local/bin:$PATH"` in `~/.zshrc` or `~/.bashrc`),
   then check `which vim` prints `~/.local/bin/vim`.

5. Add to `~/.vimrc`, with your own path:

   ```vim
   let g:backdrop_sky = 2
   source ~/starlighteditor/ports/c/examples/vim/backdrop.vim
   ```

6. Start `vim`.

**Turn it on and off:** `:Backdrop` toggles, `:Backdrop off`.

**Settings:** `:Backdrop 3` switches to Starlight 3. In `~/.vimrc`, before
the `source` line:

| Setting | Values |
| --- | --- |
| `g:backdrop` | `'on'` or `'off'`, default on |
| `g:backdrop_sky` | 1..7, default 1 |
| `g:backdrop_intensity` | 1..10, default 10 |
| `g:backdrop_speed` | 1..10, default 3 |
| `g:backdrop_sky_dir` | where the sky photos are; only if you moved `backdrop.vim` |

`backdrop.vim` turns on `termguicolors`.

**Remove it:** `cd ~/src/vim-starlight && make uninstall`, and delete the
lines from `~/.vimrc`.

## Helix

Helix has no plugins yet, so this is a small patch to Helix's source and a
Helix built from it.

**You need** git, a C compiler (Helix builds its syntax grammars with it)
and Rust from rustup.rs. Helix picks its own Rust version on the first
build.

| System | Install the tools |
| --- | --- |
| macOS | `xcode-select --install`, then Rust from https://rustup.rs |
| Debian, Ubuntu | `sudo apt install git build-essential`, then Rust from https://rustup.rs |
| Fedora | `sudo dnf install git gcc gcc-c++ make`, then Rust from https://rustup.rs |
| Arch | `sudo pacman -S --needed git base-devel rustup && rustup default stable` |
| FreeBSD, Windows (untested) | git, a C compiler and rustup; the steps are the same |

**Steps**

1. Get Helix's source. The patch was made on commit `ffcec2e`:

   ```bash
   git clone https://github.com/helix-editor/helix.git ~/src/helix-starlight
   ```

   ```bash
   cd ~/src/helix-starlight && git checkout ffcec2e
   ```

2. Add the patch (it also points Helix at `$PORTS/rust` for the core):

   ```bash
   sh "$PORTS/rust/examples/helix/apply.sh" ~/src/helix-starlight
   ```

3. Build and install it. This takes several minutes, and puts `hx` in
   `~/.cargo/bin`, replacing a Helix you installed with cargo before:

   ```bash
   cd ~/src/helix-starlight && cargo install --path helix-term --locked
   ```

4. Show Helix where its themes and grammars are: the `runtime` folder of
   the checkout (keep the checkout). If you already have a
   `~/.config/helix/runtime` folder from another Helix, move it aside first.

   ```bash
   mkdir -p ~/.config/helix && ln -sfn ~/src/helix-starlight/runtime ~/.config/helix/runtime
   ```

   Check with `hx --health`: the line "Runtime directory does not exist"
   must not name `~/.config/helix/runtime`. On Windows, set the
   `HELIX_RUNTIME` environment variable to that `runtime` folder instead.

**Turn it on:** it is off unless `STARLIGHT` is set, so the patched Helix
behaves like any other until you ask:

```bash
STARLIGHT=2 STARLIGHT_SKIES="$PORTS/shared/skies" hx file.c
```

To have it every time, add to `~/.zshrc` or `~/.bashrc`:

```bash
export STARLIGHT=2
export STARLIGHT_SKIES="$HOME/starlighteditor/ports/shared/skies"
```

**Settings** (environment variables, read when Helix starts):

| Variable | Values |
| --- | --- |
| `STARLIGHT` | 1..7: which sky; unset means off |
| `STARLIGHT_SKIES` | the folder with `starlight1.bin` to `starlight7.bin` |
| `STARLIGHT_INTENSITY` | 1..10, default 10 |
| `STARLIGHT_SPEED` | 1..10, default 3 |

The nebula needs a theme that sets `ui.background`; with one that doesn't
(the default theme), only the stars are drawn.

**Remove it:** `cargo uninstall helix-term`, and `rm ~/.config/helix/runtime`.

## Orbiton

A small patch to Orbiton's source and an Orbiton built from it. The sky
photos are built into the program.

**You need** git and Go 1.26 or newer.

| System | Install the tools |
| --- | --- |
| macOS | `brew install go` |
| Debian, Ubuntu, Fedora | their Go is too old: install Go from https://go.dev/dl |
| Arch | `sudo pacman -S go git` |
| FreeBSD, Windows (untested) | Go from https://go.dev/dl, and git |

Check with `go version`.

**Steps**

1. Get Orbiton's source. The patch was made on commit `7f656ae`:

   ```bash
   git clone https://github.com/xyproto/orbiton.git ~/src/orbiton-starlight
   ```

   ```bash
   cd ~/src/orbiton-starlight && git checkout 7f656ae
   ```

2. Add the patch:

   ```bash
   sh "$PORTS/go/examples/orbiton/apply.sh" ~/src/orbiton-starlight
   ```

3. Build it:

   ```bash
   cd ~/src/orbiton-starlight/v2 && go build -o o .
   ```

4. Install it as `o` in `~/.local/bin` (make sure that folder is in your
   `PATH`):

   ```bash
   mkdir -p ~/.local/bin && cp ~/src/orbiton-starlight/v2/o ~/.local/bin/o
   ```

**Turn it on:** it is off unless `ORBITON_STARLIGHT` is set:

```bash
ORBITON_STARLIGHT=2 o main.go
```

To have it every time, add `export ORBITON_STARLIGHT=2` to `~/.zshrc` or
`~/.bashrc`.

**Settings** (environment variables, read when Orbiton starts):

| Variable | Values |
| --- | --- |
| `ORBITON_STARLIGHT` | 1..7: which sky; unset means off |
| `ORBITON_STARLIGHT_SPEED` | 1..10, default 3 |
| `ORBITON_STARLIGHT_INTENSITY` | 1..10, default 10 |
| `ORBITON_STARLIGHT_BG` | your terminal's background as `RRGGBB` (e.g. `1e1e2e`), to get the nebula |

Most Orbiton themes use the terminal's own background, whose colour a
program cannot find out, so you get only the stars until you set
`ORBITON_STARLIGHT_BG`.

**Remove it:** `rm ~/.local/bin/o`.

## micro

A small patch to micro's source and a micro built from it. The sky photos
are built into the program. micro's own Lua plugins cannot draw behind the
text, which is why this is a patch.

**You need** git, make and Go 1.19 or newer (building fetches micro's Go
packages, so you need a network connection).

| System | Install the tools |
| --- | --- |
| macOS | `brew install go` (git comes with `xcode-select --install`) |
| Debian 13, Ubuntu 24.04 or newer | `sudo apt install git make golang-go` |
| Fedora | `sudo dnf install git make golang` |
| Arch | `sudo pacman -S --needed git make go` |
| FreeBSD, Windows (untested) | git, make, and Go from https://go.dev/dl |

Check with `go version`.

**Steps**

1. Get micro's source. The patch was made on commit `6897560`:

   ```bash
   git clone https://github.com/micro-editor/micro.git ~/src/micro-starlight
   ```

   ```bash
   cd ~/src/micro-starlight && git checkout 6897560
   ```

2. Add the patch:

   ```bash
   sh "$PORTS/go/examples/micro/apply.sh" ~/src/micro-starlight
   ```

3. Build it:

   ```bash
   cd ~/src/micro-starlight && make build
   ```

4. Install it as `micro` in `~/.local/bin` (make sure that folder is in
   your `PATH`, and comes before any other micro):

   ```bash
   mkdir -p ~/.local/bin && cp ~/src/micro-starlight/micro ~/.local/bin/micro
   ```

**Turn it on:** inside micro, press Ctrl-e and type

```
set starlight 2
```

`set` saves it to `~/.config/micro/settings.json`, so it stays on.

**Settings** (Ctrl-e `set name value`, or in `settings.json`):

| Option | Values |
| --- | --- |
| `starlight` | 1..7: which sky; 0 turns it off |
| `starlightspeed` | 1..10, default 3 |
| `starlightintensity` | 1..10, default 10 |
| `starlightbg` | your terminal's background as `RRGGBB` (e.g. `1e1e2e`), to get the nebula |

micro's default colour scheme uses the terminal's own background, whose
colour a program cannot find out, so you get only the stars until you set
`starlightbg` (or pick a scheme with its own background, such as
`set colorscheme monokai`). micro's cursor line keeps its plain colour
across the screen; `set cursorline off` gives that row sky too. If the
colours look banded, add `set truecolor on`.

**Remove it:** `rm ~/.local/bin/micro`, and `set starlight 0` in any other
micro that reads the same settings.

## Kakoune

A small patch to Kakoune's terminal drawing and a Kakoune built from it.
The sky photos are built into the program.

**You need** git, make and a C++ compiler new enough for Kakoune (gcc 13 or
clang 16, or newer).

| System | Install the tools |
| --- | --- |
| macOS | `xcode-select --install` |
| Debian 13, Ubuntu 24.04 or newer | `sudo apt install git build-essential` |
| Fedora | `sudo dnf install git gcc-c++ make` |
| Arch | `sudo pacman -S --needed git base-devel` |
| FreeBSD (untested) | `pkg install git gmake` and use `gmake`; Windows: Kakoune does not run there |

**Steps**

1. Get Kakoune's source. The patch was made on commit `4599227`:

   ```bash
   git clone https://github.com/mawww/kakoune.git ~/src/kakoune-starlight
   ```

   ```bash
   cd ~/src/kakoune-starlight && git checkout 4599227
   ```

2. Add the patch:

   ```bash
   sh "$PORTS/cpp/examples/kakoune/apply.sh" ~/src/kakoune-starlight
   ```

3. Build it (a few minutes):

   ```bash
   cd ~/src/kakoune-starlight && make
   ```

4. Install it under `~/.local` (make sure `~/.local/bin` is in your
   `PATH`):

   ```bash
   cd ~/src/kakoune-starlight && make install PREFIX="$HOME/.local"
   ```

**Turn it on:** add to `~/.config/kak/kakrc`:

```
set-option global ui_options starlight=2
```

or type `:set-option global ui_options starlight=2` inside Kakoune.

**Settings**, all in `ui_options` (several at once, separated by spaces):

| Option | Values |
| --- | --- |
| `starlight` | 1..7: which sky; 0 or unset means off |
| `starlight_speed` | 1..10, default 3 |
| `starlight_intensity` | 1..10, default 10 |
| `starlight_bg` | your terminal's background as `RRGGBB`, to get the nebula |

`set-option -add global ui_options starlight=5` changes one setting and
keeps the others. Kakoune's default colour scheme uses the terminal's own
background, so you get only the stars until you set `starlight_bg` (or use a
scheme with its own background, such as `colorscheme gruvbox-dark`).

**Remove it:** `cd ~/src/kakoune-starlight && make uninstall PREFIX="$HOME/.local"`.

## GNU nano

A small patch to nano's source and a nano built from it. The sky photos
are built into the program.

nano draws through ncurses with the 256-colour palette only, so each
colour is the nearest of those 256: the stars look right, the nebula comes
out in visible bands.

**You need** a C compiler, make, curl and ncurses with wide characters.
nano is built from its release tarball (a git checkout of nano needs many
more tools).

| System | Install the tools |
| --- | --- |
| macOS | `xcode-select --install` (macOS's own ncurses is used) |
| Debian 13, Ubuntu | `sudo apt install build-essential curl libncurses-dev` |
| Fedora | `sudo dnf install gcc make curl ncurses-devel` |
| Arch | `sudo pacman -S --needed base-devel curl ncurses` |
| FreeBSD (untested) | `pkg install curl`; the base system has the compiler and ncurses |

**Steps**

1. Get nano 9.3:

   ```bash
   mkdir -p ~/src && curl -fL https://ftp.gnu.org/gnu/nano/nano-9.3.tar.xz | tar -C ~/src -xJf -
   ```

2. Add the patch:

   ```bash
   sh "$PORTS/c/examples/nano/apply.sh" ~/src/nano-9.3
   ```

3. Build it and install it under `~/.local` (make sure `~/.local/bin` is
   in your `PATH`):

   ```bash
   cd ~/src/nano-9.3 && ./configure --prefix="$HOME/.local" && make && make install
   ```

**Turn it on:** it is off unless `NANO_STARLIGHT` is set:

```bash
NANO_STARLIGHT=2 nano file.c
```

To have it every time, add `export NANO_STARLIGHT=2` to `~/.zshrc` or
`~/.bashrc`.

**Settings** (environment variables, read when nano starts):

| Variable | Values |
| --- | --- |
| `NANO_STARLIGHT` | 1..7: which sky; unset means off |
| `NANO_STARLIGHT_SPEED` | 1..10, default 3 |
| `NANO_STARLIGHT_INTENSITY` | 1..10, default 10 |
| `NANO_STARLIGHT_BG` | your terminal's background as `RRGGBB`, to get the nebula |

nano draws on the terminal's own background, so you get only the stars
until you set `NANO_STARLIGHT_BG`. The sky moves while nano waits in the
editor, not while a prompt, the help or the file browser is open.

**Remove it:** `cd ~/src/nano-9.3 && make uninstall`.

## tilde

Tilde draws its windows with a library, libt3widget; the sky goes into a
patched copy of that library, and Tilde is built against it. Tilde itself
is not changed. Like nano, it has the 256-colour palette only, so the
nebula is banded.

**You need** a C and C++ compiler, make, curl, pkg-config, GNU libtool,
libunistring, pcre2 and ncurses. Tilde and its six libraries are built
from their release tarballs.

| System | Install the tools |
| --- | --- |
| macOS | `xcode-select --install`, then `brew install libtool libunistring pcre2 pkgconf ncurses` |
| Debian 13, Ubuntu | `sudo apt install build-essential curl pkg-config libtool-bin libunistring-dev libpcre2-dev libncurses-dev` |
| Fedora | `sudo dnf install gcc-c++ make curl pkgconf libtool libunistring-devel pcre2-devel ncurses-devel` |
| Arch | `sudo pacman -S --needed base-devel curl libunistring pcre2 ncurses` |
| FreeBSD, Windows (untested) | the same libraries; Windows: only under WSL |

**Steps**

1. Download the seven tarballs (Tilde 1.1.3 and its libraries):

   ```bash
   mkdir -p ~/src/tilde-starlight && cd ~/src/tilde-starlight && for f in libtranscript-0.3.4 libt3config-1.0.0 libt3key-0.2.11 libt3window-0.4.2 libt3highlight-0.5.0 libt3widget-1.2.2 tilde-1.1.3; do curl -fLO "https://os.ghalkes.nl/dist/$f.tar.bz2" || break; done
   ```

2. Build and install them all in a folder of their own,
   `~/.local/tilde-starlight`, with the patch added to libt3widget (about
   two minutes):

   ```bash
   sh "$PORTS/cpp/examples/tilde/build.sh" ~/src/tilde-starlight "$HOME/.local/tilde-starlight"
   ```

   It stops with the last lines of the log if a step fails; a missing
   library from the table above is the usual reason.

3. Put `tilde` on your `PATH` (make sure `~/.local/bin` is in it):

   ```bash
   mkdir -p ~/.local/bin && ln -sf ~/.local/tilde-starlight/bin/tilde ~/.local/bin/tilde
   ```

**Turn it on:** it is off unless `TILDE_STARLIGHT` is set:

```bash
TILDE_STARLIGHT=2 tilde file.c
```

To have it every time, add `export TILDE_STARLIGHT=2` to `~/.zshrc` or
`~/.bashrc`.

**Settings** (environment variables, read when Tilde starts):

| Variable | Values |
| --- | --- |
| `TILDE_STARLIGHT` | 1..7: which sky; unset means off |
| `TILDE_STARLIGHT_SPEED` | 1..10, default 3 |
| `TILDE_STARLIGHT_INTENSITY` | 1..10, default 10 |
| `TILDE_STARLIGHT_BG` | the colour to blend the nebula over, as `RRGGBB`, for colour schemes that use the terminal's background |

Tilde's own colour scheme has a blue background, which the nebula is
blended over as it is. With line wrapping on, a line that wraps keeps all
its rows plain.

**Remove it:** `rm -rf ~/.local/tilde-starlight ~/.local/bin/tilde`. A
Tilde from your system's packages is untouched.

## VS Code (also VSCodium and Cursor)

A VS Code extension, in plain JavaScript (no npm, nothing to build).

VS Code extensions cannot draw behind the editor's text, so this extension
does what every background extension does: it adds a script to VS Code's
own window page, inside the app. That has two side effects, both harmless:

* VS Code then shows **"Your Code installation appears to be corrupt"**,
  because that page no longer matches its checksum. Nothing is broken.
  Close the message, or choose **Don't Show Again** (in recent versions it
  is under the message's gear icon).
* **A VS Code update puts the original page back**, and the sky is gone.
  The extension notices when VS Code starts and offers to install itself
  again: click **Install into VS Code**, then reload.

The extension keeps the original page, and its remove command puts it back
byte for byte.

**You need** VS Code 1.80 or newer (VSCodium and Cursor should work the
same; they are untested), installed where your account can change its
files, and `zip` or `python3` (macOS has both; on Linux one of them is
almost always there, else `sudo apt install zip`):

| System | What to check |
| --- | --- |
| macOS | VS Code in `/Applications` is fine (tested with 1.149: macOS let it change its files without asking). If the install command says macOS stopped it, open System Settings, Privacy & Security, **App Management**, turn on Visual Studio Code, and run the command again. |
| Linux, `.deb` or `.rpm` | VS Code lives in `/usr/share/code`, owned by root. Either make it yours once: `sudo chown -R "$USER" /usr/share/code` (an update may need it again), or use the `.tar.gz` download from https://code.visualstudio.com/download unpacked in your home folder (this is how it was tested). |
| Linux, Snap or Flatpak | the app's files are read-only: use the `.tar.gz` instead. |
| Windows (untested) | the user installer (in your profile) works the same; the steps use `sh`, so use Git Bash. |

**Steps**

1. Install the extension. Add `codium` for VSCodium or `cursor` for
   Cursor at the end. It packs the extension and has VS Code install it;
   on macOS it finds VS Code in Applications even when the `code`
   command is not set up. With the Linux `.tar.gz`, give the path of its
   `bin/code` instead (for example `~/VSCode-linux-x64/bin/code`):

   ```bash
   sh "$PORTS/js/examples/vscode/install.sh"
   ```

2. Quit VS Code completely and start it again.

3. Open the Command Palette (Cmd-Shift-P on macOS, Ctrl-Shift-P on Linux)
   and run **Starlight: Install into VS Code**.

4. Click **Reload Window** in the message that follows. The sky is on
   (Starlight 2); close the "corrupt" message.

**Settings** (Settings, search "starlight", or `settings.json`); changes
show within 2 seconds:

| Setting | Values |
| --- | --- |
| `starlight.sky` | 1..7: which sky; 0 turns it off |
| `starlight.speed` | 1..10, default 3 |
| `starlight.intensity` | 1..10, default 10 |
| `starlight.background` | a colour as `#RRGGBB` to blend the nebula over; empty uses the theme's editor background |

Every editor tab and split gets its own sky, cut around the text with the
3-cell margin. The line numbers, the minimap, the cursor line, selections
and search matches keep VS Code's own look.

**Remove it:** run **Starlight: Remove from VS Code**, reload the window,
then uninstall the extension from the Extensions view (or
`code --uninstall-extension helsing.starlight-background`).

## If something goes wrong

* **Colours are blocky or banded:** the editor is not using 24-bit colour.
  See "Use a terminal with 24-bit colour" above. nano and Tilde always
  use the 256-colour palette, so a banded nebula is expected there.
* **"no sky file" or a black sky:** the editor cannot find
  `$PORTS/shared/skies`. Check the path you gave (Vim's `g:backdrop_sky_dir`,
  Neovim's `sky_dir`, Helix's `STARLIGHT_SKIES`, Emacs's
  `starlight-backdrop-sky-directory`).
* **A patch does not apply:** the editor's source has moved on since the
  tested commit. Check out the commit named in that editor's steps.
* **Odd characters instead of stars:** your font lacks the Braille and
  star symbols; any font with them works (Menlo, DejaVu Sans Mono, JetBrains
  Mono, Cascadia Code).
