// backdrop.hh: the Starlight background for Kakoune's terminal UI
// (https://github.com/mawww/kakoune).
//
// Copyright (c) 2026 Helsing. MIT license (see ports/LICENSE).
//
// WHAT THIS NEEDS TO WORK IN KAKOUNE
//
//   * Kakoune's source (tested on commit 4599227, November 2026) and the
//     C++ compiler it asks for (C++2b: clang 16+ or gcc 13+).
//   * This file in Kakoune's src/ folder, with the C++ core
//     ports/cpp/bgcore.hpp next to it and src/starlight_skies.hh, the seven
//     sky photos as byte arrays (they are built into the binary).
//     apply.sh in this folder copies the two headers, writes
//     starlight_skies.hh from ports/shared/skies/ and applies kakoune.patch.
//   * kakoune.patch: a Backdrop member in TerminalUI (terminal_ui.hh) and
//     three calls in terminal_ui.cc: in draw(), after the buffer lines and
//     the `~` rows are drawn; in set_ui_options(), to read the settings;
//     nothing else changes.
//   * A terminal with 24-bit colour.
//   * Nothing beyond the C++ standard library and Kakoune itself.
//
// HOW TO TURN IT ON
//
// It is off until a sky is picked in ui_options, e.g. in your kakrc:
//
//   set-option global ui_options starlight=2
//
// Settings, all in ui_options (several at once are separated by spaces):
//
//   starlight=1..7            the sky (0 or unset: off)
//   starlight_speed=1..10     twinkle and meteor speed, default 3
//   starlight_intensity=1..10 nebula strength, default 10
//   starlight_bg=RRGGBB       the background colour to blend the nebula
//                             over, when the colour scheme uses the
//                             terminal's own (Kakoune's default scheme)
//
// `set-option -add global ui_options starlight=3` changes one setting and
// keeps the others.
//
// HOW IT DRAWS
//
// Kakoune keeps each screen row as runs of text with a face and sends only
// what changed to the terminal. After draw() puts the buffer lines and the
// `~` rows into those runs, this keeps a copy of them (cell by cell) and
// rebuilds each row: on a buffer line, the blank cells before its first
// character and after its last, with 3 plain cells kept either side (the
// line rule, bgcore::solid_span), get the sky; the `~` rows are all sky.
// Only a blank cell in the plain default face is painted, so the cursor,
// selections, highlighted matches and anything with its own background
// keep their look. A timer advances the sky 24 times a second; when it
// moved, the rows are rebuilt from the copy and the screen is redrawn.
// The sky spans the whole terminal.
//
// With a colour scheme that leaves the background to the terminal, only
// the stars are drawn, over the terminal's background. Set starlight_bg to
// that colour to get the nebula too.
//
// KNOWN LIMITS
//
//   * Line numbers (the number-lines highlighter) and other gutter text count
//     as text, so a numbered row gets sky only after its text.
//   * A wrapped line's rows each get the line rule on their own text.
//   * Info boxes and menus are drawn over the sky, as usual.

#ifndef backdrop_hh_INCLUDED
#define backdrop_hh_INCLUDED

#include "bgcore.hpp"
#include "starlight_skies.hh"

#include "event_manager.hh"
#include "face.hh"
#include "optional.hh"
#include "string.hh"
#include "string_utils.hh"
#include "unicode.hh"
#include "utf8_iterator.hh"

#include <chrono>
#include <cstdlib>
#include <memory>
#include <vector>

namespace Kakoune
{

class Backdrop
{
public:
    // Reads the settings; find(name) gives a ui_options value if set.
    template<typename Find>
    void configure(Find&& find)
    {
        auto number = [&](StringView name, int lo, int hi, int def) {
            if (auto v = find(name))
            {
                if (auto n = str_to_int_ifp(*v); n and *n >= lo and *n <= hi)
                    return *n;
            }
            return def;
        };
        int sky = number("starlight", 0, 7, 0);
        m_speed = number("starlight_speed", 1, 10, 3);
        m_intensity = number("starlight_intensity", 1, 10, 10);
        m_bg_override.reset();
        if (auto v = find("starlight_bg"))
        {
            StringView s = *v;
            if (s.length() == 7 and s[0] == '#')
                s = s.substr(1_byte);
            char* end = nullptr;
            String str{s};
            unsigned long c = strtoul(str.c_str(), &end, 16);
            if (s.length() == 6 and end and *end == 0)
                m_bg_override = (uint32_t)c;
        }
        if (sky != m_sky)
        {
            m_sky = sky;
            m_stars.reset();
            m_cols = m_rows = 0;
            if (sky > 0)
            {
                const unsigned char* photo = starlight_skies[sky - 1];
                m_stars = std::make_unique<bgcore::Stars>(
                    (uint32_t)(std::rand() & 0x7fffffff),
                    std::vector<uint8_t>(photo, photo + bgcore::SKY_BYTES),
                    bgcore::sky_flags(sky));
            }
        }
        m_fresh = false;
    }

    // After TerminalUI::draw(): rows [top, top + rows) of window hold the
    // content, the first text_rows of them buffer lines, the rest `~` rows.
    // redraw is called when the sky moves.
    template<typename Window, typename Redraw>
    void capture(Window& window, int top, int rows, int text_rows, const Face& default_face, Redraw redraw)
    {
        m_top = top;
        m_text_rows = text_rows;
        m_default = default_face;
        m_window_cols = (int)window.size.column;
        m_saved.assign(rows, {});
        for (int r = 0; r < rows; ++r)
            m_saved[r] = cells_of(window.lines[(size_t)(top + r)]);
        if (not m_timer)
            m_timer = std::make_unique<Timer>(Clock::now() + tick, [this, &window, redraw](Timer& timer) {
                timer.set_next_date(Clock::now() + tick);
                auto now = Clock::now();
                double dt = std::chrono::duration<double>(now - m_last).count();
                m_last = now;
                if (m_stars and m_stars->advance(dt, m_speed))
                {
                    m_fresh = false;
                    if (paint(window))
                        redraw();
                }
            });
        paint(window);
    }

    // Rebuilds the content rows from the saved copy and the sky. False when
    // there was nothing to do.
    template<typename Window>
    bool paint(Window& window)
    {
        if (not m_stars or (int)window.size.column != m_window_cols or m_saved.empty()
            or m_top + (int)m_saved.size() > (int)window.size.line)
            return false;
        int cols = m_window_cols, rows = (int)window.size.line;
        if (cols != m_cols or rows != m_rows)
        {
            m_cols = cols;
            m_rows = rows;
            m_stars->resize(cols, rows);
            m_fresh = false;
        }
        bool transparent = not m_default.bg.isRGB() and not m_bg_override;
        uint32_t base = m_default.bg.isRGB()
            ? ((uint32_t)m_default.bg.r << 16 | (uint32_t)m_default.bg.g << 8 | m_default.bg.b)
            : m_bg_override.value_or(0u);
        if (not m_fresh)
        {
            m_stars->paint(base, m_intensity, transparent, m_sky_cells);
            m_fresh = true;
        }

        for (int r = 0; r < (int)m_saved.size(); ++r)
        {
            const auto& saved = m_saved[r];
            const int y = m_top + r;
            const bool text_row = r < m_text_rows;
            // The line rule, on what Kakoune drew on this row.
            int first = -1, end = 0, col = 0;
            for (auto& cell : saved)
            {
                if (cell.text != " " and cell.width > 0)
                {
                    if (first < 0)
                        first = col;
                    end = col + cell.width;
                }
                col += cell.width;
            }
            bgcore::Span span{};
            if (text_row and first >= 0)
                span = bgcore::solid_span(first, end);

            auto& line = window.lines[(size_t)y];
            line.atoms.clear();
            col = 0;
            for (auto& cell : saved)
            {
                bool paintable = cell.width == 1 and (col < span.from or col >= span.to)
                    and (text_row ? (cell.text == " " and cell.face == m_default) : true)
                    and y < m_rows and col < m_cols;
                if (paintable)
                {
                    const auto& sky = m_sky_cells[(size_t)(y * m_cols + col)];
                    Face face = m_default;
                    face.fg = rgb(sky.fg);
                    if (not transparent)
                        face.bg = rgb(sky.bg);
                    face.attributes = Attribute::Normal;
                    line.append(String{Codepoint{sky.ch}}, 0, face);
                }
                else
                    line.append(cell.text, 0, cell.face);
                col += cell.width;
            }
        }
        return true;
    }

private:
    struct SavedCell
    {
        String text;     // one code point (plus any zero-width ones after it)
        int width = 1;   // columns: 1, or 2 for a wide character
        Face face;
    };

    template<typename Line>
    static std::vector<SavedCell> cells_of(const Line& line)
    {
        std::vector<SavedCell> out;
        for (auto& atom : line.atoms)
        {
            for (auto it = atom.text.begin(), end = atom.text.end(); it != end; )
            {
                auto start = it;
                Codepoint cp = utf8::read_codepoint(it, end);
                int w = (int)codepoint_width(cp);
                if (w == 0 and not out.empty())
                    out.back().text += StringView{start, it};
                else
                    out.push_back({String{StringView{start, it}}, std::max(w, 1), atom.face});
            }
            for (int i = 0; i < (int)atom.skip; ++i)
                out.push_back({String{" "}, 1, atom.face});
        }
        return out;
    }

    static Color rgb(uint32_t c)
    {
        return Color{(unsigned char)(c >> 16), (unsigned char)(c >> 8), (unsigned char)c};
    }

    static constexpr auto tick = std::chrono::milliseconds{1000 / 24};

    int m_sky = 0, m_speed = 3, m_intensity = 10;
    Optional<uint32_t> m_bg_override;
    std::unique_ptr<bgcore::Stars> m_stars;
    std::vector<bgcore::Cell> m_sky_cells;
    int m_cols = 0, m_rows = 0;
    bool m_fresh = false;

    std::vector<std::vector<SavedCell>> m_saved;
    int m_top = 0, m_text_rows = 0, m_window_cols = 0;
    Face m_default;

    std::unique_ptr<Timer> m_timer;
    TimePoint m_last = Clock::now();
};

}

#endif // backdrop_hh_INCLUDED
