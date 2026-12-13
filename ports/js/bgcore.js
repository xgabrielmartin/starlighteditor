// bgcore.js: the Starlight background (star field and still nebula) for text editors.
//
// Copyright (c) 2026 Helsing. MIT license (see ../LICENSE).
//
// Plain JavaScript (ES2017), no dependencies: it runs in Node, in a browser
// page and inside VS Code's window. Load it with require("./bgcore.js") in
// Node, or as a <script>, which defines the global `bgcore`. It never draws:
// each frame it fills three flat arrays (glyph code point, fg, bg; 0-based,
// row by row) with what goes *behind* the editor's text. The line rule
// (lineSpan / solidSpan) says which cells the editor keeps for its own text.
//
// Everything follows ../SPEC.md; section names in the comments match.
//
//   const bg = require("./bgcore.js");
//   const stars = new bg.Stars(seed, photoBytes, bg.skyFlags(n));
//   stars.resize(cols, rows);
//   const out = bg.newFrame();
//   if (stars.advance(dt, speed)) stars.paint(themeBg, intensity, false, out);
//   // out.ch[i], out.fg[i], out.bg[i] for i = y * cols + x
//
// INTEGRATING INTO AN EDITOR: what your editor has to give this core
//
//  1. Drawing one cell. A way to put a character with a 24-bit foreground
//     and background at a cell position (x, y), behind or after the
//     editor's own text.
//  2. The theme background, as 0xRRGGBB. If there is none (a see-through
//     window), pass 0 and transparent = true: then only the stars are
//     painted, with no nebula wash.
//  3. A timer, about 24 times a second, that calls stars.advance(dt, speed)
//     with dt = seconds since the last call, then stars.paint, then redraws.
//     stars.advance returns false when nothing moved.
//  4. For each visible row, where the text shown there starts and ends in
//     columns (or the line's text, the tab width and the sideways scroll,
//     for lineSpan). Everything outside that, less a 3-cell margin, is
//     background.
//  5. One sky photo, shared/skies/starlightN.bin (N = 1..7, 168 x 112 RGB,
//     56448 bytes) as a Uint8Array, and bg.skyFlags(N).
//
// Speed and intensity are levels 1..10. The working example for a real
// editor is in examples/vscode.

(function (root, factory) {
  const M = factory();
  if (typeof module === "object" && module.exports) module.exports = M;
  else root.bgcore = M;
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  const floor = Math.floor, sqrt = Math.sqrt, sin = Math.sin, exp = Math.exp, abs = Math.abs;
  const min = Math.min, max = Math.max, pow = Math.pow;

  const M = {};
  M.LEVELS = 10;
  const STRENGTH = [0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0];

  // ============================================================== helpers

  function levelIndex(level) {
    level = floor(level);
    return level < 1 ? 0 : level > 10 ? 9 : level - 1;
  }
  function clamp(v, lo, hi) { return v < lo ? lo : v > hi ? hi : v; }
  // The spec's round: only ever used on non-negative values.
  function round(v) { return floor(v + 0.5); }
  function lerp(a, b, t) { return a + (b - a) * t; }

  /** Intensity 1..10 as a blend strength 0.05..1. */
  M.strength = function (level) { return STRENGTH[levelIndex(level)]; };

  /** Blend two 0xRRGGBB colours; t is clamped to 0..1. */
  function mix(a, b, t) {
    t = clamp(t, 0, 1);
    let out = 0;
    for (const unit of [65536, 256, 1]) {
      const x = floor(a / unit) % 256, y = floor(b / unit) % 256;
      out += round(x + (y - x) * t) * unit;
    }
    return out;
  }
  M.mix = mix;

  // hash01: integer-only maths on doubles below 2^53, so every language gets
  // the same bits. JavaScript's % on numbers is an exact fmod.
  const P = 67108859;
  function hmix(h) {
    h = h % P;
    h = (h * h + 11) % P;
    h = (h * 40503 + floor(h / 4093) + 7) % P;
    h = (h * h + 23) % P;
    return h;
  }
  /** The one random source: a stateless hash of three non-negative integers
   *  to [0, 1). seed < 2^31, a < 2^40, b < 2^30. */
  function hash01(seed, a, b) { return hmix(hmix(hmix(seed) + a) + b * 977 + 1) / P; }
  M.hash01 = hash01;

  /** A frame to paint into: three flat arrays, one entry per cell. */
  M.newFrame = function () { return { ch: [], fg: [], bg: [] }; };

  // ============================================================== starlight

  M.SKY_W = 168; M.SKY_H = 112; M.SKY_BYTES = 168 * 112 * 3;

  /** The flags for Starlight 1..7. */
  M.skyFlags = function (n) { return { core: n === 1, starsOnly: n === 3, greenOnly: n === 6 }; };

  const SPEED_STARS = [0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0];
  const TAU = 6.283185307179586;
  const LV = 9, LIFT = 0.18, TRAIL = 4;
  const BIG_GAP = 8, STAR_GAP = 2;
  const MIN_GAP = 21, FIRST_AT = 6, FLARE_FALL = 3;
  const SIZE_BELOW = [0.05, 0.22, 0.50, 0.992];
  const SIZE_BANDS = [[7, 9], [6, 8], [4, 6], [3, 5], [2, 3], [0, 2]]; // by size 0..5
  const BRAILLE = [0x2801, 0x2802, 0x2804, 0x2840, 0x2808, 0x2810, 0x2820, 0x2880];
  const SIZED = [0x2E, 0x00B7, 0x2219, 0x2022]; // . · ∙ •
  const GIANT = [0x2727, 0x2606, 0x2726, 0x2605, 0x2734]; // ✧ ☆ ✦ ★ ✴
  const HEAD = 0x2726;
  const TRAIL_GLYPHS = [0x2022, 0x2219, 0x00B7, 0x2E]; // • ∙ · .
  const GREEN_KIND = [5, 7, 8, 3, 5, 8, 8, 7, 8];
  const STAR_COLORS = [
    [0x4a0b1b, 0x6e1129, 0x931a38, 0xb8284a, 0xdd4a66, 0xf58a9c], // red
    [0x6b4d0c, 0x9a7213, 0xc79a1c, 0xe6b930, 0xf7d25f, 0xfff0b3], // gold
    [0x14214f, 0x1d3377, 0x2b4aa3, 0x3f66d0, 0x6b91ee, 0xa9c2ff], // blue
    [0x4a4a55, 0x7b7b88, 0xa9a9b6, 0xd2d2dc, 0xeeeef5, 0xffffff], // white
    [0x2e1058, 0x44198a, 0x5e2cb8, 0x7a4fd9, 0x9d7cf0, 0xc8b4ff], // violet
    [0x123a1c, 0x1b5a2a, 0x2a8040, 0x45a85c, 0x71cc86, 0xaef0bd], // green
    [0x0a4a66, 0x0c6e96, 0x1294c4, 0x2cb8ea, 0x6fd6ff, 0xbdeeff], // cyan
    [0x16604f, 0x23917b, 0x3cc2a6, 0x62e6c6, 0x9bf7de, 0xd4fff2], // teal
    [0x0b4647, 0x106d6f, 0x1a9a9a, 0x2ec4c0, 0x63e3dc, 0xb0f7f2], // sea
  ];

  // RAMP[kind][shade]: 9 shades per colour from its 6 stops.
  const RAMP = [];
  for (let k = 0; k < 9; k++) {
    RAMP[k] = [];
    for (let i = 0; i < LV; i++) {
      const pos = i / (LV - 1) * 5, j = min(floor(pos), 4);
      RAMP[k][i] = mix(STAR_COLORS[k][j], STAR_COLORS[k][j + 1], pos - j);
    }
  }
  const TRAIL_A = RAMP[6][6], TRAIL_B = STAR_COLORS[3][5];

  function lum(c) { return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; }

  // Clouds: how much nebula a colour holds (the sum of the four clouds).
  const CLOUD_AT = [[10, 60], [295, 55], [232, 38], [188, 32]];
  function clouds(rgb) {
    const r = rgb[0], g = rgb[1], b = rgb[2];
    const hi = max(r, g, b), lo = min(r, g, b), d = hi - lo;
    let hue;
    if (d <= 0) hue = 230;
    else if (hi === r) {
      let m = ((g - b) / d) % 6;
      if (m < 0) m += 6; // Euclidean mod 6
      hue = 60 * m;
    } else if (hi === g) hue = 60 * ((b - r) / d + 2);
    else hue = 60 * ((r - g) / d + 4);
    const w = [];
    let total = 0;
    for (let j = 0; j < 4; j++) {
      const gap = abs(hue - CLOUD_AT[j][0]);
      w[j] = max(1 - min(gap, 360 - gap) / CLOUD_AT[j][1], 0);
      total += w[j];
    }
    const strength = pow(clamp(lum(rgb) / 95, 0, 1), 0.6);
    if (total <= 0) return strength;
    let sum = 0;
    for (let j = 0; j < 4; j++) sum += w[j] / total * strength;
    return sum;
  }

  function starLevel(st, t, flare) {
    let tw = (0.5 + 0.5 * sin(TAU * st.rate * t + st.p1) * sin(TAU * 0.41 * st.rate * t + st.p2)) * 1.25;
    tw = clamp(tw, 0, 1);
    const flicker = (tw - 0.5) * 2 * 0.38 * (0.30 + 0.70 * sqrt(st.mag));
    return clamp(st.mag * 0.62 + 0.12 + flicker + 0.55 * flare, 0, 1);
  }

  function glyphOf(st) {
    if (st.size === 0) return BRAILLE[st.dot % 8];
    if (st.size === 5) return GIANT[st.dot % 5];
    return SIZED[st.size - 1];
  }

  function rgb8(c) {
    return clamp(round(c[0]), 0, 255) * 65536 + clamp(round(c[1]), 0, 255) * 256 + clamp(round(c[2]), 0, 255);
  }

  class Stars {
    /** photo: the sky file's bytes (Uint8Array or array). flags: skyFlags(n). */
    constructor(seed, photo, flags) {
      this.seed = floor(seed) % 2147483648;
      this.photo = photo;
      this.flags = flags;
      this.cols = 0; this.rows = 0;
      this.rgb = []; this.stars = []; this.steps = []; this.flare = [];
      this.meteors = []; this.trails = [];
      this.spawned = 0; this.lastMeteor = FIRST_AT - MIN_GAP; this.time = 0;
    }

    // Photo lookup: the photo covers the screen; a cell is 1 wide, 2 tall.
    px(i, j, c) {
      const b = this.photo[(j * 168 + i) * 3 + c];
      return b === undefined ? 0 : b;
    }

    photoAt(x, y) {
      const winW = this.cols, winH = 2 * this.rows;
      const scale = max(winW / 168, winH / 112);
      let u = (x + 0.5) / scale + (168 - winW / scale) / 2;
      let v = (2 * (y + 0.5)) / scale + (112 - winH / scale) / 2;
      u = clamp(u - 0.5, 0, 168 - 1.001);
      v = clamp(v - 0.5, 0, 112 - 1.001);
      const iu = floor(u), iv = floor(v), fu = u - iu, fv = v - iv;
      const rgb = [];
      for (let c = 0; c < 3; c++) {
        rgb[c] = lerp(lerp(this.px(iu, iv, c), this.px(iu + 1, iv, c), fu),
          lerp(this.px(iu, iv + 1, c), this.px(iu + 1, iv + 1, c), fu), fv);
      }
      return rgb;
    }

    // Building the field: one pass over the cells, row by row.
    buildField() {
      const cols = this.cols, rows = this.rows, seed = this.seed, f = this.flags;
      const rgbs = [];
      let stars = [];
      const aspect = 2 * rows / max(cols, 1);
      for (let y = 0; y < rows; y++) {
        for (let x = 0; x < cols; x++) {
          const idx = y * cols + x;
          const px = (x + 0.5) / cols - 0.5;
          const py = ((y + 0.5) / rows - 0.5) * aspect;
          const dx = (px - 0.03) / 0.15;
          const dy = (py + 0.01) / min(0.15, 0.40 * aspect);
          const dc = sqrt(dx * dx + dy * dy);
          const rgb = this.photoAt(x, y);
          rgbs[idx] = rgb;
          const hollow = f.core ? exp(-(dc * dc * dc)) : clamp((lum(rgb) - 35) / 90, 0, 1);
          const p = f.starsOnly ? 0.20 : 0.15 + 0.16 * min(clouds(rgb), 1) + 0.14 * hollow;
          const u1 = hash01(seed, idx, 1), u2 = hash01(seed, idx, 2);
          const u3 = hash01(seed, idx, 3), u4 = hash01(seed, idx, 4);
          if (u1 < p) {
            const mag = clamp(pow(u2, 2.3) + 0.30 * hollow * u2, 0, 1);
            let size = 0;
            while (size < 4 && !(mag < SIZE_BELOW[size])) size++;
            if (size === 4 && hash01(seed, idx, 18) > 0.30) size = 3;
            let dot = floor(hash01(seed, idx, 16) * 8) % 8;
            if (u3 < 0.09 && mag > 0.20) {
              size = 5;
              const big = (mag - 0.20) / (1 - 0.20);
              dot = min(floor(big * 3 + hash01(seed, idx, 17) * 2), 4);
            }
            // Star colour: white and blue gather in the glow, red outside.
            const h = hollow;
            const w = [0.24 * (1 - h) + 0.04 * h, 0.07, 0.14 + 0.60 * h, 0.06 + 0.18 * h, 0.15,
              0.07 * (1 - h) + 0.02 * h, 0.08 + 0.08 * h, 0.07 + 0.08 * h, 0.07 + 0.08 * h];
            let total = 0, acc = 0, kind = 3;
            for (let k = 0; k < 9; k++) total += w[k];
            for (let k = 0; k < 9; k++) {
              acc += w[k] / total;
              if (u4 <= acc) { kind = k; break; }
            }
            if (f.greenOnly) kind = GREEN_KIND[kind];
            const lo = SIZE_BANDS[size][0], hi = SIZE_BANDS[size][1];
            const band = min(lo + floor(hash01(seed, idx, 10) * (hi - lo + 1)), hi);
            stars.push({
              x, y, mag, size, kind, dot,
              rate: lerp(0.12, 1.07, pow(band / 9, 1.15)) * lerp(0.7, 1.3, hash01(seed, idx, 11)),
              p1: hash01(seed, idx, 12) * TAU,
              p2: hash01(seed, idx, 13) * TAU,
            });
          }
        }
      }
      // Spread big stars: no two within BIG_GAP columns on a row.
      if (!f.core) {
        let row = -1, last = 0;
        for (const st of stars) {
          if (st.size >= 4) {
            if (st.y === row && st.x - last < BIG_GAP) {
              st.size = 1;
              st.mag = min(st.mag, SIZE_BELOW[1]);
            } else { row = st.y; last = st.x; }
          }
        }
      }
      // Space out: on the plain black sky no star sits right next to a kept one.
      if (f.starsOnly) {
        const kept = [];
        for (const st of stars) {
          const prev = kept[kept.length - 1];
          if (!prev || prev.y !== st.y || st.x - prev.x >= STAR_GAP) kept.push(st);
        }
        stars = kept;
      }
      this.rgb = rgbs; this.stars = stars;
      this.steps = new Array(stars.length).fill(0);
      this.flare = new Array(stars.length).fill(0);
    }

    /** Builds a new star field for the size. */
    resize(cols, rows) {
      this.cols = max(floor(cols), 0); this.rows = max(floor(rows), 0);
      this.meteors = []; this.trails = [];
      this.buildField();
    }

    // One cell per row, `across` columns sideways, until it leaves the screen.
    path(x0, y0, across, right) {
      const path = [];
      let i = 0;
      for (let y = y0; y < this.rows; y++) {
        const x = right ? x0 + i * across : x0 - i * across;
        if (x < 0 || x >= this.cols) break;
        path.push([x, y]);
        i++;
      }
      return path;
    }

    // Plan meteor n; null if it would be shorter than 3 cells.
    plan(n, right) {
      const cols = this.cols, rows = this.rows, seed = this.seed;
      if (cols < 4 || rows < 3) return null;
      const span = 6 - 2 + 1;
      const across = 2 + floor(hash01(seed, n, 5) * span) % span;
      const x0 = floor(hash01(seed, n, 2) * cols) % cols;
      const y0 = floor(hash01(seed, n, 6) * max(floor(rows / 3), 1));
      let path = this.path(x0, y0, across, right);
      if (path.length < 3) {
        // Too near the edge it heads for: start from the other side.
        const off = floor(hash01(seed, n, 3) * cols * 0.4);
        path = this.path(right ? off : cols - 1 - off, y0, across, right);
      }
      if (path.length < 3) return null;
      return { start: 0, path, speed: lerp(5.5, 7.0, hash01(seed, n, 4)), s: 0 };
    }

    startShower(t) {
      const seed = this.seed, wave = this.spawned;
      const count = hash01(seed, wave, 900) < 0.35 ? 3 : 2;
      const firstRight = hash01(seed, wave, 901) < 0.5;
      let start = t;
      for (let k = 0; k < count; k++) {
        const n = this.spawned;
        this.spawned = n + 1;
        let right = firstRight;
        if (!(k === 0 || hash01(seed, n, 902) < 0.5)) right = !firstRight;
        const m = this.plan(n, right);
        if (m) { m.start = start; this.meteors.push(m); }
        start += lerp(0.15, 1.1, hash01(seed, n, 903));
      }
    }

    moveMeteors(dt) {
      const t = this.time;
      this.trails = [];
      for (const m of this.meteors) if (t >= m.start) m.s += m.speed * dt;
      const kept = this.meteors.filter((m) => floor(m.s) < m.path.length + TRAIL);
      this.meteors = kept;
      if (kept.length === 0 && t - this.lastMeteor >= MIN_GAP) {
        this.lastMeteor = t;
        this.startShower(t);
      }
      const flare = this.flare;
      for (let i = 0; i < flare.length; i++) flare[i] = max(flare[i] - FLARE_FALL * dt, 0);
      for (const m of this.meteors) {
        if (t < m.start) continue;
        const step = floor(m.s);
        for (let back = 0; back <= TRAIL; back++) {
          const cell = m.path[step - back];
          if (step - back >= 0 && cell) {
            if (back === 0) this.trails.push([cell[0], cell[1], HEAD, 1]);
            else this.trails.push([cell[0], cell[1], TRAIL_GLYPHS[back - 1], 1 - back / (TRAIL + 1)]);
          }
        }
        const head = step >= 0 && m.path[step];
        if (head) {
          // Stars the head passes flare up.
          this.stars.forEach((st, j) => {
            if (st.y === head[1] && abs(st.x - head[0]) <= 1) flare[j] = 1;
          });
        }
      }
    }

    /** dt: wall seconds since the last call. Returns true when anything moved. */
    advance(dt, speedLevel) {
      dt = min(dt, 0.25) * SPEED_STARS[levelIndex(speedLevel)];
      this.time += dt;
      let changed = this.trails.length > 0;
      this.moveMeteors(dt);
      changed = changed || this.trails.length > 0;
      const steps = this.steps, flare = this.flare, t = this.time;
      this.stars.forEach((st, i) => {
        const level = starLevel(st, t, flare[i]);
        const want = clamp(round((LIFT + (1 - LIFT) * level) * (LV - 1)), 1, LV - 1);
        const have = steps[i];
        // Sticky: move only on a clear change, or to the very top.
        if (want === 0 || want === LV - 1 || abs(want - have) >= 2) {
          if (want !== have) { steps[i] = want; changed = true; }
        }
      });
      return changed;
    }

    /** Fills out (from newFrame). transparent: there is no background colour
     *  to blend over, so only glyphs are painted (no nebula wash). */
    paint(base, intensityLevel, transparent, out) {
      const s = M.strength(intensityLevel);
      const starsOnly = this.flags.starsOnly;
      const wash = (transparent || starsOnly) ? 0 : s;
      const bright = min(s * 1.6, 1);
      const black = starsOnly && !transparent;
      const och = out.ch, ofg = out.fg, obg = out.bg, cols = this.cols, n = cols * this.rows;
      // The still nebula.
      for (let i = 0; i < n; i++) {
        const bg = black ? 0 : mix(base, rgb8(this.rgb[i]), wash);
        och[i] = 32; ofg[i] = bg; obg[i] = bg;
      }
      och.length = ofg.length = obg.length = n;
      this.stars.forEach((st, j) => {
        const step = this.steps[j];
        if (step > 0) {
          const i = st.y * cols + st.x;
          och[i] = glyphOf(st);
          ofg[i] = mix(obg[i], RAMP[st.kind][step], bright);
        }
      });
      // Shooting stars: white-hot head, cooling trail.
      for (const tr of this.trails) {
        const i = tr[1] * cols + tr[0], v = tr[3];
        const hot = mix(TRAIL_A, TRAIL_B, min(v * 1.25, 1));
        och[i] = tr[2];
        ofg[i] = mix(obg[i], hot, min((0.25 + v * 1.1) * max(bright, 0.6), 1));
      }
    }
  }
  M.Stars = Stars;

  // ============================================================== line rule

  /** The solid (theme background) span of a line in display columns, given
   *  the column of its first visible character and the column just after
   *  its last. Background shows outside [from, to). Returns [from, to]. */
  M.solidSpan = function (first, lastEnd) { return [max(first - 3, 0), lastEnd + 3]; };

  const WIDE = [
    [0x1100, 0x115F], [0x2E80, 0x303E], [0x3041, 0x33FF], [0x3400, 0x4DBF], [0x4E00, 0x9FFF],
    [0xA000, 0xA4CF], [0xAC00, 0xD7A3], [0xF900, 0xFAFF], [0xFE30, 0xFE4F], [0xFF00, 0xFF60],
    [0xFFE0, 0xFFE6], [0x1F300, 0x1F64F], [0x1F900, 0x1F9FF], [0x20000, 0x3FFFD],
  ];

  /** Display width of one code point under the spec's simple rule (not tabs). */
  M.charWidth = function (c) {
    for (const r of WIDE) if (c >= r[0] && c <= r[1]) return 2;
    return 1;
  };

  /** Measures a line (a JS string; tabs to multiples of tabWidth) and gives
   *  its solid span [from, to]. A blank line gives [0, 0]: all background. */
  M.lineSpan = function (line, tabWidth) {
    tabWidth = max(tabWidth || 4, 1);
    let col = 0, first = -1, lastEnd = 0;
    for (const ch of line) {
      const c = ch.codePointAt(0);
      const w = c === 9 ? tabWidth - col % tabWidth : M.charWidth(c);
      if (c !== 32 && c !== 9) {
        if (first < 0) first = col;
        lastEnd = col + w;
      }
      col += w;
    }
    return first < 0 ? [0, 0] : M.solidSpan(first, lastEnd);
  };

  return M;
});
