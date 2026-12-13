// bgcore.hpp: the Starlight background (star field and still nebula) for text editors.
//
// A header-only C++17 core using only the standard library. It never draws:
// each frame it fills one Cell per screen position with what goes *behind*
// the editor's text. The line rule (line_span / solid_span) says which cells
// the editor keeps for its own text on the theme background.
//
// Everything follows ../SPEC.md (section names in the comments match). Build
// with -ffp-contract=off so results match the golden frames bit for bit.
//
//     bgcore::Stars stars(seed, photo_bytes, bgcore::sky_flags(n));
//     stars.resize(cols, rows);
//     if (stars.advance(dt, speed)) stars.paint(theme_bg, intensity, false, cells);
//
// INTEGRATING INTO AN EDITOR: what your editor has to give this core
//
//  1. Drawing one cell. A way to put a character with a 24-bit foreground
//     and background at screen position (x, y), after the editor has drawn
//     its own text (or underneath it). Truecolor terminal needed; without
//     it, map the colours to the nearest of 256 yourself.
//  2. The theme background, as 0xRRGGBB. If the theme has none (a
//     see-through terminal), pass 0 and transparent = true: then only the
//     stars are painted, with no nebula wash.
//  3. A timer, about 24 times a second, that calls stars.advance(dt, speed)
//     with dt = seconds since the last call, then stars.paint, then asks the
//     editor to redraw. stars.advance returns false when nothing moved.
//  4. For each visible row, the text of the buffer line shown there (or
//     nothing for rows past the end of the file), the tab width and the
//     horizontal scroll. line_span turns a line into the columns the
//     editor keeps for its text; everything else is background.
//  5. One sky photo, shared/skies/starlightN.bin (N = 1..7, 168 x 112 RGB,
//     SKY_BYTES = 56448 bytes), read into memory, and sky_flags(N).
//
// THE FRAME, in short
//
//     stars.resize(screen_cols, screen_rows)   on start and on every resize
//     stars.advance(dt, speed); stars.paint(...)   fills cells[y * cols + x]
//     for each visible row y of each window:
//         from, to = line_span(line, tab_width) minus horizontal scroll
//         for each text column x outside [from, to):
//             if the editor left that cell blank on the theme background:
//                 draw cells[screen_y * cols + screen_x]
//
// The cell grid covers the whole screen, so the sky runs on across split
// windows: index it by screen position, not window position. Only paint
// cells the editor left plain, so the cursor line, selections and
// diagnostics keep their own look. Speed and intensity are levels 1..10.
// Working examples for real editors are in examples/ (see its READMEs).
#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <string_view>
#include <vector>

namespace bgcore {

// One screen cell: a Unicode code point and two 0xRRGGBB colours.
struct Cell {
    uint32_t ch = ' ';
    uint32_t fg = 0;
    uint32_t bg = 0;
};

inline constexpr int LEVELS = 10;
inline constexpr std::array<double, LEVELS> STRENGTH{0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0};

namespace detail {
inline int level_index(int level) { return std::clamp(level, 1, LEVELS) - 1; }
// The spec's round: only used on non-negative values.
inline double round_half_up(double v) { return std::floor(v + 0.5); }
inline double lerp(double a, double b, double t) { return a + (b - a) * t; }
}  // namespace detail

// Intensity 1..10 as a blend strength.
inline double strength(int level) { return STRENGTH[detail::level_index(level)]; }

// Blend two 0xRRGGBB colours; t is clamped to 0..1.
inline uint32_t mix(uint32_t a, uint32_t b, double t) {
    t = std::clamp(t, 0.0, 1.0);
    uint32_t out = 0;
    for (int shift = 16; shift >= 0; shift -= 8) {
        double x = (a >> shift) & 0xff, y = (b >> shift) & 0xff;
        out |= static_cast<uint32_t>(detail::round_half_up(x + (y - x) * t)) << shift;
    }
    return out;
}

// The one random source: integer-only, every value below 2^53 (so Lua,
// with only doubles, gets the same bits). seed < 2^31, a < 2^40, b < 2^30.
inline double hash01(uint64_t seed, uint64_t a, uint64_t b) {
    constexpr uint64_t P = 67108859;
    auto mixh = [](uint64_t h) {
        h %= P;
        h = (h * h + 11) % P;
        h = (h * 40503 + h / 4093 + 7) % P;
        h = (h * h + 23) % P;
        return h;
    };
    return static_cast<double>(mixh(mixh(mixh(seed) + a) + b * 977 + 1)) / static_cast<double>(P);
}

// ================================================================ starlight

inline constexpr int SKY_W = 168, SKY_H = 112, SKY_BYTES = SKY_W * SKY_H * 3;

// Sky flags (SPEC.md, "Sky flags").
enum SkyFlags : int {
    SKY_CORE = 1,        // Starlight 1: stars gather round the middle
    SKY_STARS_ONLY = 2,  // Starlight 3: pure black sky, even scatter
    SKY_GREEN_ONLY = 4,  // Starlight 6: green star colours only
};

inline int sky_flags(int starlight_number) {
    switch (starlight_number) {
        case 1: return SKY_CORE;
        case 3: return SKY_STARS_ONLY;
        case 6: return SKY_GREEN_ONLY;
        default: return 0;
    }
}

class Stars {
public:
    // photo: SKY_BYTES of RGB (shared/skies/starlightN.bin), copied.
    Stars(uint32_t seed, std::vector<uint8_t> photo, int flags)
        : seed_(seed & 0x7fffffffu), photo_(std::move(photo)), flags_(flags) {
        // RAMP: 9 shades per colour from its 6 stops.
        for (int k = 0; k < 9; k++)
            for (int i = 0; i < LV; i++) {
                double pos = static_cast<double>(i) / (LV - 1) * 5.0;
                int j = std::min(static_cast<int>(std::floor(pos)), 4);
                ramp_[k][i] = mix(STAR_COLORS[k][j], STAR_COLORS[k][j + 1], pos - j);
            }
        trail_a_ = ramp_[6][6];
        trail_b_ = STAR_COLORS[3][5];
    }

    int cols() const { return cols_; }
    int rows() const { return rows_; }

    // Builds a new star field for the size.
    void resize(int cols, int rows) {
        cols_ = std::max(cols, 0);
        rows_ = std::max(rows, 0);
        meteors_.clear();
        trails_.clear();
        build_field();
    }

    bool advance(double dt, int speed_level) {
        static constexpr std::array<double, LEVELS> SPEED{0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0};
        dt = std::min(dt, 0.25) * SPEED[detail::level_index(speed_level)];
        time_ += dt;
        bool changed = !trails_.empty();
        move_meteors(dt);
        changed |= !trails_.empty();
        for (size_t i = 0; i < stars_.size(); i++) {
            double level = star_level(stars_[i], time_, flare_[i]);
            int want = std::clamp(static_cast<int>(detail::round_half_up((LIFT + (1.0 - LIFT) * level) * (LV - 1))), 1, LV - 1);
            int have = steps_[i];
            // Sticky: move only on a clear change, or to the very top.
            int now = (want == 0 || want == LV - 1 || std::abs(want - have) >= 2) ? want : have;
            if (now != have) {
                steps_[i] = static_cast<uint8_t>(now);
                changed = true;
            }
        }
        return changed;
    }

    // transparent: the terminal's own background is in use, so only glyphs
    // are painted (no nebula wash).
    void paint(uint32_t base, int intensity_level, bool transparent, std::vector<Cell>& out) const {
        double s = strength(intensity_level);
        bool stars_only = flags_ & SKY_STARS_ONLY;
        double wash = (transparent || stars_only) ? 0.0 : s;
        double bright = std::min(s * 1.6, 1.0);
        bool black = stars_only && !transparent;
        out.resize(static_cast<size_t>(cols_) * rows_);
        // The still nebula.
        for (size_t i = 0; i < out.size(); i++) {
            uint32_t bg = black ? 0x000000 : mix(base, rgb8(rgb_[i]), wash);
            out[i] = Cell{' ', bg, bg};
        }
        for (size_t j = 0; j < stars_.size(); j++) {
            if (steps_[j] == 0) continue;
            const Star& st = stars_[j];
            Cell& c = out[static_cast<size_t>(st.y) * cols_ + st.x];
            c.ch = glyph_of(st);
            c.fg = mix(c.bg, ramp_[st.kind][steps_[j]], bright);
        }
        // Shooting stars: white-hot head, cooling trail.
        for (const Trail& tr : trails_) {
            Cell& c = out[static_cast<size_t>(tr.y) * cols_ + tr.x];
            uint32_t hot = mix(trail_a_, trail_b_, std::min(tr.v * 1.25, 1.0));
            c.ch = tr.ch;
            c.fg = mix(c.bg, hot, std::min((0.25 + tr.v * 1.1) * std::max(bright, 0.6), 1.0));
        }
    }

private:
    static constexpr double TAU = 6.283185307179586;
    static constexpr int LV = 9, TRAIL = 4, BIG_GAP = 8, STAR_GAP = 2;
    static constexpr double LIFT = 0.18, MIN_GAP = 21.0, FIRST_AT = 6.0, FLARE_FALL = 3.0;
    static constexpr std::array<double, 4> SIZE_BELOW{0.05, 0.22, 0.50, 0.992};
    static constexpr int SIZE_BANDS[6][2] = {{7, 9}, {6, 8}, {4, 6}, {3, 5}, {2, 3}, {0, 2}};
    static constexpr uint32_t BRAILLE[8] = {0x2801, 0x2802, 0x2804, 0x2840, 0x2808, 0x2810, 0x2820, 0x2880};
    static constexpr uint32_t SIZED[4] = {'.', 0x00B7, 0x2219, 0x2022};
    static constexpr uint32_t GIANT[5] = {0x2727, 0x2606, 0x2726, 0x2605, 0x2734};
    static constexpr uint32_t HEAD = 0x2726;
    static constexpr uint32_t TRAIL_GLYPHS[4] = {0x2022, 0x2219, 0x00B7, '.'};
    static constexpr int GREEN_KIND[9] = {5, 7, 8, 3, 5, 8, 8, 7, 8};
    static constexpr uint32_t STAR_COLORS[9][6] = {
        {0x4a0b1b, 0x6e1129, 0x931a38, 0xb8284a, 0xdd4a66, 0xf58a9c},  // red
        {0x6b4d0c, 0x9a7213, 0xc79a1c, 0xe6b930, 0xf7d25f, 0xfff0b3},  // gold
        {0x14214f, 0x1d3377, 0x2b4aa3, 0x3f66d0, 0x6b91ee, 0xa9c2ff},  // blue
        {0x4a4a55, 0x7b7b88, 0xa9a9b6, 0xd2d2dc, 0xeeeef5, 0xffffff},  // white
        {0x2e1058, 0x44198a, 0x5e2cb8, 0x7a4fd9, 0x9d7cf0, 0xc8b4ff},  // violet
        {0x123a1c, 0x1b5a2a, 0x2a8040, 0x45a85c, 0x71cc86, 0xaef0bd},  // green
        {0x0a4a66, 0x0c6e96, 0x1294c4, 0x2cb8ea, 0x6fd6ff, 0xbdeeff},  // cyan
        {0x16604f, 0x23917b, 0x3cc2a6, 0x62e6c6, 0x9bf7de, 0xd4fff2},  // teal
        {0x0b4647, 0x106d6f, 0x1a9a9a, 0x2ec4c0, 0x63e3dc, 0xb0f7f2},  // sea
    };

    struct Star {
        int x, y;
        double mag;
        int size, kind, dot;
        double rate, p1, p2;
    };
    struct Meteor {
        double start = 0.0, speed = 0.0, s = 0.0;
        std::vector<std::array<int, 2>> path;
    };
    struct Trail {
        int x, y;
        uint32_t ch;
        double v;
    };
    using Rgb = std::array<double, 3>;

    // Photo lookup: the photo covers the screen; a cell is 1 wide, 2 tall.
    double px(int i, int j, int c) const {
        long at = (static_cast<long>(j) * SKY_W + i) * 3 + c;
        return at >= 0 && at < static_cast<long>(photo_.size()) ? photo_[at] : 0.0;
    }

    Rgb photo_at(int x, int y) const {
        double win_w = cols_, win_h = 2.0 * rows_, img_w = SKY_W, img_h = SKY_H;
        double scale = std::max(win_w / img_w, win_h / img_h);
        double u = (x + 0.5) / scale + (img_w - win_w / scale) / 2.0;
        double v = (2.0 * (y + 0.5)) / scale + (img_h - win_h / scale) / 2.0;
        u = std::clamp(u - 0.5, 0.0, img_w - 1.001);
        v = std::clamp(v - 0.5, 0.0, img_h - 1.001);
        int iu = static_cast<int>(std::floor(u)), iv = static_cast<int>(std::floor(v));
        double fu = u - iu, fv = v - iv;
        Rgb rgb{};
        for (int c = 0; c < 3; c++)
            rgb[c] = detail::lerp(detail::lerp(px(iu, iv, c), px(iu + 1, iv, c), fu),
                                  detail::lerp(px(iu, iv + 1, c), px(iu + 1, iv + 1, c), fu), fv);
        return rgb;
    }

    static double lum(const Rgb& c) { return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; }

    // Clouds: how much nebula a colour holds (the sum of the four clouds).
    static double clouds(const Rgb& rgb) {
        static constexpr double AT[4][2] = {{10.0, 60.0}, {295.0, 55.0}, {232.0, 38.0}, {188.0, 32.0}};
        double r = rgb[0], g = rgb[1], b = rgb[2];
        double hi = std::max({r, g, b}), lo = std::min({r, g, b}), d = hi - lo, hue;
        if (d <= 0.0) {
            hue = 230.0;
        } else if (hi == r) {
            double m = std::fmod((g - b) / d, 6.0);
            hue = 60.0 * (m < 0.0 ? m + 6.0 : m);  // Euclidean mod 6
        } else if (hi == g) {
            hue = 60.0 * ((b - r) / d + 2.0);
        } else {
            hue = 60.0 * ((r - g) / d + 4.0);
        }
        double w[4], total = 0.0;
        for (int j = 0; j < 4; j++) {
            double gap = std::fabs(hue - AT[j][0]);
            w[j] = std::max(1.0 - std::min(gap, 360.0 - gap) / AT[j][1], 0.0);
            total += w[j];
        }
        double strength = std::pow(std::clamp(lum(rgb) / 95.0, 0.0, 1.0), 0.6);
        if (total <= 0.0) return strength;
        double sum = 0.0;
        for (int j = 0; j < 4; j++) sum += w[j] / total * strength;
        return sum;
    }

    // Building the field: one pass over the cells, row by row.
    void build_field() {
        rgb_.clear();
        stars_.clear();
        double aspect = 2.0 * rows_ / std::max(cols_, 1);
        for (int y = 0; y < rows_; y++) {
            for (int x = 0; x < cols_; x++) {
                uint64_t idx = static_cast<uint64_t>(y) * cols_ + x;
                double px_ = (x + 0.5) / cols_ - 0.5;
                double py = ((y + 0.5) / rows_ - 0.5) * aspect;
                double dx = (px_ - 0.03) / 0.15;
                double dy = (py + 0.01) / std::min(0.15, 0.40 * aspect);
                double dc = std::sqrt(dx * dx + dy * dy);
                Rgb rgb = photo_at(x, y);
                rgb_.push_back(rgb);
                double hollow = (flags_ & SKY_CORE) ? std::exp(-(dc * dc * dc)) : std::clamp((lum(rgb) - 35.0) / 90.0, 0.0, 1.0);
                double p = (flags_ & SKY_STARS_ONLY) ? 0.20 : 0.15 + 0.16 * std::min(clouds(rgb), 1.0) + 0.14 * hollow;
                double u1 = hash01(seed_, idx, 1), u2 = hash01(seed_, idx, 2);
                double u3 = hash01(seed_, idx, 3), u4 = hash01(seed_, idx, 4);
                if (u1 >= p) continue;
                double mag = std::clamp(std::pow(u2, 2.3) + 0.30 * hollow * u2, 0.0, 1.0);
                int size = 0;
                while (size < 4 && !(mag < SIZE_BELOW[size])) size++;
                if (size == 4 && hash01(seed_, idx, 18) > 0.30) size = 3;
                int dot = static_cast<int>(std::floor(hash01(seed_, idx, 16) * 8.0)) % 8;
                if (u3 < 0.09 && mag > 0.20) {
                    size = 5;
                    double big = (mag - 0.20) / (1.0 - 0.20);
                    dot = std::min(static_cast<int>(std::floor(big * 3.0 + hash01(seed_, idx, 17) * 2.0)), 4);
                }
                // Star colour: white and blue gather in the glow, red outside.
                double h = hollow;
                const double w[9] = {0.24 * (1.0 - h) + 0.04 * h, 0.07, 0.14 + 0.60 * h, 0.06 + 0.18 * h, 0.15,
                                     0.07 * (1.0 - h) + 0.02 * h, 0.08 + 0.08 * h, 0.07 + 0.08 * h, 0.07 + 0.08 * h};
                double total = 0.0, acc = 0.0;
                for (double wk : w) total += wk;
                int kind = 3;
                for (int k = 0; k < 9; k++) {
                    acc += w[k] / total;
                    if (u4 <= acc) {
                        kind = k;
                        break;
                    }
                }
                if (flags_ & SKY_GREEN_ONLY) kind = GREEN_KIND[kind];
                int lo = SIZE_BANDS[size][0], hi = SIZE_BANDS[size][1];
                int band = std::min(lo + static_cast<int>(std::floor(hash01(seed_, idx, 10) * (hi - lo + 1))), hi);
                Star st{x, y, mag, size, kind, dot, 0.0, 0.0, 0.0};
                st.rate = detail::lerp(0.12, 1.07, std::pow(band / 9.0, 1.15)) * detail::lerp(0.7, 1.3, hash01(seed_, idx, 11));
                st.p1 = hash01(seed_, idx, 12) * TAU;
                st.p2 = hash01(seed_, idx, 13) * TAU;
                stars_.push_back(st);
            }
        }
        // Spread big stars: no two within BIG_GAP columns on a row. Stars are
        // in row order, so only the last kept big star of the row counts.
        if (!(flags_ & SKY_CORE)) {
            int row = -1, last = 0;
            for (Star& st : stars_) {
                if (st.size < 4) continue;
                if (st.y == row && st.x - last < BIG_GAP) {
                    st.size = 1;
                    st.mag = std::min(st.mag, SIZE_BELOW[1]);
                } else {
                    row = st.y;
                    last = st.x;
                }
            }
        }
        // Space out: on the plain black sky no star sits right next to a kept one.
        if (flags_ & SKY_STARS_ONLY) {
            std::vector<Star> kept;
            for (const Star& st : stars_)
                if (kept.empty() || kept.back().y != st.y || st.x - kept.back().x >= STAR_GAP) kept.push_back(st);
            stars_ = std::move(kept);
        }
        steps_.assign(stars_.size(), 0);
        flare_.assign(stars_.size(), 0.0);
    }

    static double star_level(const Star& st, double t, double flare) {
        double tw = (0.5 + 0.5 * std::sin(TAU * st.rate * t + st.p1) * std::sin(TAU * 0.41 * st.rate * t + st.p2)) * 1.25;
        tw = std::clamp(tw, 0.0, 1.0);
        double flicker = (tw - 0.5) * 2.0 * 0.38 * (0.30 + 0.70 * std::sqrt(st.mag));
        return std::clamp(st.mag * 0.62 + 0.12 + flicker + 0.55 * flare, 0.0, 1.0);
    }

    // One cell per row, `across` columns sideways, until it leaves the screen.
    std::vector<std::array<int, 2>> path(int x0, int y0, int across, bool right) const {
        std::vector<std::array<int, 2>> p;
        for (int i = 0, y = y0; y < rows_; i++, y++) {
            long x = right ? static_cast<long>(x0) + static_cast<long>(i) * across : static_cast<long>(x0) - static_cast<long>(i) * across;
            if (x < 0 || x >= cols_) break;
            p.push_back({static_cast<int>(x), y});
        }
        return p;
    }

    // Plan meteor n; false if it would be shorter than 3 cells.
    bool plan(uint64_t n, bool right, Meteor& m) const {
        if (cols_ < 4 || rows_ < 3) return false;
        int span = 6 - 2 + 1;
        int across = 2 + static_cast<int>(std::floor(hash01(seed_, n, 5) * span)) % span;
        int x0 = static_cast<int>(std::floor(hash01(seed_, n, 2) * cols_)) % cols_;
        int y0 = static_cast<int>(std::floor(hash01(seed_, n, 6) * std::max(rows_ / 3, 1)));
        m.path = path(x0, y0, across, right);
        if (m.path.size() < 3) {
            // Too near the edge it heads for: start from the other side.
            int off = static_cast<int>(std::floor(hash01(seed_, n, 3) * cols_ * 0.4));
            m.path = path(right ? off : cols_ - 1 - off, y0, across, right);
        }
        if (m.path.size() < 3) return false;
        m.speed = detail::lerp(5.5, 7.0, hash01(seed_, n, 4));
        return true;
    }

    void start_shower(double t) {
        uint64_t wave = spawned_;
        int count = hash01(seed_, wave, 900) < 0.35 ? 3 : 2;
        bool first_right = hash01(seed_, wave, 901) < 0.5;
        double start = t;
        for (int k = 0; k < count; k++) {
            uint64_t n = spawned_++;
            bool right = (k == 0 || hash01(seed_, n, 902) < 0.5) ? first_right : !first_right;
            Meteor m;
            if (plan(n, right, m)) {
                m.start = start;
                meteors_.push_back(std::move(m));
            }
            start += detail::lerp(0.15, 1.1, hash01(seed_, n, 903));
        }
    }

    void move_meteors(double dt) {
        double t = time_;
        trails_.clear();
        for (Meteor& m : meteors_)
            if (t >= m.start) m.s += m.speed * dt;
        meteors_.erase(std::remove_if(meteors_.begin(), meteors_.end(),
                                      [](const Meteor& m) { return static_cast<long>(std::floor(m.s)) >= static_cast<long>(m.path.size()) + TRAIL; }),
                       meteors_.end());
        if (meteors_.empty() && t - last_meteor_ >= MIN_GAP) {
            last_meteor_ = t;
            start_shower(t);
        }
        for (double& f : flare_) f = std::max(f - FLARE_FALL * dt, 0.0);
        for (const Meteor& m : meteors_) {
            if (t < m.start) continue;
            long step = static_cast<long>(std::floor(m.s));
            long len = static_cast<long>(m.path.size());
            for (int back = 0; back <= TRAIL; back++) {
                long at = step - back;
                if (at < 0 || at >= len) continue;
                if (back == 0)
                    trails_.push_back({m.path[at][0], m.path[at][1], HEAD, 1.0});
                else
                    trails_.push_back({m.path[at][0], m.path[at][1], TRAIL_GLYPHS[back - 1], 1.0 - back / static_cast<double>(TRAIL + 1)});
            }
            if (step >= 0 && step < len) {
                int hx = m.path[step][0], hy = m.path[step][1];
                // Stars the head passes flare up.
                for (size_t j = 0; j < stars_.size(); j++)
                    if (stars_[j].y == hy && std::abs(stars_[j].x - hx) <= 1) flare_[j] = 1.0;
            }
        }
    }

    static uint32_t glyph_of(const Star& st) {
        switch (st.size) {
            case 0: return BRAILLE[st.dot % 8];
            case 5: return GIANT[st.dot % 5];
            default: return SIZED[st.size - 1];
        }
    }

    static uint32_t rgb8(const Rgb& c) {
        uint32_t out = 0;
        for (double v : c) out = (out << 8) | static_cast<uint32_t>(std::clamp(detail::round_half_up(v), 0.0, 255.0));
        return out;
    }

    uint64_t seed_;
    std::vector<uint8_t> photo_;
    int flags_;
    int cols_ = 0, rows_ = 0;
    std::vector<Rgb> rgb_;
    std::vector<Star> stars_;
    std::vector<uint8_t> steps_;
    std::vector<double> flare_;
    std::vector<Meteor> meteors_;
    std::vector<Trail> trails_;
    uint64_t spawned_ = 0;
    double last_meteor_ = FIRST_AT - MIN_GAP, time_ = 0.0;
    uint32_t ramp_[9][LV]{};
    uint32_t trail_a_ = 0, trail_b_ = 0;
};

// ================================================================ line rule

// The solid (theme background) span of a line in display columns, given the
// column of its first visible character and the column just after its last.
// Background shows outside [from, to).
struct Span {
    int from = 0, to = 0;
};

inline Span solid_span(int first, int end) { return Span{std::max(first - 3, 0), end + 3}; }

// Display width under the spec's simple rule (East Asian wide = 2).
inline int char_width(uint32_t c) {
    static constexpr uint32_t WIDE[][2] = {
        {0x1100, 0x115F}, {0x2E80, 0x303E}, {0x3041, 0x33FF}, {0x3400, 0x4DBF}, {0x4E00, 0x9FFF},
        {0xA000, 0xA4CF}, {0xAC00, 0xD7A3}, {0xF900, 0xFAFF}, {0xFE30, 0xFE4F}, {0xFF00, 0xFF60},
        {0xFFE0, 0xFFE6}, {0x1F300, 0x1F64F}, {0x1F900, 0x1F9FF}, {0x20000, 0x3FFFD},
    };
    for (const auto& r : WIDE)
        if (c >= r[0] && c <= r[1]) return 2;
    return 1;
}

// Measures a UTF-8 line (tabs to multiples of tab_width) and gives its solid
// span. A blank line gives an empty span: all background.
inline Span line_span(std::string_view line, int tab_width) {
    tab_width = std::max(tab_width, 1);
    int col = 0, first = -1, end = 0;
    size_t i = 0;
    while (i < line.size()) {
        auto b = static_cast<unsigned char>(line[i]);
        int extra = b >= 0xF0 ? 3 : b >= 0xE0 ? 2 : b >= 0xC0 ? 1 : 0;
        uint32_t c = extra == 3 ? (b & 0x07u) : extra == 2 ? (b & 0x0Fu) : extra == 1 ? (b & 0x1Fu) : b;
        bool ok = i + extra < line.size();
        for (int k = 1; ok && k <= extra; k++) {
            auto cb = static_cast<unsigned char>(line[i + k]);
            if ((cb & 0xC0) != 0x80) ok = false;
            else c = (c << 6) | (cb & 0x3Fu);
        }
        if (!ok) c = b, extra = 0;  // a bad byte counts as one code point
        i += 1 + extra;
        int w = c == '\t' ? tab_width - col % tab_width : char_width(c);
        if (c != ' ' && c != '\t') {
            if (first < 0) first = col;
            end = col + w;
        }
        col += w;
    }
    return first < 0 ? Span{} : solid_span(first, end);
}

}  // namespace bgcore
