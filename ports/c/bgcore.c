/*
 * bgcore.c: the C core. See bgcore.h for the API and ../SPEC.md for the
 * rules; section names below match the spec's.
 */
#include "bgcore.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

/* ================================================================ helpers */

static const double STRENGTH[BG_LEVELS] = {0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0};

static int clamp_level(int level) {
    return level < 1 ? 1 : level > BG_LEVELS ? BG_LEVELS : level;
}

static double clampd(double v, double lo, double hi) {
    return v < lo ? lo : v > hi ? hi : v;
}

/* The spec's round: only ever used on non-negative values. */
static double round_half_up(double v) {
    return floor(v + 0.5);
}

static double lerp(double a, double b, double t) {
    return a + (b - a) * t;
}

double bg_strength(int level) {
    return STRENGTH[clamp_level(level) - 1];
}

uint32_t bg_mix(uint32_t a, uint32_t b, double t) {
    uint32_t out = 0;
    int shift;
    t = clampd(t, 0.0, 1.0);
    for (shift = 16; shift >= 0; shift -= 8) {
        double x = (double)((a >> shift) & 0xff);
        double y = (double)((b >> shift) & 0xff);
        out |= (uint32_t)round_half_up(x + (y - x) * t) << shift;
    }
    return out;
}

/* hash01: integer only, every value below 2^53, so Lua gets the same bits. */
#define HASH_P 67108859ull

static uint64_t hash_mix(uint64_t h) {
    h %= HASH_P;
    h = (h * h + 11) % HASH_P;
    h = (h * 40503 + h / 4093 + 7) % HASH_P;
    h = (h * h + 23) % HASH_P;
    return h;
}

double bg_hash01(uint64_t seed, uint64_t a, uint64_t b) {
    uint64_t h = hash_mix(hash_mix(hash_mix(seed) + a) + b * 977 + 1);
    return (double)h / (double)HASH_P;
}

/* ================================================================ starlight */

static const double SPEED_STARS[BG_LEVELS] = {0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0};

#define TAU 6.283185307179586
#define LV 9
#define LIFT 0.18
#define FLOOR_STEP 1
#define BIG_CIRCLE_CHANCE 0.30
#define GIANT_SHARE 0.09
#define GIANT_MIN_MAG 0.20
#define BIG_GAP 8
#define STAR_GAP 2
#define MIN_GAP 21.0
#define FIRST_AT 6.0
#define SHOWER_OF_THREE 0.35
#define TRAIL 4
#define FLARE_FALL 3.0
#define MAX_METEORS 3
#define MAX_TRAILS (MAX_METEORS * (TRAIL + 1))

static const double SIZE_BELOW[4] = {0.05, 0.22, 0.50, 0.992};
static const int SIZE_BANDS[6][2] = {{7, 9}, {6, 8}, {4, 6}, {3, 5}, {2, 3}, {0, 2}};
static const uint32_t BRAILLE[8] = {0x2801, 0x2802, 0x2804, 0x2840, 0x2808, 0x2810, 0x2820, 0x2880};
static const uint32_t SIZED[4] = {'.', 0x00B7, 0x2219, 0x2022};
static const uint32_t GIANT[5] = {0x2727, 0x2606, 0x2726, 0x2605, 0x2734};
#define HEAD 0x2726
static const uint32_t TRAIL_GLYPHS[4] = {0x2022, 0x2219, 0x00B7, '.'};
static const int GREEN_KIND[9] = {5, 7, 8, 3, 5, 8, 8, 7, 8};

static const uint32_t STAR_COLORS[9][6] = {
    {0x4a0b1b, 0x6e1129, 0x931a38, 0xb8284a, 0xdd4a66, 0xf58a9c}, /* red */
    {0x6b4d0c, 0x9a7213, 0xc79a1c, 0xe6b930, 0xf7d25f, 0xfff0b3}, /* gold */
    {0x14214f, 0x1d3377, 0x2b4aa3, 0x3f66d0, 0x6b91ee, 0xa9c2ff}, /* blue */
    {0x4a4a55, 0x7b7b88, 0xa9a9b6, 0xd2d2dc, 0xeeeef5, 0xffffff}, /* white */
    {0x2e1058, 0x44198a, 0x5e2cb8, 0x7a4fd9, 0x9d7cf0, 0xc8b4ff}, /* violet */
    {0x123a1c, 0x1b5a2a, 0x2a8040, 0x45a85c, 0x71cc86, 0xaef0bd}, /* green */
    {0x0a4a66, 0x0c6e96, 0x1294c4, 0x2cb8ea, 0x6fd6ff, 0xbdeeff}, /* cyan */
    {0x16604f, 0x23917b, 0x3cc2a6, 0x62e6c6, 0x9bf7de, 0xd4fff2}, /* teal */
    {0x0b4647, 0x106d6f, 0x1a9a9a, 0x2ec4c0, 0x63e3dc, 0xb0f7f2}, /* sea */
};

int bg_sky_flags(int n) {
    switch (n) {
    case 1: return BG_SKY_CORE;
    case 3: return BG_SKY_STARS_ONLY;
    case 6: return BG_SKY_GREEN_ONLY;
    default: return 0;
    }
}

typedef struct {
    int x, y;
    double mag;
    int size, kind, dot;
    double rate, p1, p2;
} star;

typedef struct {
    double start, speed, s;
    int len;
    int *xy; /* len pairs */
} meteor;

typedef struct {
    int x, y;
    uint32_t ch;
    double v;
} trail;

struct bg_stars {
    uint64_t seed;
    const uint8_t *photo;
    int flags;
    int cols, rows;
    double *rgb; /* the photo per cell, 3 doubles each */
    star *stars;
    int nstars;
    uint8_t *steps;
    double *flare;
    meteor meteors[MAX_METEORS];
    int nmeteors;
    trail trails[MAX_TRAILS];
    int ntrails;
    uint64_t spawned;
    double last_meteor, time;
    uint32_t ramp[9][LV];
    uint32_t trail_a, trail_b;
};

/* Photo lookup: the photo covers the screen; a cell is 1 wide, 2 tall. */
static double photo_px(const uint8_t *photo, int i, int j, int c) {
    long at = ((long)j * BG_SKY_W + i) * 3 + c;
    return at >= 0 && at < BG_SKY_BYTES ? (double)photo[at] : 0.0;
}

static void photo_at(const uint8_t *photo, int cols, int rows, int x, int y, double rgb[3]) {
    double win_w = cols, win_h = 2.0 * rows, img_w = BG_SKY_W, img_h = BG_SKY_H;
    double scale = win_w / img_w > win_h / img_h ? win_w / img_w : win_h / img_h;
    double u = (x + 0.5) / scale + (img_w - win_w / scale) / 2.0;
    double v = (2.0 * (y + 0.5)) / scale + (img_h - win_h / scale) / 2.0;
    double fu, fv;
    int iu, iv, c;
    u = clampd(u - 0.5, 0.0, img_w - 1.001);
    v = clampd(v - 0.5, 0.0, img_h - 1.001);
    iu = (int)floor(u);
    iv = (int)floor(v);
    fu = u - iu;
    fv = v - iv;
    for (c = 0; c < 3; c++) {
        double top = lerp(photo_px(photo, iu, iv, c), photo_px(photo, iu + 1, iv, c), fu);
        double bot = lerp(photo_px(photo, iu, iv + 1, c), photo_px(photo, iu + 1, iv + 1, c), fu);
        rgb[c] = lerp(top, bot, fv);
    }
}

static double lum(const double rgb[3]) {
    return 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
}

/* Clouds: how much nebula a colour holds (the sum of the four clouds). */
static double clouds(const double rgb[3]) {
    static const double AT[4][2] = {{10.0, 60.0}, {295.0, 55.0}, {232.0, 38.0}, {188.0, 32.0}};
    double r = rgb[0], g = rgb[1], b = rgb[2];
    double hi = r > g ? (r > b ? r : b) : (g > b ? g : b);
    double lo = r < g ? (r < b ? r : b) : (g < b ? g : b);
    double d = hi - lo, hue, w[4], total = 0.0, strength, sum = 0.0;
    int j;
    if (d <= 0.0) {
        hue = 230.0;
    } else if (hi == r) {
        double m = fmod((g - b) / d, 6.0);
        hue = 60.0 * (m < 0.0 ? m + 6.0 : m); /* Euclidean mod 6 */
    } else if (hi == g) {
        hue = 60.0 * ((b - r) / d + 2.0);
    } else {
        hue = 60.0 * ((r - g) / d + 4.0);
    }
    for (j = 0; j < 4; j++) {
        double gap = fabs(hue - AT[j][0]);
        double near = gap < 360.0 - gap ? gap : 360.0 - gap;
        w[j] = 1.0 - near / AT[j][1];
        if (w[j] < 0.0)
            w[j] = 0.0;
        total += w[j];
    }
    strength = pow(clampd(lum(rgb) / 95.0, 0.0, 1.0), 0.6);
    if (total <= 0.0)
        return strength;
    for (j = 0; j < 4; j++)
        sum += w[j] / total * strength;
    return sum;
}

static void free_field(bg_stars *s) {
    int i;
    free(s->rgb);
    free(s->stars);
    free(s->steps);
    free(s->flare);
    s->rgb = NULL;
    s->stars = NULL;
    s->steps = NULL;
    s->flare = NULL;
    s->nstars = 0;
    for (i = 0; i < s->nmeteors; i++)
        free(s->meteors[i].xy);
    s->nmeteors = 0;
}

/* Building the field: one pass over the cells, row by row. */
static int build_field(bg_stars *s) {
    int cols = s->cols, rows = s->rows, x, y;
    uint64_t seed = s->seed;
    double aspect = 2.0 * rows / (cols > 1 ? cols : 1);
    size_t n = (size_t)cols * (size_t)rows;
    s->rgb = malloc(sizeof(double) * 3 * (n ? n : 1));
    s->stars = malloc(sizeof(star) * (n ? n : 1));
    if (!s->rgb || !s->stars)
        return 0;
    for (y = 0; y < rows; y++) {
        for (x = 0; x < cols; x++) {
            uint64_t idx = (uint64_t)y * cols + x;
            double *rgb = &s->rgb[idx * 3];
            double px = (x + 0.5) / cols - 0.5;
            double py = ((y + 0.5) / rows - 0.5) * aspect;
            double dx = (px - 0.03) / 0.15;
            double dy = (py + 0.01) / (0.15 < 0.40 * aspect ? 0.15 : 0.40 * aspect);
            double dc = sqrt(dx * dx + dy * dy);
            double hollow, p, u1, u2, u3, u4, mag, w[9], total = 0.0, acc = 0.0, big;
            int size, dot, kind, k, lo, hi, band;
            star *st;
            photo_at(s->photo, cols, rows, x, y, rgb);
            hollow = (s->flags & BG_SKY_CORE) ? exp(-(dc * dc * dc)) : clampd((lum(rgb) - 35.0) / 90.0, 0.0, 1.0);
            if (s->flags & BG_SKY_STARS_ONLY) {
                p = 0.20;
            } else {
                double cl = clouds(rgb);
                p = 0.15 + 0.16 * (cl < 1.0 ? cl : 1.0) + 0.14 * hollow;
            }
            u1 = bg_hash01(seed, idx, 1);
            u2 = bg_hash01(seed, idx, 2);
            u3 = bg_hash01(seed, idx, 3);
            u4 = bg_hash01(seed, idx, 4);
            if (u1 >= p)
                continue;
            mag = clampd(pow(u2, 2.3) + 0.30 * hollow * u2, 0.0, 1.0);
            for (size = 0; size < 4 && !(mag < SIZE_BELOW[size]); size++)
                ;
            if (size == 4 && bg_hash01(seed, idx, 18) > BIG_CIRCLE_CHANCE)
                size = 3;
            dot = (int)floor(bg_hash01(seed, idx, 16) * 8.0) % 8;
            if (u3 < GIANT_SHARE && mag > GIANT_MIN_MAG) {
                size = 5;
                big = (mag - GIANT_MIN_MAG) / (1.0 - GIANT_MIN_MAG);
                dot = (int)floor(big * 3.0 + bg_hash01(seed, idx, 17) * 2.0);
                if (dot > 4)
                    dot = 4;
            }
            /* Star colour: white and blue gather in the glow, red outside. */
            w[0] = 0.24 * (1.0 - hollow) + 0.04 * hollow;
            w[1] = 0.07;
            w[2] = 0.14 + 0.60 * hollow;
            w[3] = 0.06 + 0.18 * hollow;
            w[4] = 0.15;
            w[5] = 0.07 * (1.0 - hollow) + 0.02 * hollow;
            w[6] = 0.08 + 0.08 * hollow;
            w[7] = 0.07 + 0.08 * hollow;
            w[8] = 0.07 + 0.08 * hollow;
            for (k = 0; k < 9; k++)
                total += w[k];
            kind = 3;
            for (k = 0; k < 9; k++) {
                acc += w[k] / total;
                if (u4 <= acc) {
                    kind = k;
                    break;
                }
            }
            if (s->flags & BG_SKY_GREEN_ONLY)
                kind = GREEN_KIND[kind];
            lo = SIZE_BANDS[size][0];
            hi = SIZE_BANDS[size][1];
            band = lo + (int)floor(bg_hash01(seed, idx, 10) * (hi - lo + 1));
            if (band > hi)
                band = hi;
            st = &s->stars[s->nstars++];
            st->x = x;
            st->y = y;
            st->mag = mag;
            st->size = size;
            st->kind = kind;
            st->dot = dot;
            st->rate = lerp(0.12, 1.07, pow(band / 9.0, 1.15)) * lerp(0.7, 1.3, bg_hash01(seed, idx, 11));
            st->p1 = bg_hash01(seed, idx, 12) * TAU;
            st->p2 = bg_hash01(seed, idx, 13) * TAU;
        }
    }
    /* Spread big stars: no two within BIG_GAP columns on a row. Stars are
     * in row order, so only the last big star of the current row counts. */
    if (!(s->flags & BG_SKY_CORE)) {
        int row = -1, last = 0, i;
        for (i = 0; i < s->nstars; i++) {
            star *st = &s->stars[i];
            if (st->size < 4)
                continue;
            if (st->y == row && st->x - last < BIG_GAP) {
                st->size = 1;
                if (st->mag > SIZE_BELOW[1])
                    st->mag = SIZE_BELOW[1];
            } else {
                row = st->y;
                last = st->x;
            }
        }
    }
    /* Space out: on the plain black sky no star sits right next to a kept one. */
    if (s->flags & BG_SKY_STARS_ONLY) {
        int kept = 0, i;
        for (i = 0; i < s->nstars; i++) {
            star st = s->stars[i];
            if (kept > 0 && s->stars[kept - 1].y == st.y && st.x - s->stars[kept - 1].x < STAR_GAP)
                continue;
            s->stars[kept++] = st;
        }
        s->nstars = kept;
    }
    s->steps = calloc(s->nstars ? s->nstars : 1, 1);
    s->flare = calloc(s->nstars ? s->nstars : 1, sizeof(double));
    return s->steps && s->flare;
}

bg_stars *bg_stars_new(uint32_t seed, const uint8_t *photo, int sky_flags) {
    bg_stars *s = calloc(1, sizeof *s);
    int k, i;
    if (!s)
        return NULL;
    s->seed = seed & 0x7fffffffu;
    s->photo = photo;
    s->flags = sky_flags;
    s->last_meteor = FIRST_AT - MIN_GAP;
    /* RAMP: 9 shades per colour from its 6 stops. */
    for (k = 0; k < 9; k++) {
        for (i = 0; i < LV; i++) {
            double pos = (double)i / (LV - 1) * 5.0;
            int j = (int)floor(pos);
            if (j > 4)
                j = 4;
            s->ramp[k][i] = bg_mix(STAR_COLORS[k][j], STAR_COLORS[k][j + 1], pos - j);
        }
    }
    s->trail_a = s->ramp[6][6];
    s->trail_b = STAR_COLORS[3][5];
    return s;
}

void bg_stars_free(bg_stars *s) {
    if (!s)
        return;
    free_field(s);
    free(s);
}

int bg_stars_resize(bg_stars *s, int cols, int rows) {
    free_field(s);
    s->cols = cols < 0 ? 0 : cols;
    s->rows = rows < 0 ? 0 : rows;
    s->ntrails = 0;
    if (!build_field(s)) {
        free_field(s);
        s->cols = s->rows = 0;
        return 0;
    }
    return 1;
}

static double star_level(const star *st, double t, double flare) {
    double tw = (0.5 + 0.5 * sin(TAU * st->rate * t + st->p1) * sin(TAU * 0.41 * st->rate * t + st->p2)) * 1.25;
    double flicker;
    tw = clampd(tw, 0.0, 1.0);
    flicker = (tw - 0.5) * 2.0 * 0.38 * (0.30 + 0.70 * sqrt(st->mag));
    return clampd(st->mag * 0.62 + 0.12 + flicker + 0.55 * flare, 0.0, 1.0);
}

/* Lays out meteor n's path (one cell per row, `across` columns sideways). */
static int meteor_path(const bg_stars *s, int x0, int y0, int across, int right, int *xy) {
    int len = 0, i, y;
    for (i = 0, y = y0; y < s->rows; i++, y++) {
        long x = right ? (long)x0 + (long)i * across : (long)x0 - (long)i * across;
        if (x < 0 || x >= s->cols)
            break;
        xy[len * 2] = (int)x;
        xy[len * 2 + 1] = y;
        len++;
    }
    return len;
}

/* Plan: returns 1 and fills *m if meteor n has a path of 3 or more cells. */
static int plan_meteor(const bg_stars *s, uint64_t n, int right, meteor *m) {
    int cols = s->cols, rows = s->rows, span = 6 - 2 + 1, across, x0, y0, len;
    int third = rows / 3 > 1 ? rows / 3 : 1;
    int *xy;
    if (cols < 4 || rows < 3)
        return 0;
    across = 2 + (int)floor(bg_hash01(s->seed, n, 5) * span) % span;
    x0 = (int)floor(bg_hash01(s->seed, n, 2) * cols) % cols;
    y0 = (int)floor(bg_hash01(s->seed, n, 6) * third);
    xy = malloc(sizeof(int) * 2 * rows);
    if (!xy)
        return 0;
    len = meteor_path(s, x0, y0, across, right, xy);
    if (len < 3) {
        int off = (int)floor(bg_hash01(s->seed, n, 3) * cols * 0.4);
        x0 = right ? off : cols - 1 - off;
        len = meteor_path(s, x0, y0, across, right, xy);
    }
    if (len < 3) {
        free(xy);
        return 0;
    }
    m->xy = xy;
    m->len = len;
    m->start = 0.0;
    m->s = 0.0;
    m->speed = lerp(5.5, 7.0, bg_hash01(s->seed, n, 4));
    return 1;
}

static void start_shower(bg_stars *s, double t) {
    uint64_t wave = s->spawned;
    int count = bg_hash01(s->seed, wave, 900) < SHOWER_OF_THREE ? 3 : 2;
    int first_right = bg_hash01(s->seed, wave, 901) < 0.5, k;
    double start = t;
    for (k = 0; k < count; k++) {
        uint64_t n = s->spawned++;
        int right = (k == 0 || bg_hash01(s->seed, n, 902) < 0.5) ? first_right : !first_right;
        meteor m;
        if (s->nmeteors < MAX_METEORS && plan_meteor(s, n, right, &m)) {
            m.start = start;
            s->meteors[s->nmeteors++] = m;
        }
        start += lerp(0.15, 1.1, bg_hash01(s->seed, n, 903));
    }
}

static void move_meteors(bg_stars *s, double dt) {
    double t = s->time;
    int i, kept = 0;
    s->ntrails = 0;
    for (i = 0; i < s->nmeteors; i++)
        if (t >= s->meteors[i].start)
            s->meteors[i].s += s->meteors[i].speed * dt;
    for (i = 0; i < s->nmeteors; i++) {
        if ((long)floor(s->meteors[i].s) < s->meteors[i].len + TRAIL)
            s->meteors[kept++] = s->meteors[i];
        else
            free(s->meteors[i].xy);
    }
    s->nmeteors = kept;
    if (s->nmeteors == 0 && t - s->last_meteor >= MIN_GAP) {
        s->last_meteor = t;
        start_shower(s, t);
    }
    for (i = 0; i < s->nstars; i++) {
        s->flare[i] -= FLARE_FALL * dt;
        if (s->flare[i] < 0.0)
            s->flare[i] = 0.0;
    }
    for (i = 0; i < s->nmeteors; i++) {
        const meteor *m = &s->meteors[i];
        long step;
        int back, j;
        if (t < m->start)
            continue;
        step = (long)floor(m->s);
        for (back = 0; back <= TRAIL; back++) {
            long at = step - back;
            trail *tr;
            if (at < 0 || at >= m->len)
                continue;
            tr = &s->trails[s->ntrails++];
            tr->x = m->xy[at * 2];
            tr->y = m->xy[at * 2 + 1];
            tr->ch = back == 0 ? HEAD : TRAIL_GLYPHS[back - 1];
            tr->v = back == 0 ? 1.0 : 1.0 - back / (double)(TRAIL + 1);
        }
        if (step >= 0 && step < m->len) {
            int hx = m->xy[step * 2], hy = m->xy[step * 2 + 1];
            /* Stars the head passes flare up. */
            for (j = 0; j < s->nstars; j++)
                if (s->stars[j].y == hy && abs(s->stars[j].x - hx) <= 1)
                    s->flare[j] = 1.0;
        }
    }
}

int bg_stars_advance(bg_stars *s, double dt, int speed_level) {
    int changed, i;
    double t;
    dt = (dt < 0.25 ? dt : 0.25) * SPEED_STARS[clamp_level(speed_level) - 1];
    s->time += dt;
    t = s->time;
    changed = s->ntrails > 0;
    move_meteors(s, dt);
    changed |= s->ntrails > 0;
    for (i = 0; i < s->nstars; i++) {
        double level = star_level(&s->stars[i], t, s->flare[i]);
        int want = (int)round_half_up((LIFT + (1.0 - LIFT) * level) * (LV - 1));
        int have = s->steps[i], now;
        if (want < FLOOR_STEP)
            want = FLOOR_STEP;
        if (want > LV - 1)
            want = LV - 1;
        /* Sticky: move only on a clear change, or to the very top. */
        now = (want == 0 || want == LV - 1 || abs(want - have) >= 2) ? want : have;
        if (now != have) {
            s->steps[i] = (uint8_t)now;
            changed = 1;
        }
    }
    return changed;
}

static uint32_t glyph_of(const star *st) {
    switch (st->size) {
    case 0: return BRAILLE[st->dot % 8];
    case 5: return GIANT[st->dot % 5];
    default: return SIZED[st->size - 1];
    }
}

static uint32_t rgb8(const double rgb[3]) {
    uint32_t out = 0;
    int c;
    for (c = 0; c < 3; c++)
        out = (out << 8) | (uint32_t)clampd(round_half_up(rgb[c]), 0.0, 255.0);
    return out;
}

void bg_stars_paint(const bg_stars *s, uint32_t base, int intensity_level, int transparent, bg_cell *out) {
    size_t i, n = (size_t)s->cols * (size_t)s->rows;
    double sv = bg_strength(intensity_level);
    int stars_only = (s->flags & BG_SKY_STARS_ONLY) != 0;
    double wash = (transparent || stars_only) ? 0.0 : sv;
    double bright = sv * 1.6 < 1.0 ? sv * 1.6 : 1.0;
    int black = stars_only && !transparent, j;
    /* The still nebula. */
    for (i = 0; i < n; i++) {
        uint32_t bg = black ? 0x000000 : bg_mix(base, rgb8(&s->rgb[i * 3]), wash);
        out[i].ch = ' ';
        out[i].fg = bg;
        out[i].bg = bg;
    }
    for (j = 0; j < s->nstars; j++) {
        const star *st = &s->stars[j];
        bg_cell *c;
        if (s->steps[j] == 0)
            continue;
        c = &out[(size_t)st->y * s->cols + st->x];
        c->ch = glyph_of(st);
        c->fg = bg_mix(c->bg, s->ramp[st->kind][s->steps[j]], bright);
    }
    /* Shooting stars: white-hot head, cooling trail. */
    for (j = 0; j < s->ntrails; j++) {
        const trail *tr = &s->trails[j];
        bg_cell *c = &out[(size_t)tr->y * s->cols + tr->x];
        uint32_t hot = bg_mix(s->trail_a, s->trail_b, tr->v * 1.25 < 1.0 ? tr->v * 1.25 : 1.0);
        double a = (0.25 + tr->v * 1.1) * (bright > 0.6 ? bright : 0.6);
        c->ch = tr->ch;
        c->fg = bg_mix(c->bg, hot, a < 1.0 ? a : 1.0);
    }
}

/* ================================================================ line rule */

void bg_solid_span(int first, int end, int *from, int *to) {
    *from = first - 3 > 0 ? first - 3 : 0;
    *to = end + 3;
}

int bg_char_width(uint32_t c) {
    static const uint32_t WIDE[][2] = {
        {0x1100, 0x115F}, {0x2E80, 0x303E}, {0x3041, 0x33FF}, {0x3400, 0x4DBF}, {0x4E00, 0x9FFF},
        {0xA000, 0xA4CF}, {0xAC00, 0xD7A3}, {0xF900, 0xFAFF}, {0xFE30, 0xFE4F}, {0xFF00, 0xFF60},
        {0xFFE0, 0xFFE6}, {0x1F300, 0x1F64F}, {0x1F900, 0x1F9FF}, {0x20000, 0x3FFFD},
    };
    size_t i;
    for (i = 0; i < sizeof WIDE / sizeof WIDE[0]; i++)
        if (c >= WIDE[i][0] && c <= WIDE[i][1])
            return 2;
    return 1;
}

/* Reads one UTF-8 code point; a bad byte counts as one code point. */
static uint32_t utf8_next(const unsigned char *s, size_t len, size_t *i) {
    unsigned char b = s[*i];
    int extra = b >= 0xF0 ? 3 : b >= 0xE0 ? 2 : b >= 0xC0 ? 1 : 0;
    uint32_t c = extra == 3 ? b & 0x07u : extra == 2 ? b & 0x0Fu : extra == 1 ? b & 0x1Fu : b;
    size_t k;
    if (*i + extra >= len) { /* cut off at the end of the line */
        (*i)++;
        return b;
    }
    for (k = 1; k <= (size_t)extra; k++) {
        if ((s[*i + k] & 0xC0) != 0x80) {
            (*i)++;
            return b;
        }
        c = (c << 6) | (s[*i + k] & 0x3Fu);
    }
    *i += 1 + extra;
    return c;
}

void bg_line_span(const char *utf8, size_t len, int tab_width, int *from, int *to) {
    const unsigned char *s = (const unsigned char *)utf8;
    size_t i = 0;
    int col = 0, first = -1, end = 0;
    if (tab_width < 1)
        tab_width = 1;
    while (i < len) {
        uint32_t c = utf8_next(s, len, &i);
        int w = c == '\t' ? tab_width - col % tab_width : bg_char_width(c);
        if (c != ' ' && c != '\t') {
            if (first < 0)
                first = col;
            end = col + w;
        }
        col += w;
    }
    if (first < 0) {
        *from = *to = 0; /* blank: all background */
        return;
    }
    bg_solid_span(first, end, from, to);
}
