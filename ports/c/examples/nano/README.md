# GNU nano: the Starlight background

A patch to nano's C source (nano has no plugin API) and the sky photos are built into the program.

**Status:** built and run on macOS and Linux, on the nano 9.3 release.

**Install:** follow [INSTALL.md](../../../INSTALL.md#gnu-nano). Short version:

```bash
sh apply.sh ~/src/nano-9.3 && cd ~/src/nano-9.3 && ./configure && make
```

then start it with `NANO_STARLIGHT=2 nano file.c`.

## Files

| File | What |
| --- | --- |
| `backdrop.c` | the background: environment settings, the line rule, painting through ncurses, the 1/24 s wake-up |
| `nano.patch` | `src/winio.c` (paint before each screen update, wait with a timeout), `src/definitions.h` (ncurses' wide-character API), `src/Makefile.in` (`-lm`) |
| `apply.sh` | copies `backdrop.c` and the C core (`../../bgcore.c`, `bgcore.h`) into `src/` and applies the patch |

## Limits

* nano draws with ncurses' 256-colour palette only, so the stars look right and the nebula comes out in visible bands.
* nano draws on the terminal's own background, so the nebula needs your terminal's background colour (its `bg` setting); without it you get only the stars.
* The sky moves while nano waits in the editor, not while a prompt, the help or the file browser is open.
