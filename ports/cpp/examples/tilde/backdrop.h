// backdrop.h: the Starlight background for Tilde (https://os.ghalkes.nl/tilde),
// added to libt3widget, the library Tilde draws its windows with.
//
// Copyright (c) 2026 Helsing. MIT license (see ports/LICENSE).
//
// WHAT THIS NEEDS TO WORK IN TILDE
//
//   * libt3widget's source, release 1.2.2 (libt3widget-1.2.2.tar.bz2 from
//     https://os.ghalkes.nl/dist/), and Tilde 1.1.3 with the libraries it
//     needs (libtranscript, libt3config, libt3key, libt3window,
//     libt3highlight), from the same place or from your system's packages.
//     Tilde itself is not changed: it picks the sky up from libt3widget.
//   * A C++17 compiler (the one that builds libt3widget).
//   * This file in libt3widget's src/widgets/ folder, with the C++ core
//     ports/cpp/bgcore.hpp next to it and starlight_skies.hh, the seven sky
//     photos as byte arrays (they are built into the library). apply.sh in
//     this folder copies the two headers, writes starlight_skies.hh from
//     ports/shared/skies/ and applies libt3widget.patch.
//   * libt3widget.patch: in src/widgets/editwindow.cc, the include of this
//     file, one line each in the edit window's constructor and destructor
//     (so the sky knows which windows to redraw) and three calls in
//     edit_window_t::repaint_screen(): after each text row, after each
//     wrapped row and after the rows below the text. It also drops one
//     include of a GNU-only header from src/widgets/menu.cc, so the library
//     builds with clang on macOS; nothing else changes.
//   * A terminal with 256 colours. libt3window, which libt3widget draws
//     with, knows only the 256-colour palette, so every colour here is the
//     nearest of those 256: the stars are fine, the nebula gets visible bands.
//   * Nothing beyond the C++ standard library and the t3 libraries.
//
// HOW TO TURN IT ON
//
// Tilde's settings file has a fixed list of options, so this is set with
// environment variables (read when Tilde starts):
//
//   TILDE_STARLIGHT=2             the sky, 1..7; unset means off
//   TILDE_STARLIGHT_SPEED=3       twinkle and meteor speed, 1..10
//   TILDE_STARLIGHT_INTENSITY=10  nebula strength, 1..10
//   TILDE_STARLIGHT_BG=1e1e2e     the background colour to blend the nebula
//                                 over, as RRGGBB, when Tilde's text colour
//                                 scheme leaves the background to the
//                                 terminal; without it only the stars are
//                                 drawn there. (Tilde's own scheme has a blue
//                                 background, which is used as it is.)
//
// HOW IT DRAWS
//
// Tilde repaints the rows of its text window that changed. After a row's
// text is drawn, this works out from the line itself where its first and
// last visible characters are (tabs, wide characters and sideways
// scrolling included), keeps 3 plain cells either side (the line rule,
// bgcore::solid_span) and paints the sky into the cells outside. Rows below
// the end of the file are all sky. A thread advances the sky 24 times a
// second; when it moved, it asks the main loop (libt3widget's
// signal_update) to repaint every edit window. The sky is indexed by screen
// position, so it runs on across split windows.
//
// KNOWN LIMITS
//
//   * 256 colours only (see above).
//   * With line wrapping on, a line that wraps keeps all its rows plain;
//     lines that fit on one row get the line rule as usual.
//   * The sky is painted over plain text cells only by position: a
//     selection that runs past the end of a line is drawn up to the line's
//     end plus the 3-cell margin, the rest of that row shows the sky.

#ifndef T3_WIDGET_BACKDROP_H
#define T3_WIDGET_BACKDROP_H

#include "bgcore.hpp"
#include "starlight_skies.hh"

#include <atomic>
#include <chrono>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <vector>

namespace t3widget {
namespace backdrop {

struct state_t {
  std::mutex mutex;
  bool checked = false, on = false;
  int sky = 0, speed = 3, intensity = 10;
  bool have_bg = false;
  uint32_t bg = 0;
  bgcore::Stars *stars = nullptr;
  std::vector<bgcore::Cell> cells;
  int cols = 0, rows = 0;
  bool fresh = false;
  std::atomic<bool> moved{false};
  std::set<edit_window_t *> windows;
};

inline state_t &state() {
  static state_t *s = new state_t;  // never freed: the ticker thread may outlive main()
  return *s;
}

inline int level(const char *name, int def) {
  const char *v = getenv(name);
  int n = v ? atoi(v) : 0;
  return n >= 1 && n <= 10 ? n : def;
}

// RRGGBB of one of the 256 xterm colours.
inline uint32_t palette_rgb(int i) {
  static const uint32_t base[16] = {0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd,
                                    0x00cdcd, 0xe5e5e5, 0x7f7f7f, 0xff0000, 0x00ff00, 0xffff00,
                                    0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff};
  static const int lv[6] = {0, 95, 135, 175, 215, 255};
  if (i < 16) return base[i];
  if (i < 232) {
    i -= 16;
    return (uint32_t)lv[i / 36] << 16 | (uint32_t)lv[i / 6 % 6] << 8 | (uint32_t)lv[i % 6];
  }
  uint32_t g = 8 + 10 * (i - 232);
  return g << 16 | g << 8 | g;
}

// The nearest of the 256 xterm colours (6x6x6 cube or grey ramp).
inline int palette_index(uint32_t c) {
  static const int lv[6] = {0, 95, 135, 175, 215, 255};
  int rgb[3] = {(int)(c >> 16 & 255), (int)(c >> 8 & 255), (int)(c & 255)}, k[3];
  for (int i = 0; i < 3; i++) k[i] = rgb[i] < 48 ? 0 : rgb[i] < 115 ? 1 : (rgb[i] - 35) / 40;
  int dc = 0, dg = 0, gi = ((rgb[0] + rgb[1] + rgb[2]) / 3 - 3) / 10;
  gi = gi < 0 ? 0 : gi > 23 ? 23 : gi;
  for (int i = 0; i < 3; i++) {
    dc += (rgb[i] - lv[k[i]]) * (rgb[i] - lv[k[i]]);
    dg += (rgb[i] - (8 + 10 * gi)) * (rgb[i] - (8 + 10 * gi));
  }
  return dg < dc ? 232 + gi : 16 + 36 * k[0] + 6 * k[1] + k[2];
}

inline void utf8(uint32_t cp, std::string &out) {
  out.clear();
  if (cp < 0x80) {
    out += (char)cp;
  } else if (cp < 0x800) {
    out += (char)(0xc0 | cp >> 6);
    out += (char)(0x80 | (cp & 0x3f));
  } else if (cp < 0x10000) {
    out += (char)(0xe0 | cp >> 12);
    out += (char)(0x80 | (cp >> 6 & 0x3f));
    out += (char)(0x80 | (cp & 0x3f));
  } else {
    out += (char)(0xf0 | cp >> 18);
    out += (char)(0x80 | (cp >> 12 & 0x3f));
    out += (char)(0x80 | (cp >> 6 & 0x3f));
    out += (char)(0x80 | (cp & 0x3f));
  }
}

// Reads the settings once and starts the ticker. Runs on the main thread.
inline void setup() {
  state_t &s = state();
  s.checked = true;
  const char *v = getenv("TILDE_STARLIGHT");
  int n = v ? atoi(v) : 0;
  t3_term_caps_t caps;
  t3_term_get_caps(&caps);
  if (n < 1 || n > 7 || caps.colors < 256) return;
  s.sky = n;
  s.speed = level("TILDE_STARLIGHT_SPEED", 3);
  s.intensity = level("TILDE_STARLIGHT_INTENSITY", 10);
  if ((v = getenv("TILDE_STARLIGHT_BG")) != nullptr) {
    const char *hex = v[0] == '#' ? v + 1 : v;
    char *end;
    unsigned long c = strtoul(hex, &end, 16);
    if (strlen(hex) == 6 && *end == 0) {
      s.bg = (uint32_t)c;
      s.have_bg = true;
    }
  }
  const unsigned char *photo = starlight_skies[n - 1];
  s.stars = new bgcore::Stars((uint32_t)std::chrono::steady_clock::now().time_since_epoch().count(),
                              std::vector<uint8_t>(photo, photo + bgcore::SKY_BYTES),
                              bgcore::sky_flags(n));
  s.on = true;

  // On the main thread: the sky moved, so repaint the edit windows.
  connect_update_notification([] {
    state_t &st = state();
    if (st.moved.exchange(false)) {
      std::lock_guard<std::mutex> lock(st.mutex);
      for (edit_window_t *w : st.windows) w->force_redraw();
    }
  });
  std::thread([] {
    state_t &st = state();
    auto last = std::chrono::steady_clock::now();
    while (true) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1000 / 24));
      auto now = std::chrono::steady_clock::now();
      double dt = std::chrono::duration<double>(now - last).count();
      last = now;
      bool moved;
      {
        std::lock_guard<std::mutex> lock(st.mutex);
        moved = st.stars->advance(dt, st.speed);
        if (moved) st.fresh = false;
      }
      if (moved && !st.moved.exchange(true)) signal_update();
    }
  }).detach();
}

inline void add(edit_window_t *w) {
  std::lock_guard<std::mutex> lock(state().mutex);
  state().windows.insert(w);
}

inline void remove(edit_window_t *w) {
  std::lock_guard<std::mutex> lock(state().mutex);
  state().windows.erase(w);
}

// Paints the sky into row y of win, outside the columns [from, to).
inline void paint_row(t3window::window_t &win, int y, int from, int to, t3_attr_t text_attr) {
  state_t &s = state();
  if (!s.checked) setup();
  if (!s.on) return;
  std::lock_guard<std::mutex> lock(s.mutex);

  int th, tw;
  t3_term_get_size(&th, &tw);
  if (tw != s.cols || th != s.rows) {
    s.cols = tw;
    s.rows = th;
    s.stars->resize(tw, th);
    s.fresh = false;
  }
  // The background to blend over: the text colours' own, else the setting.
  int bg_field = (int)((text_attr & T3_ATTR_BG_MASK) >> (T3_ATTR_COLOR_SHIFT + 9));
  bool own_bg = bg_field >= 1 && bg_field <= 256;
  bool transparent = !own_bg && !s.have_bg;
  uint32_t base = own_bg ? palette_rgb(bg_field - 1) : s.bg;
  static uint32_t last_base = 0xffffffff;
  static bool last_transparent = false;
  if (base != last_base || transparent != last_transparent) {
    last_base = base;
    last_transparent = transparent;
    s.fresh = false;
  }
  if (!s.fresh) {
    s.stars->paint(base, s.intensity, transparent, s.cells);
    s.fresh = true;
  }

  const int ay = t3_win_get_abs_y(win.get()) + y, ax = t3_win_get_abs_x(win.get());
  const int width = win.get_width();
  if (ay < 0 || ay >= s.rows) return;
  std::string glyph;
  for (int x = 0; x < width; x++) {
    if (x >= from && x < to) continue;
    if (ax + x < 0 || ax + x >= s.cols) continue;
    const bgcore::Cell &c = s.cells[(size_t)ay * s.cols + ax + x];
    t3_attr_t attr = T3_ATTR_FG(palette_index(c.fg));
    if (!transparent) attr |= T3_ATTR_BG(palette_index(c.bg));
    utf8(c.ch, glyph);
    win.set_paint(y, x);
    win.addnstr(glyph.data(), glyph.size(), attr);
  }
}

// A row showing one whole buffer line (leftcol: the sideways scroll).
inline void text_row(t3window::window_t &win, int y, const text_line_t &line, text_pos_t leftcol,
                     int tabsize, t3_attr_t text_attr) {
  const std::string &d = line.get_data();
  size_t p = d.find_first_not_of(" \t"), q = d.find_last_not_of(" \t");
  if (p == std::string::npos) {
    paint_row(win, y, 0, 0, text_attr);
    return;
  }
  int first = (int)(line.calculate_screen_width(0, (text_pos_t)p, tabsize) - leftcol);
  int end = (int)(line.calculate_screen_width(0, (text_pos_t)q + 1, tabsize) - leftcol);
  bgcore::Span span = bgcore::solid_span(first, end);
  paint_row(win, y, span.from, span.to, text_attr);
}

}  // namespace backdrop
}  // namespace t3widget

#endif
