-- bgcore.lua: the Starlight background (star field and still nebula) for text editors.
--
-- Pure Lua 5.1 (also runs on LuaJIT, Lua 5.2-5.4 and gopher-lua): no bit
-- operations, no utf8 library, no C modules. It never draws: each frame it
-- fills three flat arrays (glyph code point, fg, bg; 1-based, row by row)
-- with what goes *behind* the editor's text. The line rule (line_span /
-- solid_span) says which cells the editor keeps for its own text.
--
-- Everything follows ../SPEC.md; section names in the comments match.
--
--   local bg = require("bgcore")
--   local stars = bg.Stars.new(seed, photo_string, bg.sky_flags(n))
--   stars:resize(cols, rows)
--   local out = bg.new_frame()
--   if stars:advance(dt, speed) then stars:paint(theme_bg, intensity, false, out) end
--   -- out.ch[i], out.fg[i], out.bg[i] for i = y * cols + x + 1
--
-- INTEGRATING INTO AN EDITOR: what your editor has to give this core
--
--  1. Drawing one cell. A way to put a character with a 24-bit foreground
--     and background at screen position (x, y), after the editor has drawn
--     its own text (or underneath it). Truecolor terminal needed; without
--     it, map the colours to the nearest of 256 yourself.
--  2. The theme background, as 0xRRGGBB. If the theme has none (a
--     see-through terminal), pass 0 and transparent = true: then only the
--     stars are painted, with no nebula wash.
--  3. A timer, about 24 times a second, that calls stars:advance(dt, speed)
--     with dt = seconds since the last call, then stars:paint, then asks the
--     editor to redraw. stars:advance returns false when nothing moved.
--  4. For each visible row, the text of the buffer line shown there (or
--     nothing for rows past the end of the file), the tab width and the
--     horizontal scroll. bg.line_span turns a line into the columns the
--     editor keeps for its text; everything else is background.
--  5. One sky photo, shared/skies/starlightN.bin (N = 1..7, 168 x 112 RGB,
--     56448 bytes), read into memory, and bg.sky_flags(N).
--
-- THE FRAME, in short
--
--     stars:resize(screen_cols, screen_rows)   on start and on every resize
--     stars:advance(dt, speed); stars:paint(...)   fills cells[y * cols + x]
--     for each visible row y of each window:
--         from, to = bg.line_span(line, tab_width) minus horizontal scroll
--         for each text column x outside [from, to):
--             if the editor left that cell blank on the theme background:
--                 draw cells[screen_y * cols + screen_x]
--
-- The cell grid covers the whole screen, so the sky runs on across split
-- windows: index it by screen position, not window position. Only paint
-- cells the editor left plain, so the cursor line, selections and
-- diagnostics keep their own look. Speed and intensity are levels 1..10.
-- Working examples for real editors are in examples/ (see its READMEs).

local floor, sqrt, sin, exp, fmod, abs = math.floor, math.sqrt, math.sin, math.exp, math.fmod, math.abs
local min, max = math.min, math.max

local M = {}

M.LEVELS = 10
local STRENGTH = { 0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0 }

-- ================================================================ helpers

local function level_index(level)
  level = floor(level)
  if level < 1 then return 1 end
  if level > 10 then return 10 end
  return level
end

local function clamp(v, lo, hi)
  if v < lo then return lo end
  if v > hi then return hi end
  return v
end

-- The spec's round: only ever used on non-negative values.
local function round(v) return floor(v + 0.5) end

local function lerp(a, b, t) return a + (b - a) * t end

--- Intensity 1..10 as a blend strength 0.05..1.
function M.strength(level) return STRENGTH[level_index(level)] end

--- Blend two 0xRRGGBB colours; t is clamped to 0..1.
function M.mix(a, b, t)
  t = clamp(t, 0, 1)
  local out = 0
  for _, unit in ipairs({ 65536, 256, 1 }) do
    local x = floor(a / unit) % 256
    local y = floor(b / unit) % 256
    out = out + round(x + (y - x) * t) * unit
  end
  return out
end
local mix = M.mix

-- hash01: integer-only maths on doubles below 2^53, so every language gets
-- the same bits. fmod (always exact) rather than %, which divides first and
-- can be off by one this close to 2^53.
local P = 67108859
local function hmix(h)
  h = fmod(h, P)
  h = fmod(h * h + 11, P)
  h = fmod(h * 40503 + floor(h / 4093) + 7, P)
  h = fmod(h * h + 23, P)
  return h
end

--- The one random source: a stateless hash of three non-negative integers
--- to [0, 1). seed < 2^31, a < 2^40, b < 2^30.
function M.hash01(seed, a, b)
  return hmix(hmix(hmix(seed) + a) + b * 977 + 1) / P
end
local hash01 = M.hash01

--- A frame to paint into: three flat arrays, one entry per cell.
function M.new_frame() return { ch = {}, fg = {}, bg = {} } end

-- ================================================================ starlight

M.SKY_W, M.SKY_H = 168, 112
M.SKY_BYTES = 168 * 112 * 3
M.SKY_CORE, M.SKY_STARS_ONLY, M.SKY_GREEN_ONLY = 1, 2, 4

--- The flags for Starlight 1..7 (as a table of booleans).
function M.sky_flags(n)
  return { core = n == 1, stars_only = n == 3, green_only = n == 6 }
end

local SPEED_STARS = { 0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0 }
local TAU = 6.283185307179586
local LV, LIFT, TRAIL = 9, 0.18, 4
local BIG_GAP, STAR_GAP = 8, 2
local MIN_GAP, FIRST_AT, FLARE_FALL = 21, 6, 3
local SIZE_BELOW = { 0.05, 0.22, 0.50, 0.992 }
local SIZE_BANDS = { { 7, 9 }, { 6, 8 }, { 4, 6 }, { 3, 5 }, { 2, 3 }, { 0, 2 } } -- by size 0..5
local BRAILLE = { 0x2801, 0x2802, 0x2804, 0x2840, 0x2808, 0x2810, 0x2820, 0x2880 }
local SIZED = { 0x2E, 0x00B7, 0x2219, 0x2022 } -- . · ∙ •
local GIANT = { 0x2727, 0x2606, 0x2726, 0x2605, 0x2734 } -- ✧ ☆ ✦ ★ ✴
local HEAD = 0x2726
local TRAIL_GLYPHS = { 0x2022, 0x2219, 0x00B7, 0x2E } -- • ∙ · .
local GREEN_KIND = { 5, 7, 8, 3, 5, 8, 8, 7, 8 }
local STAR_COLORS = {
  { 0x4a0b1b, 0x6e1129, 0x931a38, 0xb8284a, 0xdd4a66, 0xf58a9c }, -- red
  { 0x6b4d0c, 0x9a7213, 0xc79a1c, 0xe6b930, 0xf7d25f, 0xfff0b3 }, -- gold
  { 0x14214f, 0x1d3377, 0x2b4aa3, 0x3f66d0, 0x6b91ee, 0xa9c2ff }, -- blue
  { 0x4a4a55, 0x7b7b88, 0xa9a9b6, 0xd2d2dc, 0xeeeef5, 0xffffff }, -- white
  { 0x2e1058, 0x44198a, 0x5e2cb8, 0x7a4fd9, 0x9d7cf0, 0xc8b4ff }, -- violet
  { 0x123a1c, 0x1b5a2a, 0x2a8040, 0x45a85c, 0x71cc86, 0xaef0bd }, -- green
  { 0x0a4a66, 0x0c6e96, 0x1294c4, 0x2cb8ea, 0x6fd6ff, 0xbdeeff }, -- cyan
  { 0x16604f, 0x23917b, 0x3cc2a6, 0x62e6c6, 0x9bf7de, 0xd4fff2 }, -- teal
  { 0x0b4647, 0x106d6f, 0x1a9a9a, 0x2ec4c0, 0x63e3dc, 0xb0f7f2 }, -- sea
}

-- RAMP[kind + 1][shade + 1]: 9 shades per colour from its 6 stops.
local RAMP = {}
for k = 1, 9 do
  RAMP[k] = {}
  for i = 0, LV - 1 do
    local pos = i / (LV - 1) * 5
    local j = min(floor(pos), 4)
    RAMP[k][i + 1] = mix(STAR_COLORS[k][j + 1], STAR_COLORS[k][j + 2], pos - j)
  end
end
local TRAIL_A, TRAIL_B = RAMP[7][7], STAR_COLORS[4][6]

local Stars = {}
Stars.__index = Stars
M.Stars = Stars

--- photo: the sky file's bytes as a Lua string (shared/skies/starlightN.bin).
--- flags: from sky_flags(n).
function Stars.new(seed, photo, flags)
  return setmetatable({
    seed = fmod(floor(seed), 2147483648), photo = photo, flags = flags,
    cols = 0, rows = 0,
    rgb = {}, stars = {}, steps = {}, flare = {},
    meteors = {}, trails = {},
    spawned = 0, last_meteor = FIRST_AT - MIN_GAP, time = 0,
  }, Stars)
end

-- Photo lookup: the photo covers the screen; a cell is 1 wide, 2 tall.
function Stars:px(i, j, c)
  local at = (j * 168 + i) * 3 + c + 1
  local b = self.photo:byte(at)
  return b or 0
end

function Stars:photo_at(x, y)
  local win_w, win_h = self.cols, 2 * self.rows
  local scale = max(win_w / 168, win_h / 112)
  local u = (x + 0.5) / scale + (168 - win_w / scale) / 2
  local v = (2 * (y + 0.5)) / scale + (112 - win_h / scale) / 2
  u = clamp(u - 0.5, 0, 168 - 1.001)
  v = clamp(v - 0.5, 0, 112 - 1.001)
  local iu, iv = floor(u), floor(v)
  local fu, fv = u - iu, v - iv
  local rgb = {}
  for c = 0, 2 do
    rgb[c + 1] = lerp(lerp(self:px(iu, iv, c), self:px(iu + 1, iv, c), fu),
      lerp(self:px(iu, iv + 1, c), self:px(iu + 1, iv + 1, c), fu), fv)
  end
  return rgb
end

local function lum(c) return 0.2126 * c[1] + 0.7152 * c[2] + 0.0722 * c[3] end

-- Clouds: how much nebula a colour holds (the sum of the four clouds).
local CLOUD_AT = { { 10, 60 }, { 295, 55 }, { 232, 38 }, { 188, 32 } }
local function clouds(rgb)
  local r, g, b = rgb[1], rgb[2], rgb[3]
  local hi, lo = max(r, g, b), min(r, g, b)
  local d, hue = hi - lo, nil
  if d <= 0 then
    hue = 230
  elseif hi == r then
    local m = fmod((g - b) / d, 6)
    if m < 0 then m = m + 6 end -- Euclidean mod 6
    hue = 60 * m
  elseif hi == g then
    hue = 60 * ((b - r) / d + 2)
  else
    hue = 60 * ((r - g) / d + 4)
  end
  local w, total = {}, 0
  for j = 1, 4 do
    local gap = abs(hue - CLOUD_AT[j][1])
    w[j] = max(1 - min(gap, 360 - gap) / CLOUD_AT[j][2], 0)
    total = total + w[j]
  end
  local strength = clamp(lum(rgb) / 95, 0, 1) ^ 0.6
  if total <= 0 then return strength end
  local sum = 0
  for j = 1, 4 do sum = sum + w[j] / total * strength end
  return sum
end

-- Building the field: one pass over the cells, row by row.
function Stars:build_field()
  local cols, rows, seed, f = self.cols, self.rows, self.seed, self.flags
  local rgbs, stars = {}, {}
  local aspect = 2 * rows / max(cols, 1)
  for y = 0, rows - 1 do
    for x = 0, cols - 1 do
      local idx = y * cols + x
      local px = (x + 0.5) / cols - 0.5
      local py = ((y + 0.5) / rows - 0.5) * aspect
      local dx = (px - 0.03) / 0.15
      local dy = (py + 0.01) / min(0.15, 0.40 * aspect)
      local dc = sqrt(dx * dx + dy * dy)
      local rgb = self:photo_at(x, y)
      rgbs[idx + 1] = rgb
      local hollow = f.core and exp(-(dc * dc * dc)) or clamp((lum(rgb) - 35) / 90, 0, 1)
      local p = f.stars_only and 0.20 or 0.15 + 0.16 * min(clouds(rgb), 1) + 0.14 * hollow
      local u1, u2 = hash01(seed, idx, 1), hash01(seed, idx, 2)
      local u3, u4 = hash01(seed, idx, 3), hash01(seed, idx, 4)
      if u1 < p then
        local mag = clamp(u2 ^ 2.3 + 0.30 * hollow * u2, 0, 1)
        local size = 0
        while size < 4 and not (mag < SIZE_BELOW[size + 1]) do size = size + 1 end
        if size == 4 and hash01(seed, idx, 18) > 0.30 then size = 3 end
        local dot = floor(hash01(seed, idx, 16) * 8) % 8
        if u3 < 0.09 and mag > 0.20 then
          size = 5
          local big = (mag - 0.20) / (1 - 0.20)
          dot = min(floor(big * 3 + hash01(seed, idx, 17) * 2), 4)
        end
        -- Star colour: white and blue gather in the glow, red outside.
        local h = hollow
        local w = { 0.24 * (1 - h) + 0.04 * h, 0.07, 0.14 + 0.60 * h, 0.06 + 0.18 * h, 0.15,
          0.07 * (1 - h) + 0.02 * h, 0.08 + 0.08 * h, 0.07 + 0.08 * h, 0.07 + 0.08 * h }
        local total, acc, kind = 0, 0, 3
        for k = 1, 9 do total = total + w[k] end
        for k = 1, 9 do
          acc = acc + w[k] / total
          if u4 <= acc then
            kind = k - 1
            break
          end
        end
        if f.green_only then kind = GREEN_KIND[kind + 1] end
        local lo, hi = SIZE_BANDS[size + 1][1], SIZE_BANDS[size + 1][2]
        local band = min(lo + floor(hash01(seed, idx, 10) * (hi - lo + 1)), hi)
        stars[#stars + 1] = {
          x = x, y = y, mag = mag, size = size, kind = kind, dot = dot,
          rate = lerp(0.12, 1.07, (band / 9) ^ 1.15) * lerp(0.7, 1.3, hash01(seed, idx, 11)),
          p1 = hash01(seed, idx, 12) * TAU,
          p2 = hash01(seed, idx, 13) * TAU,
        }
      end
    end
  end
  -- Spread big stars: no two within BIG_GAP columns on a row. Stars are in
  -- row order, so only the last kept big star of the row counts.
  if not f.core then
    local row, last = -1, 0
    for _, st in ipairs(stars) do
      if st.size >= 4 then
        if st.y == row and st.x - last < BIG_GAP then
          st.size = 1
          st.mag = min(st.mag, SIZE_BELOW[2])
        else
          row, last = st.y, st.x
        end
      end
    end
  end
  -- Space out: on the plain black sky no star sits right next to a kept one.
  if f.stars_only then
    local kept = {}
    for _, st in ipairs(stars) do
      local prev = kept[#kept]
      if not prev or prev.y ~= st.y or st.x - prev.x >= STAR_GAP then kept[#kept + 1] = st end
    end
    stars = kept
  end
  self.rgb, self.stars, self.steps, self.flare = rgbs, stars, {}, {}
  for i = 1, #stars do self.steps[i], self.flare[i] = 0, 0 end
end

--- Builds a new star field for the size.
function Stars:resize(cols, rows)
  self.cols, self.rows = max(floor(cols), 0), max(floor(rows), 0)
  self.meteors, self.trails = {}, {}
  self:build_field()
end

local function star_level(st, t, flare)
  local tw = (0.5 + 0.5 * sin(TAU * st.rate * t + st.p1) * sin(TAU * 0.41 * st.rate * t + st.p2)) * 1.25
  tw = clamp(tw, 0, 1)
  local flicker = (tw - 0.5) * 2 * 0.38 * (0.30 + 0.70 * sqrt(st.mag))
  return clamp(st.mag * 0.62 + 0.12 + flicker + 0.55 * flare, 0, 1)
end

-- One cell per row, `across` columns sideways, until it leaves the screen.
function Stars:path(x0, y0, across, right)
  local path, i = {}, 0
  for y = y0, self.rows - 1 do
    local x = right and x0 + i * across or x0 - i * across
    if x < 0 or x >= self.cols then break end
    path[#path + 1] = { x, y }
    i = i + 1
  end
  return path
end

-- Plan meteor n; nil if it would be shorter than 3 cells.
function Stars:plan(n, right)
  local cols, rows, seed = self.cols, self.rows, self.seed
  if cols < 4 or rows < 3 then return nil end
  local span = 6 - 2 + 1
  local across = 2 + floor(hash01(seed, n, 5) * span) % span
  local x0 = floor(hash01(seed, n, 2) * cols) % cols
  local y0 = floor(hash01(seed, n, 6) * max(floor(rows / 3), 1))
  local path = self:path(x0, y0, across, right)
  if #path < 3 then
    -- Too near the edge it heads for: start from the other side.
    local off = floor(hash01(seed, n, 3) * cols * 0.4)
    path = self:path(right and off or cols - 1 - off, y0, across, right)
  end
  if #path < 3 then return nil end
  return { start = 0, path = path, speed = lerp(5.5, 7.0, hash01(seed, n, 4)), s = 0 }
end

function Stars:start_shower(t)
  local seed, wave = self.seed, self.spawned
  local count = hash01(seed, wave, 900) < 0.35 and 3 or 2
  local first_right = hash01(seed, wave, 901) < 0.5
  local start = t
  for k = 0, count - 1 do
    local n = self.spawned
    self.spawned = n + 1
    local right = first_right
    if not (k == 0 or hash01(seed, n, 902) < 0.5) then right = not first_right end
    local m = self:plan(n, right)
    if m then
      m.start = start
      self.meteors[#self.meteors + 1] = m
    end
    start = start + lerp(0.15, 1.1, hash01(seed, n, 903))
  end
end

function Stars:move_meteors(dt)
  local t = self.time
  self.trails = {}
  for _, m in ipairs(self.meteors) do
    if t >= m.start then m.s = m.s + m.speed * dt end
  end
  local kept = {}
  for _, m in ipairs(self.meteors) do
    if floor(m.s) < #m.path + TRAIL then kept[#kept + 1] = m end
  end
  self.meteors = kept
  if #kept == 0 and t - self.last_meteor >= MIN_GAP then
    self.last_meteor = t
    self:start_shower(t)
  end
  local flare = self.flare
  for i = 1, #flare do flare[i] = max(flare[i] - FLARE_FALL * dt, 0) end
  for _, m in ipairs(self.meteors) do
    if t >= m.start then
      local step = floor(m.s)
      for back = 0, TRAIL do
        local cell = m.path[step - back + 1]
        if step - back >= 0 and cell then
          if back == 0 then
            self.trails[#self.trails + 1] = { cell[1], cell[2], HEAD, 1 }
          else
            self.trails[#self.trails + 1] = { cell[1], cell[2], TRAIL_GLYPHS[back], 1 - back / (TRAIL + 1) }
          end
        end
      end
      local head = step >= 0 and m.path[step + 1]
      if head then
        -- Stars the head passes flare up.
        for j, st in ipairs(self.stars) do
          if st.y == head[2] and abs(st.x - head[1]) <= 1 then flare[j] = 1 end
        end
      end
    end
  end
end

--- dt: wall seconds since the last call. Returns true when anything moved.
function Stars:advance(dt, speed_level)
  dt = min(dt, 0.25) * SPEED_STARS[level_index(speed_level)]
  self.time = self.time + dt
  local changed = #self.trails > 0
  self:move_meteors(dt)
  changed = changed or #self.trails > 0
  local steps, flare, t = self.steps, self.flare, self.time
  for i, st in ipairs(self.stars) do
    local level = star_level(st, t, flare[i])
    local want = clamp(round((LIFT + (1 - LIFT) * level) * (LV - 1)), 1, LV - 1)
    local have = steps[i]
    -- Sticky: move only on a clear change, or to the very top.
    if want == 0 or want == LV - 1 or abs(want - have) >= 2 then
      if want ~= have then
        steps[i] = want
        changed = true
      end
    end
  end
  return changed
end

local function glyph_of(st)
  if st.size == 0 then return BRAILLE[st.dot % 8 + 1] end
  if st.size == 5 then return GIANT[st.dot % 5 + 1] end
  return SIZED[st.size]
end

local function rgb8(c)
  return clamp(round(c[1]), 0, 255) * 65536 + clamp(round(c[2]), 0, 255) * 256 + clamp(round(c[3]), 0, 255)
end

--- Fills out (from new_frame). transparent: the terminal's own background is
--- in use, so only glyphs are painted (no nebula wash).
function Stars:paint(base, intensity_level, transparent, out)
  local s = M.strength(intensity_level)
  local stars_only = self.flags.stars_only
  local wash = (transparent or stars_only) and 0 or s
  local bright = min(s * 1.6, 1)
  local black = stars_only and not transparent
  local och, ofg, obg, cols = out.ch, out.fg, out.bg, self.cols
  -- The still nebula.
  for i = 1, cols * self.rows do
    local bg = black and 0 or mix(base, rgb8(self.rgb[i]), wash)
    och[i], ofg[i], obg[i] = 32, bg, bg
  end
  for i = cols * self.rows + 1, #och do och[i], ofg[i], obg[i] = nil, nil, nil end
  for j, st in ipairs(self.stars) do
    local step = self.steps[j]
    if step > 0 then
      local i = st.y * cols + st.x + 1
      och[i] = glyph_of(st)
      ofg[i] = mix(obg[i], RAMP[st.kind + 1][step + 1], bright)
    end
  end
  -- Shooting stars: white-hot head, cooling trail.
  for _, tr in ipairs(self.trails) do
    local i, v = tr[2] * cols + tr[1] + 1, tr[4]
    local hot = mix(TRAIL_A, TRAIL_B, min(v * 1.25, 1))
    och[i] = tr[3]
    ofg[i] = mix(obg[i], hot, min((0.25 + v * 1.1) * max(bright, 0.6), 1))
  end
end

-- ================================================================ line rule

--- The solid (theme background) span of a line in display columns, given the
--- column of its first visible character and the column just after its last.
--- Background shows outside [from, to).
function M.solid_span(first, last_end)
  return max(first - 3, 0), last_end + 3
end

local WIDE = {
  { 0x1100, 0x115F }, { 0x2E80, 0x303E }, { 0x3041, 0x33FF }, { 0x3400, 0x4DBF }, { 0x4E00, 0x9FFF },
  { 0xA000, 0xA4CF }, { 0xAC00, 0xD7A3 }, { 0xF900, 0xFAFF }, { 0xFE30, 0xFE4F }, { 0xFF00, 0xFF60 },
  { 0xFFE0, 0xFFE6 }, { 0x1F300, 0x1F64F }, { 0x1F900, 0x1F9FF }, { 0x20000, 0x3FFFD },
}

--- Display width of one code point under the spec's simple rule (not tabs).
function M.char_width(c)
  for _, r in ipairs(WIDE) do
    if c >= r[1] and c <= r[2] then return 2 end
  end
  return 1
end

--- Decodes UTF-8 one code point at a time; a bad byte counts as one.
function M.utf8_codes(s)
  local i, n = 1, #s
  return function()
    if i > n then return nil end
    local b = s:byte(i)
    local extra = b >= 0xF0 and 3 or b >= 0xE0 and 2 or b >= 0xC0 and 1 or 0
    local c = extra == 3 and b % 8 or extra == 2 and b % 16 or extra == 1 and b % 32 or b
    local ok = i + extra <= n
    for k = 1, ok and extra or 0 do
      local cb = s:byte(i + k)
      if cb < 0x80 or cb >= 0xC0 then
        ok = false
        break
      end
      c = c * 64 + cb % 64
    end
    if not ok then c, extra = b, 0 end
    i = i + 1 + extra
    return c
  end
end

--- Measures a UTF-8 line (tabs to multiples of tab_width) and gives its solid
--- span (from, to). A blank line gives 0, 0: all background.
function M.line_span(line, tab_width)
  tab_width = max(tab_width or 4, 1)
  local col, first, last_end = 0, nil, 0
  for c in M.utf8_codes(line) do
    local w = c == 9 and tab_width - col % tab_width or M.char_width(c)
    if c ~= 32 and c ~= 9 then
      first = first or col
      last_end = col + w
    end
    col = col + w
  end
  if not first then return 0, 0 end
  return M.solid_span(first, last_end)
end

--- Encodes a code point as UTF-8 (for drawing the glyphs).
function M.utf8_char(c)
  if c < 0x80 then return string.char(c) end
  if c < 0x800 then return string.char(0xC0 + floor(c / 64), 0x80 + c % 64) end
  if c < 0x10000 then
    return string.char(0xE0 + floor(c / 4096), 0x80 + floor(c / 64) % 64, 0x80 + c % 64)
  end
  return string.char(0xF0 + floor(c / 262144), 0x80 + floor(c / 4096) % 64, 0x80 + floor(c / 64) % 64, 0x80 + c % 64)
end

return M
