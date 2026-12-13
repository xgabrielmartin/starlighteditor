# Starlight: the C port

C99 with only the C standard library (`math.h` for `sin`, `exp`, `pow`, `sqrt`). Two files: `bgcore.h` and `bgcore.c`; copy them into your editor.

Build with `-ffp-contract=off`, or the compiler may fuse multiply-adds and round differently from the spec.

```c
#include "bgcore.h"

uint8_t photo[BG_SKY_BYTES];          /* read shared/skies/starlight1.bin */
bg_stars *s = bg_stars_new(seed, photo, bg_sky_flags(1));
bg_cell *cells = malloc(sizeof *cells * cols * rows);
bg_stars_resize(s, cols, rows);
/* every 1/24 s: */
if (bg_stars_advance(s, dt, speed))
    bg_stars_paint(s, theme_bg, intensity, transparent, cells);
```

The comment at the top of the core says what your editor must provide and
how one frame goes; `../SPEC.md` has the exact rules.

## Test

`make test` builds and runs the golden test. `make golden` rewrites the golden frames, only after a deliberate change to `SPEC.md`. `make demo` builds a terminal demo.

## Examples

See `examples/`: each folder has a README that says how far that editor's
API lets the background go and whether the example was built and run.
