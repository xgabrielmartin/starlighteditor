# Kakoune: the Starlight background

A patch to Kakoune's terminal UI. Kakoune's highlighters cannot draw past
the end of a line or on the `~` rows, and kakscript has no timer, so the
background goes into the C++ terminal drawing and the sky photos are built into the program.

**Status:** built and run on macOS and Linux, on Kakoune commit `4599227`.

**Install:** follow [INSTALL.md](../../../INSTALL.md#kakoune). Short version:

```bash
sh apply.sh ~/src/kakoune && cd ~/src/kakoune && make
```

then `set-option global ui_options starlight=2` in your kakrc.

## Files

| File | What |
| --- | --- |
| `backdrop.hh` | the background: reads `ui_options`, applies the line rule, paints the cells, and keeps a Kakoune timer that redraws 24 times a second |
| `kakoune.patch` | hooks in `src/terminal_ui.cc` and `src/terminal_ui.hh`: hand each drawn window to the background, and pass it the `ui_options` |
| `apply.sh` | copies `backdrop.hh` and the C++ core (`../../bgcore.hpp`) into `src/` and applies the patch |

## Limits

* Kakoune's default colour scheme uses the terminal's own background, so the nebula needs your terminal's background colour (its `bg` setting); without it you get only the stars.
