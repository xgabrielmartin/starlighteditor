# micro: the Starlight background

A patch to micro's source. micro's Lua plugins cannot draw behind the text,
so the background goes into micro's own window drawing and the sky photos are built into the program.

**Status:** built and run on macOS and Linux, on micro commit `6897560`.

**Install:** follow [INSTALL.md](../../../INSTALL.md#micro). Short version:

```bash
sh apply.sh ~/src/micro && cd ~/src/micro && make build
```

then, inside micro, Ctrl-e `set starlight 2`.

## Files

| File | What |
| --- | --- |
| `backdrop.go` | the background: settings, timer, the line rule, drawing the cells |
| `micro.patch` | one line in `internal/display/bufwindow.go` that calls it after each window is drawn |
| `apply.sh` | copies `backdrop.go` and the Go core (`../../bgcore`) into the checkout and applies the patch |

## Limits

* micro's default colour scheme uses the terminal's own background, so the nebula needs your terminal's background colour (its `bg` setting); without it you get only the stars.
* The cursor line keeps micro's plain colour across the screen (`set cursorline off` changes that).
