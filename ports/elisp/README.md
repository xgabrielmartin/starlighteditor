# Starlight for Emacs (pure Emacs Lisp)

A Starlight background for GNU Emacs: a still nebula photo, twinkling stars
and now and then a shower of shooting stars, drawn around your text. No
modules, no compiler, no packages from ELPA.

| File | What |
| --- | --- |
| `starlight-core.el` | the core: computes frames, draws nothing |
| `starlight-backdrop.el` | the minor mode that draws the sky in the selected window |
| `test-golden.el` | checks the core against `../shared/golden/` |

The top of each file says what it needs to work in Emacs.

Step-by-step install, with the tools for each system: [INSTALL.md](../INSTALL.md#emacs).

## Turn it on

```elisp
(add-to-list 'load-path "/path/to/starlighteditor/ports/elisp")
(require 'starlight-backdrop)
(setq starlight-backdrop-sky 2)        ; Starlight 1..7
(starlight-backdrop-mode 1)            ; M-x starlight-backdrop-mode toggles it
```

The sky photos are read from `../shared/skies`. If you copy the `.el` files
somewhere else, copy the photos too and set `starlight-backdrop-sky-directory`.

Settings: `starlight-backdrop-sky` (1..7), `starlight-backdrop-intensity`
(1..10), `starlight-backdrop-speed` (1..10), `starlight-backdrop-fps`
(24), `starlight-backdrop-merge` (6, see below). Byte-compile the two files
(`M-x byte-compile-file`, or `emacs --batch -Q -L . -f batch-byte-compile *.el`):
run from source they are several times slower and make far more garbage.

## Test

```bash
emacs --batch -Q -l test-golden.el
```

All 8 checks (7 Starlight cases and the hash) pass on Emacs 31.1, macOS.

## How it was tried

Emacs 31.1 on macOS (Apple silicon), `tango-dark` theme, a short C file.

| Where | Window | CPU (one core) |
| --- | --- | --- |
| terminal, `emacs -nw`, truecolor | 80 x 24 | about 24% (speed 3), 27% (speed 10) |
| Emacs app | 100 x 32 | about 45% at 24 frames a second; about 35% with `starlight-backdrop-fps` 12 |
| either | | 0% when the mode is off |

The core itself is cheap (2-3 ms a frame for 120 x 45, byte-compiled). Most
of the time goes to Emacs redrawing the screen: the nebula has a different
colour in almost every cell, and the stars change every frame. The mode
measures how long each frame took and waits at least that long before the
next, and it skips frames while keys are waiting, so typing never lags; on a
slow display it simply shows fewer frames a second.

`starlight-backdrop-merge` lets neighbouring cells whose colours differ by
at most 6 (out of 255) share one face. You cannot see the difference, and
it cuts Emacs's redraw time about three times in the app. Set it to 0 to
draw every cell exactly as the spec says.

In the app, characters the default font lacks come from fallback fonts at
those fonts' own widths. On macOS with Menlo the Braille dots (the faintest
stars) come from Apple Braille, one pixel too wide, which made sky rows
wrap and wobble. The mode measures each star glyph once per font: a glyph
that is too wide is swapped for a close stand-in (`˙`, `·`, `.`, `+`, `*`),
and one that is too narrow gets a thin pad after it, so every cell sits
exactly on its column. In a terminal nothing changes.

With no theme background (a terminal using its own colours), only the stars
are drawn, over the terminal's background, like the editors' "transparent"
setting.

## Known limits

* The selected window only.
* A wrapped line wider than the window gets sky only at its start; with
  `truncate-lines` it gets none after the text.
* Trailing spaces and tabs show as sky, as the line rule says.
* Variable-pitch fonts and text scaling (C-x C-+) break the columns.
* Resizing the window rebuilds the star field (25-50 ms at 120 x 45).
