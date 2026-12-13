# Starlight: the Lua port

Pure Lua 5.1: no bit operations, no `utf8` library, no C modules, so it runs on Lua 5.1-5.4, LuaJIT (Neovim) and gopher-lua (micro) alike. One file: `bgcore.lua`.

```lua
local bg = require("bgcore")
local f = io.open("shared/skies/starlight1.bin", "rb")
local stars = bg.Stars.new(seed, f:read("*a"), bg.sky_flags(1)); f:close()
local frame = bg.new_frame()
stars:resize(cols, rows)
if stars:advance(dt, speed) then stars:paint(theme_bg, intensity, transparent, frame) end
-- frame.ch[i], frame.fg[i], frame.bg[i] with i = y * cols + x + 1
```

The comment at the top of the core says what your editor must provide and
how one frame goes; `../SPEC.md` has the exact rules.

## Test

`lua test_golden.lua ..` (or `luajit`, or `nvim --headless --clean -l test_golden.lua ..`).

## Examples

See `examples/`: each folder has a README that says how far that editor's
API lets the background go and whether the example was built and run.
