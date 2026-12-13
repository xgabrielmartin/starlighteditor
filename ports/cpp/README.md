# Starlight: the C++ port

Header-only C++17, standard library only: copy `bgcore.hpp`.

Build with `-ffp-contract=off`, or the compiler may fuse multiply-adds and round differently from the spec.

```cpp
#include "bgcore.hpp"

std::vector<uint8_t> photo = /* shared/skies/starlight1.bin */;
bgcore::Stars stars(seed, photo, bgcore::sky_flags(1));
std::vector<bgcore::Cell> cells;
stars.resize(cols, rows);
if (stars.advance(dt, speed)) stars.paint(theme_bg, intensity, transparent, cells);
```

The comment at the top of the core says what your editor must provide and
how one frame goes; `../SPEC.md` has the exact rules.

## Test

`make test` builds and runs the golden test.

## Examples

See `examples/`: each folder has a README that says how far that editor's
API lets the background go and whether the example was built and run.
