-- Golden-frame test for the Lua core: runs shared/cases.txt and compares
-- every dump with shared/golden/ byte for byte (format: SPEC.md, section 7).
--
--   luajit test_golden.lua ..        (or lua5.1 / lua5.4)
local root = arg[1] or ".."
package.path = "./?.lua;" .. package.path
local bg = require("bgcore")

local function read_file(path)
  local f = io.open(path, "rb")
  if not f then return nil end
  local data = f:read("*a")
  f:close()
  return data
end

local passed, failed = 0, 0
local function check(name, got)
  local ok = got == read_file(root .. "/shared/golden/" .. name .. ".txt")
  print((ok and "ok   " or "FAIL ") .. name)
  if ok then passed = passed + 1 else failed = failed + 1 end
end

-- hash01 test vectors: the first thing to check in a new port.
local V = {
  { 0, 0, 0 }, { 1, 0, 0 }, { 7, 1, 1 }, { 7, 2, 1 }, { 42, 1000, 16 }, { 2147483647, 123456789, 903 },
  { 5, 0, 7 }, { 5, 1, 7 }, { 5, 2, 7 }, { 99, 1099511627775, 1073741823 },
}
local out = {}
for _, v in ipairs(V) do
  out[#out + 1] = string.format("hash01(%.0f, %.0f, %.0f) = %.17g\n", v[1], v[2], v[3], bg.hash01(v[1], v[2], v[3]))
end
check("hash01", table.concat(out))

-- `T` for cells left to the text, else ch/fg/bg.
local function dump_frame(parts, c, frame, n)
  parts[#parts + 1] = "frame " .. n .. "\n"
  for y = 0, c.rows - 1 do
    local from, to = 0, 0
    if c.lines[y + 1] then from, to = bg.line_span(c.lines[y + 1], c.tab) end
    local row = {}
    for x = 0, c.cols - 1 do
      local i = y * c.cols + x + 1
      if x >= from and x < to then
        row[#row + 1] = "T"
      else
        row[#row + 1] = string.format("%04X/%06x/%06x", frame.ch[i], frame.fg[i], frame.bg[i])
      end
    end
    parts[#parts + 1] = table.concat(row, " ") .. "\n"
  end
end

local function run_case(c)
  local parts = { "case " .. c.name .. "\n" }
  local frame, layer = bg.new_frame(), nil
  local photo = assert(read_file(root .. "/shared/skies/starlight" .. c.sky .. ".bin"))
  layer = bg.Stars.new(c.seed, photo, bg.sky_flags(c.sky))
  layer:resize(c.cols, c.rows)
  local snap = 1
  for n = 1, c.snaps[#c.snaps] do
    layer:advance(1 / 24, c.speed)
    if n == c.snaps[snap] then
      layer:paint(c.base, c.intensity, c.transparent == 1, frame)
      dump_frame(parts, c, frame, n)
      snap = snap + 1
    end
  end
  return table.concat(parts)
end

local text = assert(read_file(root .. "/shared/cases.txt"))
local c, in_lines = { lines = {}, snaps = {} }, false
for line in (text .. "\n"):gmatch("(.-)\n") do
  if in_lines then
    if line == "end" then
      in_lines = false
      check(c.name, run_case(c))
      c = { lines = {}, snaps = {} }
    else
      c.lines[#c.lines + 1] = line
    end
  elseif line ~= "" and line:sub(1, 1) ~= "#" then
    local key, rest = line:match("^(%S+)%s*(.*)$")
    if key == "case" then
      c.name = rest
    elseif key == "kind" then
      c.kind = rest
    elseif key == "size" then
      local w, h = rest:match("(%d+) (%d+)")
      c.cols, c.rows = tonumber(w), tonumber(h)
    elseif key == "base" then
      c.base = tonumber(rest, 16)
    elseif key == "snap" then
      for f in rest:gmatch("%d+") do c.snaps[#c.snaps + 1] = tonumber(f) end
    elseif key == "lines" then
      in_lines = true
    else
      c[key] = tonumber(rest)
    end
  end
end
print(passed .. " passed, " .. failed .. " failed")
os.exit(failed == 0 and 0 or 1)
