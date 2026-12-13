/*
 * Golden-frame test for the C core.
 *
 *   ./test_golden <repo root>           compare with shared/golden/
 *   ./test_golden <repo root> --write   rewrite shared/golden/ (after a
 *                                       deliberate change to the spec)
 *
 * Reads shared/cases.txt (format in SPEC.md, section 7), runs each case and
 * compares the dump with shared/golden/<case>.txt byte for byte.
 */
#include "bgcore.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_LINES 64
#define MAX_SNAPS 16

typedef struct {
    char name[64], kind[16];
    int cols, rows, intensity, speed, sky, transparent, tab;
    unsigned seed;
    uint32_t base;
    int snaps[MAX_SNAPS], nsnaps;
    char *lines[MAX_LINES];
    int nlines;
} test_case;

/* A growing text buffer for the dump. */
typedef struct {
    char *s;
    size_t len, cap;
} buf;

static void put(buf *b, const char *text) {
    size_t n = strlen(text);
    if (b->len + n + 1 > b->cap) {
        b->cap = (b->len + n + 1) * 2;
        b->s = realloc(b->s, b->cap);
        if (!b->s) {
            perror("realloc");
            exit(2);
        }
    }
    memcpy(b->s + b->len, text, n + 1);
    b->len += n;
}

static char *read_file(const char *path, size_t *len) {
    FILE *f = fopen(path, "rb");
    char *data;
    long n;
    if (!f)
        return NULL;
    fseek(f, 0, SEEK_END);
    n = ftell(f);
    fseek(f, 0, SEEK_SET);
    data = malloc((size_t)n + 1);
    if (data && fread(data, 1, (size_t)n, f) != (size_t)n) {
        free(data);
        data = NULL;
    }
    fclose(f);
    if (data) {
        data[n] = 0;
        if (len)
            *len = (size_t)n;
    }
    return data;
}

/* Dumps one frame: `T` for cells left to the text, else ch/fg/bg. */
static void dump_frame(buf *out, const test_case *c, const bg_cell *cells, int frame) {
    char tmp[64];
    int x, y;
    snprintf(tmp, sizeof tmp, "frame %d\n", frame);
    put(out, tmp);
    for (y = 0; y < c->rows; y++) {
        int from = 0, to = 0;
        if (y < c->nlines)
            bg_line_span(c->lines[y], strlen(c->lines[y]), c->tab, &from, &to);
        for (x = 0; x < c->cols; x++) {
            const bg_cell *cell = &cells[y * c->cols + x];
            if (x > 0)
                put(out, " ");
            if (x >= from && x < to) {
                put(out, "T");
            } else {
                snprintf(tmp, sizeof tmp, "%04X/%06x/%06x", (unsigned)cell->ch, (unsigned)cell->fg, (unsigned)cell->bg);
                put(out, tmp);
            }
        }
        put(out, "\n");
    }
}

static int run_case(const char *root, const test_case *c, buf *out) {
    bg_cell *cells = malloc(sizeof(bg_cell) * (size_t)c->cols * (size_t)c->rows);
    bg_stars *stars = NULL;
    uint8_t *photo = NULL;
    int frame, snap = 0, last = c->snaps[c->nsnaps - 1];
    char tmp[512];
    if (!cells)
        return 0;
    snprintf(tmp, sizeof tmp, "case %s\n", c->name);
    put(out, tmp);
    {
        size_t n = 0;
        snprintf(tmp, sizeof tmp, "%s/shared/skies/starlight%d.bin", root, c->sky);
        photo = (uint8_t *)read_file(tmp, &n);
        if (!photo || n != BG_SKY_BYTES) {
            fprintf(stderr, "cannot read %s\n", tmp);
            return 0;
        }
        stars = bg_stars_new(c->seed, photo, bg_sky_flags(c->sky));
        bg_stars_resize(stars, c->cols, c->rows);
    }
    for (frame = 1; frame <= last; frame++) {
        bg_stars_advance(stars, 1.0 / 24.0, c->speed);
        if (frame == c->snaps[snap]) {
            bg_stars_paint(stars, c->base, c->intensity, c->transparent, cells);
            dump_frame(out, c, cells, frame);
            snap++;
        }
    }
    bg_stars_free(stars);
    free(photo);
    free(cells);
    return 1;
}

/* hash01 test vectors: the first thing to check in a new port. */
static void dump_hashes(buf *out) {
    static const unsigned long long V[][3] = {
        {0, 0, 0}, {1, 0, 0}, {7, 1, 1}, {7, 2, 1}, {42, 1000, 16}, {2147483647ull, 123456789ull, 903},
        {5, 0, 7}, {5, 1, 7}, {5, 2, 7}, {99, 1099511627775ull, 1073741823ull},
    };
    char tmp[128];
    size_t i;
    for (i = 0; i < sizeof V / sizeof V[0]; i++) {
        snprintf(tmp, sizeof tmp, "hash01(%llu, %llu, %llu) = %.17g\n", V[i][0], V[i][1], V[i][2], bg_hash01(V[i][0], V[i][1], V[i][2]));
        put(out, tmp);
    }
}

int main(int argc, char **argv) {
    const char *root = argc > 1 ? argv[1] : "..";
    int write = argc > 2 && strcmp(argv[2], "--write") == 0;
    char path[512], *text, *line, *next;
    test_case c;
    int in_lines = 0, failed = 0, passed = 0;
    snprintf(path, sizeof path, "%s/shared/cases.txt", root);
    text = read_file(path, NULL);
    if (!text) {
        fprintf(stderr, "cannot read %s\n", path);
        return 2;
    }
    {
        buf out = {0};
        char *want;
        dump_hashes(&out);
        snprintf(path, sizeof path, "%s/shared/golden/hash01.txt", root);
        if (write) {
            FILE *f = fopen(path, "wb");
            if (!f || fwrite(out.s, 1, out.len, f) != out.len)
                return 2;
            fclose(f);
        } else {
            want = read_file(path, NULL);
            if (want && strcmp(want, out.s) == 0) {
                printf("ok   hash01\n");
                passed++;
            } else {
                printf("FAIL hash01\n");
                failed++;
            }
            free(want);
        }
        free(out.s);
    }
    memset(&c, 0, sizeof c);
    for (line = text; line; line = next) {
        next = strchr(line, '\n');
        if (next)
            *next++ = 0;
        if (in_lines) {
            if (strcmp(line, "end") != 0) {
                if (c.nlines < MAX_LINES)
                    c.lines[c.nlines++] = line;
                continue;
            }
            in_lines = 0;
            /* The case is complete: run it. */
            {
                buf out = {0};
                char gpath[512];
                char *want;
                if (!run_case(root, &c, &out))
                    return 2;
                snprintf(gpath, sizeof gpath, "%s/shared/golden/%s.txt", root, c.name);
                if (write) {
                    FILE *f = fopen(gpath, "wb");
                    if (!f || fwrite(out.s, 1, out.len, f) != out.len) {
                        perror(gpath);
                        return 2;
                    }
                    fclose(f);
                    printf("wrote %s\n", gpath);
                } else {
                    want = read_file(gpath, NULL);
                    if (want && strcmp(want, out.s) == 0) {
                        printf("ok   %s\n", c.name);
                        passed++;
                    } else {
                        printf("FAIL %s\n", c.name);
                        failed++;
                    }
                    free(want);
                }
                free(out.s);
            }
            memset(&c, 0, sizeof c);
            continue;
        }
        if (line[0] == '#' || line[0] == 0)
            continue;
        if (strncmp(line, "case ", 5) == 0) {
            snprintf(c.name, sizeof c.name, "%s", line + 5);
        } else if (strncmp(line, "kind ", 5) == 0) {
            snprintf(c.kind, sizeof c.kind, "%s", line + 5);
        } else if (sscanf(line, "size %d %d", &c.cols, &c.rows) == 2) {
        } else if (sscanf(line, "seed %u", &c.seed) == 1) {
        } else if (sscanf(line, "intensity %d", &c.intensity) == 1) {
        } else if (sscanf(line, "speed %d", &c.speed) == 1) {
        } else if (sscanf(line, "sky %d", &c.sky) == 1) {
        } else if (sscanf(line, "transparent %d", &c.transparent) == 1) {
        } else if (sscanf(line, "tab %d", &c.tab) == 1) {
        } else if (sscanf(line, "base %x", &c.base) == 1) {
        } else if (strncmp(line, "snap ", 5) == 0) {
            char *p = line + 5, *end;
            while (c.nsnaps < MAX_SNAPS) {
                long v = strtol(p, &end, 10);
                if (end == p)
                    break;
                c.snaps[c.nsnaps++] = (int)v;
                p = end;
            }
        } else if (strcmp(line, "lines") == 0) {
            in_lines = 1;
        } else {
            fprintf(stderr, "cases.txt: cannot read \"%s\"\n", line);
            return 2;
        }
    }
    free(text);
    if (!write)
        printf("%d passed, %d failed\n", passed, failed);
    return failed ? 1 : 0;
}
