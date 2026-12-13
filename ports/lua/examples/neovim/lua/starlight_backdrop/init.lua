-- starlight_backdrop: the Starlight background behind Neovim's text.
--
-- How it draws (Neovim has no layer behind the text, so it paints *around*
-- it, which is exactly what the line rule asks for):
--
-- * Buffer lines: a decoration provider adds ephemeral extmarks on every
--   redraw. Each one is overlay virtual text at a fixed window column
--   (virt_text_win_col): one chunk for the leading blank part of the line,
--   one for everything after the text. Ephemeral marks live for one redraw
--   only, so nothing piles up and every window gets its own picture.
-- * Rows past the end of the buffer (the `~` rows): no extmark can go
--   there, so a borderless, unfocusable float at the lowest z-index covers
--   just that area.
-- * A libuv timer advances the core and asks for a redraw only when the
--   core says something moved.
--
-- Limits: the current window only; with 'wrap' on, a wrapped line's extra
-- screen rows get no background (rows are matched one per buffer line);
-- folds are treated like single lines.

local api, uv = vim.api, vim.uv or vim.loop

local ok, bg = pcall(require, "starlight_backdrop.bgcore")
if not ok then bg = require("bgcore") end

local M = {}

-- Where the shared sky files are: the ports folder's layout, unless configured.
local here = debug.getinfo(1, "S").source:sub(2):match("(.*)/")
local default_skies = here and (here .. "/../../../../../shared/skies") or "shared/skies"

M.config = {
  sky = 1,                -- Starlight 1..7
  intensity = 10,         -- 1..10
  speed = 3,              -- 1..10
  fps = 24,
  sky_dir = default_skies,
  tab_width = nil,        -- nil: each buffer's 'tabstop'
}

local ns = api.nvim_create_namespace("starlight_backdrop")
local state = {
  on = false,
  layer = nil,      -- bg.Stars
  frame = bg.new_frame(),
  cols = 0, rows = 0,
  win = nil,        -- the window drawn in
  hl = {},          -- highlight group per colour pair
  float = nil, float_buf = nil,
  timer = nil,
  last = nil,
  names = nil,      -- highlight group per cell of the last painted frame
}

-- The theme background; nil when Normal has none (a see-through terminal).
local function theme_bg()
  local n = api.nvim_get_hl(0, { name = "Normal", link = false })
  return n.bg
end

-- A highlight group for one fg/bg pair, made on first use.
local function hl_for(fg, bgc, see_through)
  local key = see_through and ("t" .. fg) or (fg * 16777216 + bgc)
  local name = state.hl[key]
  if not name then
    name = see_through and string.format("EdBg%06x", fg) or string.format("EdBg%06x%06x", fg, bgc)
    api.nvim_set_hl(0, name, see_through and { fg = fg } or { fg = fg, bg = bgc })
    state.hl[key] = name
  end
  return name
end

-- Virtual-text chunks for cells [from, to) of layer row y. Runs inside
-- the decoration provider, so it only reads names made by paint().
local function chunks(y, from, to)
  local out, f, cols = {}, state.frame, state.cols
  local run, run_hl = {}, nil
  for x = from, to - 1 do
    local i = y * cols + x + 1
    local h = state.names[i]
    if h ~= run_hl and #run > 0 then
      out[#out + 1] = { table.concat(run), run_hl }
      run = {}
    end
    run_hl = h
    run[#run + 1] = bg.utf8_char(f.ch[i])
  end
  if #run > 0 then out[#out + 1] = { table.concat(run), run_hl } end
  return out
end

local function make_layer()
  local c = M.config
  local seed = math.floor(uv.hrtime() / 1000) % 2147483648
  local f = assert(io.open(c.sky_dir .. "/starlight" .. c.sky .. ".bin", "rb"), "starlight_backdrop: no sky file in " .. c.sky_dir)
  local photo = f:read("*a")
  f:close()
  return bg.Stars.new(seed, photo, bg.sky_flags(c.sky))
end

-- Paints the layer and names a highlight group for every cell (outside
-- the decoration provider, where making highlight groups is safe).
local function paint()
  local base = theme_bg()
  local c, f = M.config, state.frame
  state.layer:paint(base or 0, c.intensity, base == nil, f)
  local names = {}
  for i = 1, state.cols * state.rows do names[i] = hl_for(f.fg[i], f.bg[i], base == nil) end
  state.names = names
end

-- The text area of a window: width without number/sign columns, height.
local function text_area(win)
  local info = vim.fn.getwininfo(win)[1]
  return info.width - info.textoff, info.height, info.textoff, info.topline
end

-- Draw the `~` rows with a float; hide it when there are none.
local function draw_tail(win, used)
  local width, height, textoff = text_area(win)
  local rows = height - used
  if rows <= 0 then
    if state.float and api.nvim_win_is_valid(state.float) then api.nvim_win_hide(state.float) end
    state.float = nil
    return
  end
  if not (state.float_buf and api.nvim_buf_is_valid(state.float_buf)) then
    state.float_buf = api.nvim_create_buf(false, true)
  end
  local conf = {
    relative = "win", win = win, row = used, col = textoff, width = width, height = rows,
    style = "minimal", focusable = false, zindex = 1,
  }
  if state.float and api.nvim_win_is_valid(state.float) then
    api.nvim_win_set_config(state.float, conf)
  else
    conf.noautocmd = true -- only when opening: Neovim 0.10 refuses it on an existing window
    state.float = api.nvim_open_win(state.float_buf, false, conf)
    vim.wo[state.float].winhighlight = "Normal:Normal"
  end
  local lines = {}
  for r = 1, rows do lines[r] = string.rep(" ", width) end
  api.nvim_buf_set_lines(state.float_buf, 0, -1, false, lines)
  api.nvim_buf_clear_namespace(state.float_buf, ns, 0, -1)
  for r = 0, rows - 1 do
    api.nvim_buf_set_extmark(state.float_buf, ns, r, 0, {
      virt_text = chunks(used + r, 0, width), virt_text_pos = "overlay",
    })
  end
end

-- Decoration provider: background around each visible buffer line.
local function on_line(_, win, buf, row)
  if not state.on or win ~= state.win or not state.layer then return end
  local y = row - (state.topline - 1)
  if y < 0 or y >= state.rows then return end
  local line = api.nvim_buf_get_lines(buf, row, row + 1, false)[1] or ""
  local from, to
  if line:find("%S") then
    -- The editor's own widths: leading blank part and text end, in display cells.
    local lead = line:match("^[ \t]*")
    local body = line:gsub("[ \t]+$", "")
    local first = vim.fn.strdisplaywidth(lead)
    local last_end = vim.fn.strdisplaywidth(body)
    from, to = bg.solid_span(first, last_end)
  else
    from, to = 0, 0 -- blank: all background
  end
  from, to = from - state.leftcol, to - state.leftcol
  local function put(a, b)
    a, b = math.max(a, 0), math.min(b, state.cols)
    if b > a then
      api.nvim_buf_set_extmark(buf, ns, row, 0, {
        ephemeral = true, virt_text = chunks(y, a, b),
        virt_text_pos = "overlay", virt_text_win_col = a, hl_mode = "replace",
      })
    end
  end
  if to <= 0 or from >= state.cols then
    put(0, state.cols)
  else
    put(0, from)
    put(to, state.cols)
  end
end

local function on_win(_, win, _, topline)
  if not state.on or win ~= state.win then return false end
  state.topline = topline + 1
  state.leftcol = api.nvim_win_call(win, function() return vim.fn.winsaveview().leftcol end)
  return state.names ~= nil
end

local function tick()
  if not state.on then return end
  local win = api.nvim_get_current_win()
  if api.nvim_win_get_config(win).relative ~= "" then return end -- skip floats
  local width, height, _, topline = text_area(win)
  local now = uv.hrtime()
  local dt = state.last and (now - state.last) / 1e9 or 0
  state.last = now
  local moved = state.layer:advance(dt, M.config.speed)
  if width ~= state.cols or height ~= state.rows then
    state.cols, state.rows = width, height
    state.layer:resize(width, height)
    moved = true
  end
  if not moved and win == state.win then return end
  state.win = win
  paint()
  -- Rows taken by text: from the top line to the end of the buffer.
  local last = api.nvim_buf_line_count(api.nvim_win_get_buf(win))
  local used = api.nvim_win_text_height(win, { start_row = topline - 1, end_row = last - 1 }).all
  draw_tail(win, math.min(used, height))
  api.nvim__redraw({ win = win, valid = false, flush = true })
end

function M.start()
  if state.on then return end
  state.on = true
  state.layer = make_layer()
  state.cols, state.rows, state.last = 0, 0, nil
  state.timer = uv.new_timer()
  state.timer:start(0, math.floor(1000 / M.config.fps), vim.schedule_wrap(tick))
end

function M.stop()
  state.on = false
  if state.timer then
    state.timer:stop()
    state.timer:close()
    state.timer = nil
  end
  if state.float and api.nvim_win_is_valid(state.float) then api.nvim_win_close(state.float, true) end
  state.float = nil
  vim.cmd("redraw!")
end

function M.toggle()
  if state.on then M.stop() else M.start() end
end

-- Restart with new settings, e.g. setup({ sky = 3 }).
function M.setup(opts)
  M.config = vim.tbl_extend("force", M.config, opts or {})
  if state.on then
    M.stop()
    M.start()
  end
end

-- Highlight groups are tied to colours; a new colour scheme clears them.
api.nvim_create_autocmd("ColorScheme", { callback = function() state.hl = {} end })

api.nvim_set_decoration_provider(ns, { on_win = on_win, on_line = on_line })

-- For tests: the state, read-only by convention.
M._state = state

return M
