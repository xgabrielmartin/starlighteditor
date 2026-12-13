/*
 * demo: the Starlight background in a plain truecolor terminal, with some sample
 * text on top, drawn the way an editor should (the line rule).
 *
 *   make demo
 *   ./demo [1-7]      Starlight 1..7 (reads ../shared/skies), default 1
 *
 * Ctrl+C quits. POSIX only (terminal size and sleeping); the core is not.
 */
#define _POSIX_C_SOURCE 200809L
#include "bgcore.h"

#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>

static volatile sig_atomic_t quit = 0;
static void on_int(int sig) {
    (void)sig;
    quit = 1;
}

static const char *SAMPLE[] = {
    "/* The sky shows on the first line too. */",
    "#include <stdio.h>",
    "",
    "int main(void)",
    "{",
    "    for (int i = 0; i < 3; i++)",
    "        printf(\"%d\\n\", i);   ",
    "",
    "    return 0;",
    "}",
};
#define SAMPLE_N (sizeof SAMPLE / sizeof SAMPLE[0])

#define THEME_BG 0x101c14u
#define THEME_FG 0xc8e6c8u

/* Writes a code point as UTF-8. */
static void put_utf8(uint32_t c) {
    char b[4];
    int n;
    if (c < 0x80) b[0] = (char)c, n = 1;
    else if (c < 0x800) b[0] = (char)(0xC0 | c >> 6), b[1] = (char)(0x80 | (c & 0x3F)), n = 2;
    else if (c < 0x10000) b[0] = (char)(0xE0 | c >> 12), b[1] = (char)(0x80 | ((c >> 6) & 0x3F)), b[2] = (char)(0x80 | (c & 0x3F)), n = 3;
    else b[0] = (char)(0xF0 | c >> 18), b[1] = (char)(0x80 | ((c >> 12) & 0x3F)), b[2] = (char)(0x80 | ((c >> 6) & 0x3F)), b[3] = (char)(0x80 | (c & 0x3F)), n = 4;
    fwrite(b, 1, (size_t)n, stdout);
}

static void colors(uint32_t fg, uint32_t bg) {
    printf("\x1b[38;2;%u;%u;%u;48;2;%u;%u;%um", fg >> 16, (fg >> 8) & 255, fg & 255, bg >> 16, (bg >> 8) & 255, bg & 255);
}

static uint8_t *load_sky(int n) {
    char path[256];
    FILE *f;
    uint8_t *photo = malloc(BG_SKY_BYTES);
    snprintf(path, sizeof path, "../shared/skies/starlight%d.bin", n);
    f = fopen(path, "rb");
    if (!f || !photo || fread(photo, 1, BG_SKY_BYTES, f) != BG_SKY_BYTES) {
        fprintf(stderr, "cannot read %s\n", path);
        exit(1);
    }
    fclose(f);
    return photo;
}

int main(int argc, char **argv) {
    int sky = argc > 1 ? atoi(argv[1]) : 1, cols = 0, rows = 0;
    bg_stars *field;
    uint8_t *photo;
    bg_cell *cells = NULL;
    struct timespec frame = {0, 1000000000L / 24};
    if (sky < 1 || sky > 7)
        sky = 1;
    photo = load_sky(sky);
    field = bg_stars_new((uint32_t)time(NULL), photo, bg_sky_flags(sky));
    signal(SIGINT, on_int);
    printf("\x1b[?1049h\x1b[?25l");
    while (!quit) {
        struct winsize ws;
        int x, y, w = 80, h = 24;
        if (ioctl(STDOUT_FILENO, TIOCGWINSZ, &ws) == 0 && ws.ws_col && ws.ws_row)
            w = ws.ws_col, h = ws.ws_row;
        if (w != cols || h != rows) {
            cols = w, rows = h;
            free(cells);
            cells = malloc(sizeof(bg_cell) * (size_t)cols * (size_t)rows);
            bg_stars_resize(field, cols, rows);
        }
        bg_stars_advance(field, 1.0 / 24.0, 3);
        bg_stars_paint(field, THEME_BG, 10, 0, cells);
        printf("\x1b[H");
        for (y = 0; y < rows; y++) {
            const char *line = y < (int)SAMPLE_N ? SAMPLE[y] : "";
            int from, to, len = (int)strlen(line);
            bg_line_span(line, (size_t)len, 4, &from, &to);
            for (x = 0; x < cols; x++) {
                if (x >= from && x < to) {
                    /* The editor's own text on its theme background (the
                     * sample is ASCII, so column x is byte x). */
                    colors(THEME_FG, THEME_BG);
                    putchar(x < len ? line[x] : ' ');
                } else {
                    const bg_cell *c = &cells[y * cols + x];
                    colors(c->fg, c->bg);
                    put_utf8(c->ch);
                }
            }
            if (y + 1 < rows)
                printf("\r\n");
        }
        fflush(stdout);
        nanosleep(&frame, NULL);
    }
    printf("\x1b[0m\x1b[?25h\x1b[?1049l");
    fflush(stdout);
    bg_stars_free(field);
    free(photo);
    free(cells);
    return 0;
}
