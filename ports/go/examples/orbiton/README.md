# Orbiton: the Starlight background

**Status: built and run.** Tested on Orbiton `7f656ae` (December 2026),
Go 1.27.4, macOS, in kitty and in Neovim's terminal.

| File | What |
| --- | --- |
| `backdrop.go` | the Orbiton side: paints the sky, runs the 24 fps ticker (its header says what it needs) |
| `orbiton.patch` | the two one-line hooks in Orbiton's source |
| `apply.sh` | puts everything in place in an Orbiton checkout |

Step-by-step install, with the tools for each system: [INSTALL.md](../../../INSTALL.md#orbiton).

## Build

```bash
git clone https://github.com/xyproto/orbiton
```

```bash
sh apply.sh /path/to/orbiton
```

```bash
cd /path/to/orbiton/v2 && go build -o o .
```

`apply.sh` copies `backdrop.go` into `v2/`, the core (`../../bgcore/bgcore.go`)
into `v2/bgcore/` and the seven sky photos into `v2/skies/` (they are built
into the binary), then applies the patch. Nothing is downloaded: the core
becomes part of Orbiton's own module, so Orbiton's vendored build works as
it is.

## Run

```bash
ORBITON_STARLIGHT=2 ./o main.go
```

| Variable | Meaning |
| --- | --- |
| `ORBITON_STARLIGHT` | the sky, 1..7; unset means off |
| `ORBITON_STARLIGHT_SPEED` | 1..10, default 3 |
| `ORBITON_STARLIGHT_INTENSITY` | 1..10, default 10 |
| `ORBITON_STARLIGHT_BG` | your terminal's background as `RRGGBB`, to get the nebula |

Most Orbiton themes use the terminal's own background, whose colour a
program cannot know. Then only the stars are drawn. Set
`ORBITON_STARLIGHT_BG` to that colour and the nebula is blended over it too.

## How it hooks in

Orbiton draws every visible row in full in `(*Editor).WriteLines`. The hook
at its end looks at what Orbiton drew on each row, keeps the line rule's 3
plain cells either side of the text, and paints the sky into the blank cells
outside. Reading the drawn row instead of the line text means tabs, wide
characters and horizontal scrolling need no special handling. A goroutine
started after the first redraw advances the sky 24 times a second and, when
it moved, redraws the lines under Orbiton's own `redrawMutex`, then puts the
status message and the cursor back.

## Results

Typing, moving and status messages work as usual. 80 x 24, measured from
outside the process:

| Speed | Frames a second | Orbiton CPU | Sent to the terminal |
| --- | --- | --- | --- |
| 3 | 24 | about 3% | about 220 KB/s |
| 10 | 24 | about 5% | about 720 KB/s |

Plain Orbiton sends nothing while idle; the terminal emulator does the rest
of the work, so a fast terminal (kitty, Ghostty, WezTerm) helps.

## Limits

- Book mode, the debugger, block editing and menus pause the sky.
- Cells Orbiton colours without a character (some themes' current line,
  multi-cursor blocks) can be painted over when more than 3 cells from text.
- The function name Orbiton shows at the top right goes away on the next
  sky frame.
