// backdrop.go: the Starlight background for Orbiton (https://github.com/xyproto/orbiton).
//
// Copyright (c) 2026 Helsing. MIT license (see ports/LICENSE).
//
// WHAT THIS NEEDS TO WORK IN ORBITON
//
//   - Orbiton's v2 source (tested on commit 7f656ae, December 2026) and Go
//     1.26 or newer, the version Orbiton itself asks for. Tested with Go
//     1.27.4 on macOS.
//   - This file in Orbiton's v2/ folder (package main), the Go core
//     ports/go/bgcore/bgcore.go copied to v2/bgcore/, and the seven sky
//     photos ports/shared/skies/starlight1.bin .. starlight7.bin copied to
//     v2/skies/ (they are built into the binary with go:embed). apply.sh
//     in this folder does all of that.
//   - Two one-line hooks in Orbiton (orbiton.patch in this folder):
//     highlight.go, at the end of (*Editor).WriteLines:
//     e.paintBackdrop(c, cy, numLinesToDraw)
//     keyloop.go, right after e.InitialRedraw(c, status):
//     e.startBackdrop(c, status)
//   - A terminal with 24-bit colour (COLORTERM=truecolor). Without it vt
//     squeezes the nebula into 256 colours.
//   - Nothing beyond Go's standard library and the vt package Orbiton
//     already uses.
//
// HOW TO TURN IT ON
//
// It is off unless ORBITON_STARLIGHT is set:
//
//	ORBITON_STARLIGHT=2 o main.go          Starlight 2 (1..7)
//	ORBITON_STARLIGHT_SPEED=3              twinkle and meteor speed, 1..10
//	ORBITON_STARLIGHT_INTENSITY=10         nebula strength, 1..10
//	ORBITON_STARLIGHT_BG=1e1e2e            the background colour to blend the
//	                                       nebula over, when the theme uses the
//	                                       terminal's own (see below)
//
// HOW IT DRAWS
//
// Orbiton draws every visible row in full, text and trailing blanks, in
// (*Editor).WriteLines. The hook runs right after that and, per row, finds
// the first and last cells Orbiton put something in, keeps 3 plain cells
// either side (the line rule, bgcore.SolidSpan) and paints the sky into the
// blank cells outside. Rows past the end of the file are all sky. Because
// it reads what Orbiton actually drew, tabs, wide characters and the
// horizontal scroll come out right without knowing how Orbiton lays them
// out. A goroutine ticks 24 times a second: when the sky moved, it redraws
// the lines (under Orbiton's own redrawMutex), puts the status message
// back and puts the cursor back.
//
// With a theme whose background is the terminal's own (most Orbiton
// themes), only the stars are drawn, over the terminal's background, since
// there is no colour to blend the nebula over. Set ORBITON_STARLIGHT_BG to
// your terminal's background colour to get the nebula too. With a theme
// background that has a colour, the nebula is blended over it.
//
// KNOWN LIMITS
//
//   - Book mode, the debugger, block editing and menus pause the sky.
//   - Text Orbiton paints with a background but no character (the current
//     line highlight in some themes, multi-cursor blocks) can be painted
//     over if it lies more than 3 cells from the text.
//   - The function name Orbiton shows at the top right goes away on the
//     next sky frame.
//   - Redrawing the lines 24 times a second re-runs Orbiton's syntax
//     highlighting: see the README for the CPU this costs.

package main

import (
	_ "embed"
	"math/rand"
	"os"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/xyproto/orbiton/v2/bgcore"
	"github.com/xyproto/vt"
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

// backdrop is the running sky; nil when Starlight is off.
type backdrop struct {
	mu               sync.Mutex // the ticker and the key loop both use sky
	sky              *bgcore.Stars
	cells            []bgcore.Cell
	w, h             int
	last             time.Time
	speed, intensity int
	bgOverride       uint32 // ORBITON_STARLIGHT_BG, when set
	hasBgOverride    bool
}

var bd = newBackdrop()

func envLevel(name string, def int) int {
	if n, err := strconv.Atoi(os.Getenv(name)); err == nil && n >= 1 && n <= 10 {
		return n
	}
	return def
}

func newBackdrop() *backdrop {
	n, err := strconv.Atoi(os.Getenv("ORBITON_STARLIGHT"))
	if err != nil || n < 1 || n > 7 {
		return nil
	}
	photo := [...][]byte{sky1, sky2, sky3, sky4, sky5, sky6, sky7}[n-1]
	b := &backdrop{
		sky:       bgcore.NewStars(uint32(rand.Int31()), photo, bgcore.SkyFlagsFor(n)),
		speed:     envLevel("ORBITON_STARLIGHT_SPEED", 3),
		intensity: envLevel("ORBITON_STARLIGHT_INTENSITY", 10),
	}
	if v, err := strconv.ParseUint(strings.TrimPrefix(os.Getenv("ORBITON_STARLIGHT_BG"), "#"), 16, 32); err == nil && v <= 0xffffff {
		b.bgOverride, b.hasBgOverride = uint32(v), true
	}
	return b
}

// themeRGB gives a theme colour as 0xRRGGBB; false for the terminal's own
// default colour, which has no known value.
func themeRGB(ac vt.AttributeColor) (uint32, bool) {
	v := uint32(ac)
	if v >= 40 && v <= 47 || v >= 100 && v <= 107 {
		ac = vt.AttributeColor(v - 10) // a background code: use its foreground twin
	}
	r, g, b, ok := vt.ToRGB(ac)
	return uint32(r)<<16 | uint32(g)<<8 | uint32(b), ok
}

func split(c uint32) (uint8, uint8, uint8) { return uint8(c >> 16), uint8(c >> 8), uint8(c) }

// paintBackdrop runs at the end of WriteLines: rows cy .. cy+rows-1 hold
// freshly drawn lines.
func (e *Editor) paintBackdrop(c *vt.Canvas, cy uint, rows int) {
	if bd == nil || e.InBookMode() || e.debugMode {
		return
	}
	bd.mu.Lock()
	defer bd.mu.Unlock()
	w, h := int(c.Width()), int(c.Height())
	if w != bd.w || h != bd.h {
		bd.w, bd.h = w, h
		bd.sky.Resize(w, h)
	}
	base, solid := themeRGB(e.Background)
	if !solid && bd.hasBgOverride {
		base, solid = bd.bgOverride, true
	}
	bd.cells = bd.sky.Paint(base, bd.intensity, !solid, bd.cells)
	bg := e.Background.Background()

	for y := cy; y < cy+uint(rows) && int(y) < h; y++ {
		// What did Orbiton draw on this row?
		first, end := -1, 0
		for x := 0; x < w; x++ {
			if r, err := c.At(uint(x), y); err == nil && r != ' ' && r != 0 {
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
		for x := 0; x < w; x++ {
			if x >= from && x < to {
				continue
			}
			if r, err := c.At(uint(x), y); err != nil || (r != ' ' && r != 0) {
				continue
			}
			cell := bd.cells[int(y)*w+x]
			fr, fg, fb := split(cell.Fg)
			cbg := bg
			if solid {
				br, bgg, bb := split(cell.Bg)
				cbg = vt.TrueBackground(br, bgg, bb)
			}
			c.WriteRune(uint(x), y, vt.TrueColor(fr, fg, fb), cbg, cell.Ch)
		}
	}
}

// startBackdrop starts the 24 frames a second ticker. Call it once, after
// the first redraw.
func (e *Editor) startBackdrop(c *vt.Canvas, status *StatusBar) {
	if bd == nil {
		return
	}
	go func() {
		tick := time.NewTicker(time.Second / 24)
		defer tick.Stop()
		for range tick.C {
			now := time.Now()
			dt := 0.0
			if !bd.last.IsZero() {
				dt = now.Sub(bd.last).Seconds()
			}
			bd.last = now
			if notRegularEditingRightNow.Load() || e.InBookMode() || e.debugMode || e.blockMode {
				continue
			}
			bd.mu.Lock()
			moved := bd.sky.Advance(dt, bd.speed)
			bd.mu.Unlock()
			if !moved {
				continue
			}
			redrawMutex.Lock()
			{
				e.updateCanvasLines(c, false)
				if status.Message() != "" {
					status.Draw(c, e.pos.OffsetY())
				}
				c.HideCursorAndDraw()
				e.EnableAndPlaceCursor(c)
			}
			redrawMutex.Unlock()
		}
	}()
}
