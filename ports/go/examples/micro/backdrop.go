// backdrop.go: the Starlight background for micro (https://github.com/micro-editor/micro).
//
// Copyright (c) 2026 Helsing. MIT license (see ports/LICENSE).
//
// WHAT THIS NEEDS TO WORK IN MICRO
//
//   - micro's source (tested on commit 6897560, November 2026) and Go 1.19
//     or newer (micro's own minimum). Tested with Go 1.27.4.
//   - This file in micro's internal/display/ folder, the Go core
//     ports/go/bgcore/bgcore.go copied to internal/bgcore/, and the seven
//     sky photos ports/shared/skies/starlight1.bin .. starlight7.bin copied
//     to internal/display/skies/ (they are built into the binary with
//     go:embed). apply.sh in this folder does all of that.
//   - One one-line hook in micro (micro.patch in this folder), in
//     internal/display/bufwindow.go, (*BufWindow).Display(), right after
//     w.displayBuffer():
//     w.displayBackdrop()
//   - A terminal with 24-bit colour. micro uses it when the terminal says
//     so (COLORTERM=truecolor); `set truecolor on` forces it.
//   - Nothing beyond Go's standard library and the tcell package micro
//     already uses.
//
// HOW TO TURN IT ON
//
// It is off until you pick a sky, inside micro (Ctrl-e opens the command
// bar) or in ~/.config/micro/settings.json:
//
//	set starlight 2              Starlight 2 (1..7; 0 turns it off)
//	set starlightspeed 3         twinkle and meteor speed, 1..10
//	set starlightintensity 10    nebula strength, 1..10
//	set starlightbg 1e1e2e       the background colour to blend the nebula
//	                             over, when the colour scheme uses the
//	                             terminal's own (see below)
//
// `set` saves the setting, so it stays on next time.
//
// HOW IT DRAWS
//
// micro redraws the whole screen on every event and tcell sends only the
// cells that changed. After a window's text is drawn, the hook looks at
// each row of the text area, finds the first and last cells micro put
// something in, keeps 3 plain cells either side (the line rule,
// bgcore.SolidSpan) and paints the sky into the blank cells outside. Rows
// past the end of the buffer are all sky. Because it reads what micro
// actually drew, tabs, wide characters, soft wrap and the sideways scroll
// come out right. It only paints a cell micro left blank on the colour
// scheme's plain background, so the cursor line, selections, search
// matches and the colour column keep their own look. A goroutine advances
// the sky 24 times a second and asks micro for a redraw when it moved. The
// sky spans the whole screen, so it runs on across split windows.
//
// With a colour scheme whose background is the terminal's own (micro's
// default scheme), only the stars are drawn, over the terminal's
// background, since there is no colour to blend the nebula over. Set
// starlightbg to your terminal's background colour to get the nebula too.
//
// KNOWN LIMITS
//
//   - Lines that wrap: the extra rows of a wrapped line count as their own
//     rows, so each gets the line rule on its own text.
//   - The cursor line (micro's `cursorline`, on by default) keeps its plain
//     colour all the way across; `set cursorline off` gives that row sky too.
//   - Terminal panes (`term`) are not painted.

package display

import (
	_ "embed"
	"math/rand"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/micro-editor/micro/v2/internal/bgcore"
	"github.com/micro-editor/micro/v2/internal/config"
	"github.com/micro-editor/micro/v2/internal/screen"
	"github.com/micro-editor/tcell/v2"
)

//go:embed skies/starlight1.bin
var sky1 []byte

//go:embed skies/starlight2.bin
var sky2 []byte

//go:embed skies/starlight3.bin
var sky3 []byte

//go:embed skies/starlight4.bin
var sky4 []byte

//go:embed skies/starlight5.bin
var sky5 []byte

//go:embed skies/starlight6.bin
var sky6 []byte

//go:embed skies/starlight7.bin
var sky7 []byte

// bd is the running sky, shared by the drawing code (micro's main loop)
// and the ticker goroutine.
var bd struct {
	mu               sync.Mutex
	n                int // the sky shown, 0 when off
	sky              *bgcore.Stars
	cells            []bgcore.Cell
	w, h             int
	base             uint32
	transparent      bool
	fresh            bool // cells match the sky as it is now
	speed, intensity int
}

func init() {
	// micro's own global options, so `set` and settings.json know them.
	// (config.RegisterGlobalOption cannot be used this early: micro has not
	// made its settings table yet.)
	config.DefaultGlobalOnlySettings["starlight"] = float64(0)
	config.DefaultGlobalOnlySettings["starlightspeed"] = float64(3)
	config.DefaultGlobalOnlySettings["starlightintensity"] = float64(10)
	config.DefaultGlobalOnlySettings["starlightbg"] = ""
	go func() {
		last := time.Now()
		for now := range time.Tick(time.Second / 24) {
			dt := now.Sub(last).Seconds()
			last = now
			bd.mu.Lock()
			moved := bd.sky != nil && bd.sky.Advance(dt, bd.speed)
			if moved {
				bd.fresh = false
			}
			bd.mu.Unlock()
			if moved {
				screen.Redraw()
			}
		}
	}()
}

func level(name string, def int) int {
	if v, ok := config.GetGlobalOption(name).(float64); ok && v >= 1 && v <= 10 {
		return int(v)
	}
	return def
}

func rgb(c uint32) tcell.Color {
	return tcell.NewRGBColor(int32(c>>16), int32(c>>8&0xff), int32(c&0xff))
}

// displayBackdrop paints the sky around this window's text. It runs in
// Display(), right after displayBuffer().
func (w *BufWindow) displayBackdrop() {
	n := 0
	if v, ok := config.GetGlobalOption("starlight").(float64); ok && v >= 1 && v <= 7 {
		n = int(v)
	}
	_, defBg, _ := config.DefStyle.Decompose()
	base, transparent := uint32(0), true
	if defBg != tcell.ColorDefault {
		r, g, b := defBg.RGB()
		base, transparent = uint32(r)<<16|uint32(g)<<8|uint32(b), false
	} else if v, err := strconv.ParseUint(strings.TrimPrefix(config.GetGlobalOption("starlightbg").(string), "#"), 16, 32); err == nil && v <= 0xffffff {
		base, transparent = uint32(v), false
	}

	bd.mu.Lock()
	defer bd.mu.Unlock()
	bd.speed, bd.intensity = level("starlightspeed", 3), level("starlightintensity", 10)
	if n != bd.n {
		bd.n, bd.sky, bd.w, bd.h = n, nil, 0, 0
		if n > 0 {
			photo := [...][]byte{sky1, sky2, sky3, sky4, sky5, sky6, sky7}[n-1]
			bd.sky = bgcore.NewStars(uint32(rand.Int31()), photo, bgcore.SkyFlagsFor(n))
		}
	}
	if bd.sky == nil || w.Buf == nil {
		return
	}
	sw, sh := screen.Screen.Size()
	if sw != bd.w || sh != bd.h {
		bd.w, bd.h, bd.fresh = sw, sh, false
		bd.sky.Resize(sw, sh)
	}
	if base != bd.base || transparent != bd.transparent {
		bd.base, bd.transparent, bd.fresh = base, transparent, false
	}
	if !bd.fresh {
		bd.cells = bd.sky.Paint(base, bd.intensity, transparent, bd.cells)
		bd.fresh = true
	}

	x0 := w.X + w.gutterOffset
	for y := w.Y; y < w.Y+w.bufHeight && y < sh; y++ {
		// What did micro draw on this row?
		first, end := -1, 0
		for x := 0; x < w.bufWidth; x++ {
			if r, _, _, _ := screen.Screen.GetContent(x0+x, y); r != ' ' && r != 0 {
				if first < 0 {
					first = x
				}
				end = x + 1
			}
		}
		from, to := 0, 0 // a blank row is all sky
		if first >= 0 {
			from, to = bgcore.SolidSpan(first, end)
		}
		for x := 0; x < w.bufWidth; x++ {
			sx := x0 + x
			if (x >= from && x < to) || sx >= sw {
				continue
			}
			r, _, st, _ := screen.Screen.GetContent(sx, y)
			if _, bg, _ := st.Decompose(); (r != ' ' && r != 0) || bg != defBg {
				continue
			}
			c := bd.cells[y*sw+sx]
			style := st.Foreground(rgb(c.Fg)).Reverse(false)
			if !transparent {
				style = style.Background(rgb(c.Bg))
			}
			screen.Screen.SetContent(sx, y, c.Ch, nil, style)
		}
	}
}
