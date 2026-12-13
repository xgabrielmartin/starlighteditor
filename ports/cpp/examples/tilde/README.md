# Tilde: the Starlight background

Tilde draws its text with the libt3widget library, so the patch goes there
(libt3widget 1.2.2) and Tilde 1.1.3 is built against the patched copy.
Tilde's own source is not changed; the sky photos are built into the program.

**Status:** built and run on macOS and Linux.

**Install:** follow [INSTALL.md](../../../INSTALL.md#tilde). Short version,
with the seven release tarballs in `~/src/tilde`:

```bash
sh build.sh ~/src/tilde "$HOME/.local/tilde"
```

then start it with `TILDE_STARLIGHT=2 tilde file.c`.

## Files

| File | What |
| --- | --- |
| `backdrop.h` | the background: environment settings, a ticker thread, the line rule, painting through libt3window |
| `libt3widget.patch` | `src/widgets/editwindow.cc` (paint each row after the text, register each edit window); also drops an unused include from `src/widgets/menu.cc` that recent compilers lack |
| `apply.sh` | copies `backdrop.h` and the C++ core into libt3widget and applies the patch |
| `build.sh` | unpacks, patches, builds and installs Tilde and its six libraries in order, under one prefix |

## Limits

* libt3window has the 256-colour palette only, so the stars look right and the nebula comes out in visible bands.
* With line wrapping on, a line that wraps keeps all its rows plain.
