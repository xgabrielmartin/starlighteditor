/*
 * bgcore: the Starlight background (star field and still nebula) for text editors.
 *
 * A dependency-free C99 core (only the C standard library). It never draws
 * anything itself: each frame it fills a grid of cells, one per screen
 * position, saying what goes *behind* the editor's text. The line rule
 * (bg_line_span / bg_solid_span) says which cells the editor keeps for its
 * own text on the theme background.
 *
 * Everything here follows ../SPEC.md. Build with -ffp-contract=off so the
 * results match the golden frames bit for bit.
 *
 * Typical use, 24 times a second:
 *
 *     bg_stars *s = bg_stars_new(seed, photo, bg_sky_flags(n));
 *     bg_stars_resize(s, cols, rows);
 *     ...
 *     if (bg_stars_advance(s, dt, speed)) {
 *         bg_stars_paint(s, theme_bg, intensity, 0, cells);
 *         ... draw cells where the line rule shows background ...
 *     }
 */
/*
 * INTEGRATING INTO AN EDITOR: what your editor has to give this core
 *
 *  1. Drawing one cell. A way to put a character with a 24-bit foreground
 *     and background at screen position (x, y), after the editor has drawn
 *     its own text (or underneath it). Truecolor terminal needed; without
 *     it, map the colours to the nearest of 256 yourself.
 *  2. The theme background, as 0xRRGGBB. If the theme has none (a
 *     see-through terminal), pass 0 and transparent = true: then only the
 *     stars are painted, with no nebula wash.
 *  3. A timer, about 24 times a second, that calls bg_stars_advance(dt, speed)
 *     with dt = seconds since the last call, then bg_stars_paint, then asks the
 *     editor to redraw. bg_stars_advance returns false when nothing moved.
 *  4. For each visible row, the text of the buffer line shown there (or
 *     nothing for rows past the end of the file), the tab width and the
 *     horizontal scroll. bg_line_span turns a line into the columns the
 *     editor keeps for its text; everything else is background.
 *  5. One sky photo, shared/skies/starlightN.bin (N = 1..7, 168 x 112 RGB,
 *     BG_SKY_BYTES = 56448 bytes), read into memory, and bg_sky_flags(N).
 *
 * THE FRAME, in short
 *
 *     bg_stars_resize(screen_cols, screen_rows)   on start and on every resize
 *     bg_stars_advance(dt, speed); bg_stars_paint(...)   fills cells[y * cols + x]
 *     for each visible row y of each window:
 *         from, to = bg_line_span(line, tab_width) minus horizontal scroll
 *         for each text column x outside [from, to):
 *             if the editor left that cell blank on the theme background:
 *                 draw cells[screen_y * cols + screen_x]
 *
 * The cell grid covers the whole screen, so the sky runs on across split
 * windows: index it by screen position, not window position. Only paint
 * cells the editor left plain, so the cursor line, selections and
 * diagnostics keep their own look. Speed and intensity are levels 1..10.
 * Working examples for real editors are in examples/ (see its READMEs).
 */
#ifndef BGCORE_H
#define BGCORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* One screen cell: a Unicode code point and two 0xRRGGBB colours. */
typedef struct {
    uint32_t ch;
    uint32_t fg;
    uint32_t bg;
} bg_cell;

/* Levels are 1..10; anything outside is clamped. */
#define BG_LEVELS 10

/* ------------------------------------------------------------ helpers */

/* Intensity 1..10 as a blend strength 0.05..1. */
double bg_strength(int level);

/* Blend two 0xRRGGBB colours; t is clamped to 0..1. */
uint32_t bg_mix(uint32_t a, uint32_t b, double t);

/* The one random source: a stateless hash of three integers to [0, 1).
 * seed < 2^31, a < 2^40, b < 2^30. */
double bg_hash01(uint64_t seed, uint64_t a, uint64_t b);

/* ------------------------------------------------------------ starlight */

#define BG_SKY_W 168
#define BG_SKY_H 112
#define BG_SKY_BYTES (BG_SKY_W * BG_SKY_H * 3)

/* Sky flags (see SPEC.md, "Sky flags"). */
#define BG_SKY_CORE 1       /* Starlight 1: stars gather round the middle */
#define BG_SKY_STARS_ONLY 2 /* Starlight 3: pure black sky, even scatter */
#define BG_SKY_GREEN_ONLY 4 /* Starlight 6: green star colours only */

/* The flags for Starlight 1..7. */
int bg_sky_flags(int starlight_number);

typedef struct bg_stars bg_stars;

/* photo: BG_SKY_BYTES of RGB (shared/skies/starlightN.bin). The pointer is
 * kept, not copied: it must outlive the bg_stars. */
bg_stars *bg_stars_new(uint32_t seed, const uint8_t *photo, int sky_flags);
void bg_stars_free(bg_stars *s);
/* Builds a new star field for the size. Returns 0 if memory ran out. */
int bg_stars_resize(bg_stars *s, int cols, int rows);
int bg_stars_advance(bg_stars *s, double dt, int speed_level);
/* transparent: the terminal's own background is in use, so only glyphs are
 * painted (no nebula wash). */
void bg_stars_paint(const bg_stars *s, uint32_t base, int intensity_level, int transparent, bg_cell *out);

/* ------------------------------------------------------------ line rule */

/* The solid (theme background) span of a line in display columns, given the
 * display column of its first visible character and the column just after
 * its last. Background shows outside [*from, *to). */
void bg_solid_span(int first, int end, int *from, int *to);

/* Measures a UTF-8 line (tabs to multiples of tab_width, East Asian wide
 * characters as 2) and gives its solid span. A blank line gives an empty
 * span (0, 0). */
void bg_line_span(const char *utf8, size_t len, int tab_width, int *from, int *to);

/* Display width of one code point under the spec's simple rule (not tabs). */
int bg_char_width(uint32_t cp);

#ifdef __cplusplus
}
#endif

#endif
