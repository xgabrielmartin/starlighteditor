# Starlight background: the spec

**Starlight** is the background of Starlight Editor (`se`): a still nebula
photo with twinkling stars and showers of shooting stars, behind the text.

Every port in this folder (C, C++, Lua, Rust, Go) implements this document
and nothing more. Each port must reproduce the golden frames in
`shared/golden/` exactly; see "Golden frames" at the end.

The editor itself does not use this code. Where a port and the editor
differ, it is only in the points listed under "Differences from the
editor".

## 1. The model

A background is a grid of `cols x rows` terminal cells. Each frame the
editor asks it for one *cell* per screen position:

```
cell = { ch: Unicode code point, fg: 0xRRGGBB, bg: 0xRRGGBB }
```

An empty cell is `{ ' ', base, base }`, where `base` is the editor theme's
background colour. A port never draws text: it says what goes *behind*
the text, and the line rule (section 4) says which cells the editor should
leave to the background.

The background has two user settings, each a level from 1 to 10:

* **Intensity** (`STRENGTH`, how far colours move from `base` towards their
  full colour): `0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0`
* **Speed** (a multiplier on time), table given below. Levels outside
  1..10 are clamped.

The driver calls `advance(dt, speed_level)` with the wall-clock seconds since
the last call, then `paint(...)`. `advance` returns whether anything visible
changed, so the editor can skip redraws. The editor calls it 24 times a
second (`1/24` s); any rate works.

## 2. Shared helpers

All arithmetic is IEEE-754 **double** precision. C and C++ builds must turn
off floating-point contraction (`-ffp-contract=off`), since a fused
multiply-add rounds differently.

### round

`round(v) = floor(v + 0.5)`. It is only used on non-negative values.

### mix(a, b, t)

Blend two `0xRRGGBB` colours: `t` is clamped to `0..1`, then for each
channel `round(x + (y - x) * t)`, with `x` from `a` and `y` from `b`.

### hash01(seed, a, b) -> [0, 1)

Every random choice comes from this one stateless hash, built only from
integer `+`, `*`, `%` and `floor` division on values below 2^53. That
makes it exact in every language, including Lua 5.1 and LuaJIT, which have
only doubles and no bit operations.

```
P = 67108859                       # a prime just under 2^26
mix(h):  h = h % P
         h = (h * h + 11) % P
         h = (h * 40503 + floor(h / 4093) + 7) % P
         h = (h * h + 23) % P
         return h
hash01(seed, a, b) = mix(mix(mix(seed) + a) + b * 977 + 1) / P
```

`seed`, `a` and `b` are non-negative integers. Seeds are `0 .. 2^31 - 1`.
`a` must stay below 2^40 and `b` below 2^30 (both always do here).

## 3. Starlight

Ported from Starlight Editor's `src/domain/background.rs` (itself from Urchin's galaxy). A
*sky* is a 168 x 112 RGB photo (`shared/skies/starlightN.bin`, 56448
bytes, row by row). The photo decides the nebula colours and where stars
gather. The nebula never moves; stars twinkle, each on its own rate and
phase; every 21 seconds or so a shower of 2 or 3 shooting stars crosses.

### Sky flags

| Sky | Flags |
|---|---|
| Starlight 1 | `CORE` (Urchin's photo: stars gather round the middle) |
| Starlight 2, 4, 5, 7 | none |
| Starlight 3 | `STARS_ONLY` (pure black `#000000` sky, even scatter) |
| Starlight 6 | `GREEN_ONLY` (star colours limited to greens, teal, white) |

### Constants

```
SPEED_STARS = 0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0
LV = 9 shades per star colour, LIFT = 0.18, FLOOR_STEP = 1
SIZE_BELOW = 0.05, 0.22, 0.50, 0.992
SIZE_BANDS = (7,9) (6,8) (4,6) (3,5) (2,3) (0,2)      # by size 0..5
TWINKLE = (0.12, 1.07)       BIG_CIRCLE_CHANCE = 0.30
GIANT_SHARE = 0.09           GIANT_MIN_MAG = 0.20
BIG_GAP = 8                  STAR_GAP = 2
MIN_GAP = 21  FIRST_AT = 6   SHOWER_OF_THREE = 0.35
SHOWER_STAGGER = (0.15, 1.1) METEOR_SPEED = (5.5, 7.0)
SPREAD = (2, 6)              TRAIL = 4    FLARE_FALL = 3.0
TAU = 2 * pi
```

Glyphs:

```
BRAILLE = U+2801 U+2802 U+2804 U+2840 U+2808 U+2810 U+2820 U+2880
SIZED   = . · ∙ •               (U+002E U+00B7 U+2219 U+2022)
GIANT   = ✧ ☆ ✦ ★ ✴             (U+2727 U+2606 U+2726 U+2605 U+2734)
HEAD    = ✦
TRAIL_GLYPHS (by distance behind the head 1..4) = • ∙ · .
```

Star colours (9 kinds: red, gold, blue, white, violet, green, cyan, teal,
sea), 6 stops each, dark to light:

```
4a0b1b 6e1129 931a38 b8284a dd4a66 f58a9c
6b4d0c 9a7213 c79a1c e6b930 f7d25f fff0b3
14214f 1d3377 2b4aa3 3f66d0 6b91ee a9c2ff
4a4a55 7b7b88 a9a9b6 d2d2dc eeeef5 ffffff
2e1058 44198a 5e2cb8 7a4fd9 9d7cf0 c8b4ff
123a1c 1b5a2a 2a8040 45a85c 71cc86 aef0bd
0a4a66 0c6e96 1294c4 2cb8ea 6fd6ff bdeeff
16604f 23917b 3cc2a6 62e6c6 9bf7de d4fff2
0b4647 106d6f 1a9a9a 2ec4c0 63e3dc b0f7f2
```

`RAMP[kind][s]` for `s = 0..8`: `pos = s / 8 * 5`, `i = min(floor(pos), 4)`,
`RAMP = mix(stop[i], stop[i+1], pos - i)`.
Shooting-star colours: `TRAIL_A = RAMP[6][6]`, `TRAIL_B = ffffff`.

### Photo lookup

The photo covers the screen like CSS `object-fit: cover`, counting each
cell as 1 wide and 2 tall:

```
win_w = cols, win_h = 2 * rows, img_w = 168, img_h = 112
scale = max(win_w / img_w, win_h / img_h)
u = (x + 0.5) / scale + (img_w - win_w / scale) / 2
v = 2 * (y + 0.5) / scale + (img_h - win_h / scale) / 2
u = clamp(u - 0.5, 0, img_w - 1.001)
v = clamp(v - 0.5, 0, img_h - 1.001)
iu = floor(u), iv = floor(v), fu = u - iu, fv = v - iv
rgb = bilinear blend of pixels (iu,iv) (iu+1,iv) (iu,iv+1) (iu+1,iv+1)
      per channel: lerp(lerp(p00, p10, fu), lerp(p01, p11, fu), fv)
```

`lerp(a, b, t) = a + (b - a) * t`. Pixel reads are bounds checked: a pixel
outside the 56448 bytes counts as 0.

### Clouds (how much nebula a colour holds)

```
hi = max(r,g,b), lo = min(r,g,b), d = hi - lo
hue = 230                          if d <= 0
      60 * fmod6((g - b) / d)      if hi == r     (fmod6 = Euclidean mod 6)
      60 * ((b - r) / d + 2)       if hi == g
      60 * ((r - g) / d + 4)       otherwise
AT = (10,60) (295,55) (232,38) (188,32)          # (centre, reach)
w[j] = max(1 - min(gap, 360 - gap) / reach, 0),  gap = |hue - centre|
lum = 0.2126 r + 0.7152 g + 0.0722 b
strength = clamp(lum / 95, 0, 1) ^ 0.6
total = sum(w)
clouds = total <= 0 ? strength : sum over j of (w[j] / total * strength)
```

Only the sum of the four clouds is used, so ports may keep just the sum.
When `total <= 0` the sum is `strength`.

### Building the field

Done once per size, seed and sky. For each row `y`, then each column `x`,
with `idx = y * cols + x`:

```
aspect = 2 * rows / max(cols, 1)
px = (x + 0.5) / cols - 0.5
py = ((y + 0.5) / rows - 0.5) * aspect
dx = (px - 0.03) / 0.15
dy = (py + 0.01) / min(0.15, 0.40 * aspect)
dc = sqrt(dx*dx + dy*dy)
rgb = photo lookup (x, y)                       # kept per cell for paint
hollow = CORE ? exp(-(dc*dc*dc))
              : clamp((lum(rgb) - 35) / 90, 0, 1)
p = STARS_ONLY ? 0.20 : 0.15 + 0.16 * min(clouds(rgb), 1) + 0.14 * hollow
u1..u4 = hash01(seed, idx, 1..4)
if u1 >= p: no star here
mag  = clamp(u2 ^ 2.3 + 0.30 * hollow * u2, 0, 1)
size = first i with mag < SIZE_BELOW[i], else 4
if size == 4 and hash01(seed, idx, 18) > BIG_CIRCLE_CHANCE: size = 3
dot  = floor(hash01(seed, idx, 16) * 8) % 8
if u3 < GIANT_SHARE and mag > GIANT_MIN_MAG:
    size = 5
    big  = (mag - GIANT_MIN_MAG) / (1 - GIANT_MIN_MAG)
    dot  = min(floor(big * 3 + hash01(seed, idx, 17) * 2), 4)
weights = 0.24(1-h)+0.04h, 0.07, 0.14+0.60h, 0.06+0.18h, 0.15,
          0.07(1-h)+0.02h, 0.08+0.08h, 0.07+0.08h, 0.07+0.08h    (h = hollow)
kind = first k where u4 <= running sum of weights[k] / total, else 3
if GREEN_ONLY: kind = [5,7,8,3,5,8,8,7,8][kind]
(lo, hi) = SIZE_BANDS[size]
band = min(lo + floor(hash01(seed, idx, 10) * (hi - lo + 1)), hi)
rate = lerp(0.12, 1.07, (band / 9) ^ 1.15) * lerp(0.7, 1.3, hash01(seed, idx, 11))
p1   = hash01(seed, idx, 12) * TAU
p2   = hash01(seed, idx, 13) * TAU
```

The running sum is `acc = acc + weights[k] / total`, in order.

After all cells:

* If not `CORE`, **spread big stars**: walk the stars in the order made;
  for a star of size >= 4, if the last *kept* big star on the same row is
  fewer than `BIG_GAP` columns to the left, make it `size = 1` and
  `mag = min(mag, 0.22)`; otherwise it becomes that row's last big star.
* If `STARS_ONLY`, **space out**: drop any star that is fewer than
  `STAR_GAP` columns right of a kept star on the same row.

A star's glyph: size 0 is `BRAILLE[dot % 8]`, size 5 is `GIANT[dot % 5]`,
sizes 1..4 are `SIZED[size - 1]`.

### Twinkle

Each star keeps a shown shade `step` (starts at 0, meaning not drawn) and
a `flare` (starts at 0).

```
level(star, t, flare):
    tw = (0.5 + 0.5 * sin(TAU*rate*t + p1) * sin(TAU*0.41*rate*t + p2)) * 1.25
    tw = clamp(tw, 0, 1)
    flicker = (tw - 0.5) * 2 * 0.38 * (0.30 + 0.70 * sqrt(mag))
    return clamp(mag * 0.62 + 0.12 + flicker + 0.55 * flare, 0, 1)

want = clamp(round((LIFT + (1 - LIFT) * level) * 8), FLOOR_STEP, 8)
sticky: step = want  if want == 0 or want == 8 or |want - step| >= 2
        (otherwise step stays as it is)
```

The sticky rule keeps a star from flickering between two neighbouring
shades. Stars twinkle out of step with each other; there is no shared beat.

### Shooting stars

Galaxy time `t` starts at 0. Each meteor has a `start` time, a `path` of
cells, a `speed` (cells per second) and a position `s` (starts at 0).
`last_meteor` starts at `FIRST_AT - MIN_GAP`; `spawned` (a counter) at 0.

**Plan** meteor number `n` going right or left (none if `cols < 4` or
`rows < 3`):

```
span   = 6 - 2 + 1
across = 2 + floor(hash01(seed, n, 5) * span) % span        # columns per row
x0     = floor(hash01(seed, n, 2) * cols) % cols
y0     = floor(hash01(seed, n, 6) * max(floor(rows / 3), 1))
path   = for i = 0, 1, ... with y = y0 + i < rows:
             x = right ? x0 + i*across : x0 - i*across
             stop at the first x outside 0..cols-1
if len(path) < 3:   # too near the edge it heads for: start from the other side
    x0 = right ? floor(hash01(seed, n, 3) * cols * 0.4)
               : cols - 1 - floor(hash01(seed, n, 3) * cols * 0.4)
    rebuild the path the same way
no meteor if len(path) < 3
speed = lerp(5.5, 7.0, hash01(seed, n, 4))
```

**Shower** at time `t` (wave `w = spawned`):

```
count = hash01(seed, w, 900) < 0.35 ? 3 : 2
first_right = hash01(seed, w, 901) < 0.5
start = t
repeat count times (k = 0, 1, ...):
    n = spawned; spawned += 1
    right = (k == 0 or hash01(seed, n, 902) < 0.5) ? first_right : !first_right
    plan meteor n; if there is one, its start = start; add it
    start += lerp(0.15, 1.1, hash01(seed, n, 903))
```

### Advance (dt, speed_level)

```
dt = min(dt, 0.25) * SPEED_STARS[level]
t  = t + dt
had_trails = trails not empty
-- move meteors --
trails = empty
for each meteor: if t >= start: s = s + speed * dt
remove meteors with floor(s) >= len(path) + TRAIL
if no meteors and t - last_meteor >= MIN_GAP: last_meteor = t; shower(t)
every flare = max(flare - FLARE_FALL * dt, 0)
for each meteor (in order) with t >= start:
    i = floor(s)
    for back = 0 .. TRAIL:
        if i - back is a valid path index:
            (x, y) = path[i - back]
            back == 0: add trail (x, y, HEAD, 1)
            else:      add trail (x, y, TRAIL_GLYPHS[back-1], 1 - back / 5)
    if i is a valid path index, with (hx, hy) = path[i]:
        every star with y == hy and |x - hx| <= 1 gets flare = 1
-- stars --
changed = had_trails or trails not empty
for each star: update its step (Twinkle); changed if it moved
return changed
```

### Paint (base, intensity, transparent)

```
s     = STRENGTH[intensity]
wash  = (transparent or STARS_ONLY) ? 0 : s
star  = min(s * 1.6, 1)
black = STARS_ONLY and not transparent
each cell: bg = black ? 000000
                      : mix(base, rgb8(photo rgb of the cell), wash)
           fg = bg, ch = ' '
           (rgb8: each channel clamp(round(v), 0, 255))
each star with step > 0: ch = glyph, fg = mix(bg, RAMP[kind][step], star)
each trail in order:     ch = glyph,
                         hot = mix(TRAIL_A, TRAIL_B, min(v * 1.25, 1))
                         fg  = mix(bg, hot, min((0.25 + v * 1.1) * max(star, 0.6), 1))
```

`transparent` is the editor's "use the terminal's own background" setting:
only glyphs are painted, so the nebula wash is skipped and cells keep
`base`.

## 4. The line rule

With a background on, the background shows around the text, not under it:

* Spaces and tabs **before the first** and **after the last** visible
  character of a line show the background.
* **Three cells** of the theme's solid background sit just before the first
  and just after the last character (a margin, so the animation never
  touches a letter). The leading margin is cut off at column 0.
* Everything **between** the first and last character, spaces included,
  is the theme's solid background (with the editor's own text on it).
* A **blank** line (empty or only spaces and tabs) is all background.
* Line 1 is no different: the sky shows on the first row too.
* Rows past the end of the file are blank lines.

In display columns of the line (tabs expanded):

```
first = display column of the first character that is not ' ' or '\t'
end   = display column just after the last such character
solid = [max(first - 3, 0), end + 3)        # empty for a blank line
```

Screen column `x` of a row scrolled sideways by `scroll` shows the
background when `x + scroll` is outside `solid`.

Display width: a tab moves to the next multiple of the tab width (the
editor uses 4). The helper `line_span` counts every other code point as 1
cell, except East Asian wide ranges (2 cells): `U+1100-115F`,
`U+2E80-303E`, `U+3041-33FF`, `U+3400-4DBF`, `U+4E00-9FFF`,
`U+A000-A4CF`, `U+AC00-D7A3`, `U+F900-FAFF`, `U+FE30-FE4F`,
`U+FF00-FF60`, `U+FFE0-FFE6`, `U+1F300-1F64F`, `U+1F900-1F9FF`,
`U+20000-3FFFD`. Editors that know their own widths (most do) should pass
their own `first` and `end` to `solid_span` instead.

Selections and search highlights keep their own colour wherever they are:
that is the editor's business, not the background's.


## 5. Differences from the editor

The ports keep every rule above. These differ, on purpose:

* **Random numbers.** The editor seeds `xorshift64*` and a 64-bit
  SplitMix-style hash from the clock. The ports use `hash01` above so Lua
  (doubles only, no bit operations) gets the same numbers as C and Rust.
  Same seed, same frame, in every language; but not the editor's frames.
* **Precision.** The editor uses 32-bit floats; the ports use doubles.

## 6. Golden frames

`shared/cases.txt` lists test cases; `shared/golden/<case>.txt` holds the
frames every port must produce. A case is a block of `key value` lines:

```
case <name>
kind stars
size <cols> <rows>
seed <n>
intensity <1-10>
speed <1-10>
sky <1-7>
transparent 0 | 1
base <rrggbb>
tab <n>
snap <frame> [<frame> ...]        frames after which to dump, ascending
lines
<text lines, verbatim, one per row; tabs are real tabs>
end
```

Each frame is `advance(1/24, speed)` then (at a snap) `paint`, and the
line rule is applied to the text lines (rows without a line are blank).

The golden file is:

```
case <name>
frame <n>
<one line per row: cells separated by single spaces>
...
```

A cell is `T` where the line rule leaves it to the editor's text and
theme background, otherwise `<codepoint hex, upper case, at least 4
digits>/<fg rrggbb>/<bg rrggbb>`, e.g. `FF71/1f7a1f/101c14` or
`0020/101c14/101c14`. Each port's test writes this text and compares it
byte for byte with the golden file. The C test can rewrite the goldens
(`make golden`) when the spec changes on purpose.

Results depend on the platform's `sin`, `exp`, `pow` and `sqrt` only in
the last bit, which would have to land exactly on a rounding boundary to
change a cell. The goldens were made and checked on macOS (arm64).
