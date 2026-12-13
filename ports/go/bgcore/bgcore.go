// Package bgcore: the Starlight background (star field and still nebula) for text editors.
//
// Only the standard library. The core never draws: each frame it fills one
// Cell per screen position with what goes *behind* the editor's text, and
// the line rule (LineSpan, SolidSpan) says which cells the editor keeps for
// its own text on the theme background. Everything follows ../../SPEC.md.
//
// Go may fuse a*b+c into one fused multiply-add, which rounds differently
// from the spec (and the other ports). An explicit float64(...) conversion
// stops that, so every product that is then added to is written as
// float64(a*b). Keep that when editing.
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
//  3. A timer, about 24 times a second, that calls stars.Advance(dt, speed)
//     with dt = seconds since the last call, then stars.Paint, then asks the
//     editor to redraw. stars.Advance returns false when nothing moved.
//  4. For each visible row, the text of the buffer line shown there (or
//     nothing for rows past the end of the file), the tab width and the
//     horizontal scroll. LineSpan turns a line into the columns the
//     editor keeps for its text; everything else is background.
//  5. One sky photo, shared/skies/starlightN.bin (N = 1..7, 168 x 112 RGB,
//     SkyBytes = 56448 bytes), read into memory, and SkyFlagsFor(N).
//
// THE FRAME, in short
//
//	stars.Resize(screen_cols, screen_rows)   on start and on every resize
//	stars.Advance(dt, speed); stars.Paint(...)   fills cells[y * cols + x]
//	for each visible row y of each window:
//	    from, to = LineSpan(line, tab_width) minus horizontal scroll
//	    for each text column x outside [from, to):
//	        if the editor left that cell blank on the theme background:
//	            draw cells[screen_y * cols + screen_x]
//
// The cell grid covers the whole screen, so the sky runs on across split
// windows: index it by screen position, not window position. Only paint
// cells the editor left plain, so the cursor line, selections and
// diagnostics keep their own look. Speed and intensity are levels 1..10.
// Working examples for real editors are in examples/ (see its READMEs).
//
// Tested with Go 1.27.4 (macOS): `go test ./...` in this folder checks it
// against the golden frames.
package bgcore

import (
	"math"
	"unicode/utf8"
)

// Cell is one screen cell: a character and two 0xRRGGBB colours.
type Cell struct {
	Ch     rune
	Fg, Bg uint32
}

// Levels is the number of intensity and speed levels (1..10).
const Levels = 10

var strengthTable = [10]float64{0.05, 0.09, 0.14, 0.20, 0.27, 0.35, 0.45, 0.57, 0.75, 1.0}

// ================================================================ helpers

func levelIndex(level int) int {
	if level < 1 {
		return 0
	}
	if level > Levels {
		return Levels - 1
	}
	return level - 1
}

func clamp(v, lo, hi float64) float64 {
	if v < lo {
		return lo
	}
	if v > hi {
		return hi
	}
	return v
}

// round is the spec's round, only ever used on non-negative values.
func round(v float64) float64 { return math.Floor(v + 0.5) }

func lerp(a, b, t float64) float64 { return a + float64((b-a)*t) }

// Strength is intensity 1..10 as a blend strength 0.05..1.
func Strength(level int) float64 { return strengthTable[levelIndex(level)] }

// Mix blends two 0xRRGGBB colours; t is clamped to 0..1.
func Mix(a, b uint32, t float64) uint32 {
	t = clamp(t, 0, 1)
	var out uint32
	for shift := 16; shift >= 0; shift -= 8 {
		x := float64((a >> shift) & 0xff)
		y := float64((b >> shift) & 0xff)
		out |= uint32(round(x+float64((y-x)*t))) << shift
	}
	return out
}

// Hash01 is the one random source: a stateless hash of three integers to
// [0, 1), integer only. seed < 2^31, a < 2^40, b < 2^30.
func Hash01(seed, a, b uint64) float64 {
	const p = 67108859
	mix := func(h uint64) uint64 {
		h %= p
		h = (h*h + 11) % p
		h = (h*40503 + h/4093 + 7) % p
		return (h*h + 23) % p
	}
	return float64(mix(mix(mix(seed)+a)+b*977+1)) / p
}

// ================================================================ starlight

// Sky photo size: 168 x 112 RGB, row by row.
const (
	SkyW     = 168
	SkyH     = 112
	SkyBytes = SkyW * SkyH * 3
)

// SkyFlags (SPEC.md, "Sky flags").
type SkyFlags struct {
	Core      bool // Starlight 1: stars gather round the middle
	StarsOnly bool // Starlight 3: pure black sky, even scatter
	GreenOnly bool // Starlight 6: green star colours only
}

// SkyFlagsFor gives the flags for Starlight 1..7.
func SkyFlagsFor(n int) SkyFlags { return SkyFlags{Core: n == 1, StarsOnly: n == 3, GreenOnly: n == 6} }

var speedStars = [10]float64{0.10, 0.20, 0.35, 0.50, 0.70, 1.0, 1.3, 1.7, 2.2, 3.0}

// Typed variables, not constants: Go works out constant expressions such
// as tau*0.41 exactly, where the other ports round each step to a double.
var (
	tau      = 6.283185307179586
	lift     = 0.18
	giantMin = 0.20
)

const (
	lv        = 9
	trail     = 4
	bigGap    = 8
	starGap   = 2
	minGap    = 21.0
	firstAt   = 6.0
	flareFall = 3.0
)

var (
	sizeBelow   = [4]float64{0.05, 0.22, 0.50, 0.992}
	sizeBands   = [6][2]int{{7, 9}, {6, 8}, {4, 6}, {3, 5}, {2, 3}, {0, 2}}
	braille     = [8]rune{0x2801, 0x2802, 0x2804, 0x2840, 0x2808, 0x2810, 0x2820, 0x2880}
	sized       = [4]rune{'.', '·', '∙', '•'}
	giant       = [5]rune{'✧', '☆', '✦', '★', '✴'}
	trailGlyphs = [4]rune{'•', '∙', '·', '.'}
	greenKind   = [9]int{5, 7, 8, 3, 5, 8, 8, 7, 8}
	starColors  = [9][6]uint32{
		{0x4a0b1b, 0x6e1129, 0x931a38, 0xb8284a, 0xdd4a66, 0xf58a9c}, // red
		{0x6b4d0c, 0x9a7213, 0xc79a1c, 0xe6b930, 0xf7d25f, 0xfff0b3}, // gold
		{0x14214f, 0x1d3377, 0x2b4aa3, 0x3f66d0, 0x6b91ee, 0xa9c2ff}, // blue
		{0x4a4a55, 0x7b7b88, 0xa9a9b6, 0xd2d2dc, 0xeeeef5, 0xffffff}, // white
		{0x2e1058, 0x44198a, 0x5e2cb8, 0x7a4fd9, 0x9d7cf0, 0xc8b4ff}, // violet
		{0x123a1c, 0x1b5a2a, 0x2a8040, 0x45a85c, 0x71cc86, 0xaef0bd}, // green
		{0x0a4a66, 0x0c6e96, 0x1294c4, 0x2cb8ea, 0x6fd6ff, 0xbdeeff}, // cyan
		{0x16604f, 0x23917b, 0x3cc2a6, 0x62e6c6, 0x9bf7de, 0xd4fff2}, // teal
		{0x0b4647, 0x106d6f, 0x1a9a9a, 0x2ec4c0, 0x63e3dc, 0xb0f7f2}, // sea
	}
)

const head = '✦'

// ramp[kind][shade]: 9 shades per colour from its 6 stops.
var ramp = func() (r [9][lv]uint32) {
	for k := range r {
		for i := range r[k] {
			pos := float64(i) / (lv - 1) * 5
			j := int(math.Min(math.Floor(pos), 4))
			r[k][i] = Mix(starColors[k][j], starColors[k][j+1], pos-float64(j))
		}
	}
	return
}()

type star struct {
	x, y            int
	mag             float64
	size, kind, dot int
	rate, p1, p2    float64
}

type meteor struct {
	start, speed, s float64
	path            [][2]int
}

type trailCell struct {
	x, y int
	ch   rune
	v    float64
}

// Stars is a still nebula from a sky photo, twinkling stars, and
// shooting stars.
type Stars struct {
	seed             uint64
	photo            []byte
	flags            SkyFlags
	cols, rows       int
	rgb              [][3]float64
	stars            []star
	steps            []int
	flare            []float64
	meteors          []meteor
	trails           []trailCell
	spawned          uint64
	lastMeteor, time float64
}

// NewStars: photo is the sky file's bytes (shared/skies/starlightN.bin).
func NewStars(seed uint32, photo []byte, flags SkyFlags) *Stars {
	return &Stars{seed: uint64(seed & 0x7fffffff), photo: photo, flags: flags, lastMeteor: firstAt - minGap}
}

// Resize builds a new star field for the size.
func (s *Stars) Resize(cols, rows int) {
	s.cols, s.rows = cols, rows
	s.meteors, s.trails = nil, nil
	s.buildField()
}

// px is one photo channel; outside the photo counts as 0.
func (s *Stars) px(i, j, c int) float64 {
	at := (j*SkyW+i)*3 + c
	if at < 0 || at >= len(s.photo) {
		return 0
	}
	return float64(s.photo[at])
}

// photoAt: the photo covers the screen; a cell is 1 wide, 2 tall.
func (s *Stars) photoAt(x, y int) [3]float64 {
	winW, winH := float64(s.cols), 2*float64(s.rows)
	scale := math.Max(winW/SkyW, winH/SkyH)
	u := (float64(x)+0.5)/scale + (SkyW-winW/scale)/2
	v := (2*(float64(y)+0.5))/scale + (SkyH-winH/scale)/2
	u = clamp(u-0.5, 0, SkyW-1.001)
	v = clamp(v-0.5, 0, SkyH-1.001)
	iu, iv := int(math.Floor(u)), int(math.Floor(v))
	fu, fv := u-float64(iu), v-float64(iv)
	var rgb [3]float64
	for c := 0; c < 3; c++ {
		rgb[c] = lerp(lerp(s.px(iu, iv, c), s.px(iu+1, iv, c), fu), lerp(s.px(iu, iv+1, c), s.px(iu+1, iv+1, c), fu), fv)
	}
	return rgb
}

func lum(c [3]float64) float64 {
	return float64(0.2126*c[0]) + float64(0.7152*c[1]) + float64(0.0722*c[2])
}

// clouds: how much nebula a colour holds (the sum of the four clouds).
func clouds(rgb [3]float64) float64 {
	at := [4][2]float64{{10, 60}, {295, 55}, {232, 38}, {188, 32}}
	r, g, b := rgb[0], rgb[1], rgb[2]
	hi, lo := math.Max(math.Max(r, g), b), math.Min(math.Min(r, g), b)
	d := hi - lo
	var hue float64
	switch {
	case d <= 0:
		hue = 230
	case hi == r:
		m := math.Mod((g-b)/d, 6)
		if m < 0 {
			m += 6 // Euclidean mod 6
		}
		hue = 60 * m
	case hi == g:
		hue = 60 * ((b-r)/d + 2)
	default:
		hue = 60 * ((r-g)/d + 4)
	}
	var w [4]float64
	total := 0.0
	for j := range at {
		gap := math.Abs(hue - at[j][0])
		w[j] = math.Max(1-math.Min(gap, 360-gap)/at[j][1], 0)
		total += w[j]
	}
	strength := math.Pow(clamp(lum(rgb)/95, 0, 1), 0.6)
	if total <= 0 {
		return strength
	}
	sum := 0.0
	for j := range w {
		sum += float64(w[j] / total * strength)
	}
	return sum
}

// buildField: one pass over the cells, row by row.
func (s *Stars) buildField() {
	cols, rows, seed, f := s.cols, s.rows, s.seed, s.flags
	aspect := 2 * float64(rows) / math.Max(float64(cols), 1)
	s.rgb = make([][3]float64, 0, cols*rows)
	var stars []star
	for y := 0; y < rows; y++ {
		for x := 0; x < cols; x++ {
			idx := uint64(y*cols + x)
			px := (float64(x)+0.5)/float64(cols) - 0.5
			py := ((float64(y)+0.5)/float64(rows) - 0.5) * aspect
			dx := (px - 0.03) / 0.15
			dy := (py + 0.01) / math.Min(0.15, 0.40*aspect)
			dc := math.Sqrt(float64(dx*dx) + float64(dy*dy))
			rgb := s.photoAt(x, y)
			s.rgb = append(s.rgb, rgb)
			var hollow float64
			if f.Core {
				hollow = math.Exp(-float64(float64(dc*dc) * dc))
			} else {
				hollow = clamp((lum(rgb)-35)/90, 0, 1)
			}
			p := 0.20
			if !f.StarsOnly {
				p = 0.15 + float64(0.16*math.Min(clouds(rgb), 1)) + float64(0.14*hollow)
			}
			h := func(salt uint64) float64 { return Hash01(seed, idx, salt) }
			u1, u2, u3, u4 := h(1), h(2), h(3), h(4)
			if u1 >= p {
				continue
			}
			mag := clamp(math.Pow(u2, 2.3)+float64(float64(0.30*hollow)*u2), 0, 1)
			size := 0
			for size < 4 && !(mag < sizeBelow[size]) {
				size++
			}
			if size == 4 && h(18) > 0.30 {
				size = 3
			}
			dot := int(math.Floor(h(16)*8)) % 8
			if u3 < 0.09 && mag > 0.20 {
				size = 5
				big := (mag - giantMin) / (1 - giantMin)
				dot = int(math.Min(math.Floor(float64(big*3)+float64(h(17)*2)), 4))
			}
			// Star colour: white and blue gather in the glow, red outside.
			o := hollow
			w := [9]float64{
				float64(0.24*(1-o)) + float64(0.04*o), 0.07, 0.14 + float64(0.60*o), 0.06 + float64(0.18*o), 0.15,
				float64(0.07*(1-o)) + float64(0.02*o), 0.08 + float64(0.08*o), 0.07 + float64(0.08*o), 0.07 + float64(0.08*o),
			}
			total, acc, kind := 0.0, 0.0, 3
			for _, wk := range w {
				total += wk
			}
			for k, wk := range w {
				acc += wk / total
				if u4 <= acc {
					kind = k
					break
				}
			}
			if f.GreenOnly {
				kind = greenKind[kind]
			}
			lo, hi := sizeBands[size][0], sizeBands[size][1]
			band := lo + int(math.Floor(h(10)*float64(hi-lo+1)))
			if band > hi {
				band = hi
			}
			stars = append(stars, star{
				x: x, y: y, mag: mag, size: size, kind: kind, dot: dot,
				rate: float64(lerp(0.12, 1.07, math.Pow(float64(band)/9, 1.15)) * lerp(0.7, 1.3, h(11))),
				p1:   h(12) * tau,
				p2:   h(13) * tau,
			})
		}
	}
	// Spread big stars: no two within bigGap columns on a row. Stars are in
	// row order, so only the last kept big star of the row counts.
	if !f.Core {
		row, last := -1, 0
		for i := range stars {
			st := &stars[i]
			if st.size < 4 {
				continue
			}
			if st.y == row && st.x-last < bigGap {
				st.size = 1
				st.mag = math.Min(st.mag, sizeBelow[1])
			} else {
				row, last = st.y, st.x
			}
		}
	}
	// Space out: on the plain black sky no star sits right next to a kept one.
	if f.StarsOnly {
		kept := stars[:0]
		for _, st := range stars {
			if n := len(kept); n == 0 || kept[n-1].y != st.y || st.x-kept[n-1].x >= starGap {
				kept = append(kept, st)
			}
		}
		stars = kept
	}
	s.stars = stars
	s.steps = make([]int, len(stars))
	s.flare = make([]float64, len(stars))
}

func starLevel(st *star, t, flare float64) float64 {
	a := math.Sin(float64(float64(tau*st.rate)*t) + st.p1)
	b := math.Sin(float64(float64(float64(tau*0.41)*st.rate)*t) + st.p2)
	tw := clamp((0.5+float64(float64(0.5*a)*b))*1.25, 0, 1)
	flicker := float64(float64(float64((tw-0.5)*2)*0.38) * (0.30 + float64(0.70*math.Sqrt(st.mag))))
	return clamp(float64(st.mag*0.62)+0.12+flicker+float64(0.55*flare), 0, 1)
}

// path: one cell per row, `across` columns sideways, until it leaves.
func (s *Stars) path(x0, y0, across int, right bool) [][2]int {
	var p [][2]int
	for i, y := 0, y0; y < s.rows; i, y = i+1, y+1 {
		x := x0 - i*across
		if right {
			x = x0 + i*across
		}
		if x < 0 || x >= s.cols {
			break
		}
		p = append(p, [2]int{x, y})
	}
	return p
}

// plan meteor n; false if it would be shorter than 3 cells.
func (s *Stars) plan(n uint64, right bool) (meteor, bool) {
	cols, rows, seed := s.cols, s.rows, s.seed
	if cols < 4 || rows < 3 {
		return meteor{}, false
	}
	span := 6 - 2 + 1
	across := 2 + int(math.Floor(Hash01(seed, n, 5)*float64(span)))%span
	x0 := int(math.Floor(Hash01(seed, n, 2)*float64(cols))) % cols
	third := rows / 3
	if third < 1 {
		third = 1
	}
	y0 := int(math.Floor(Hash01(seed, n, 6) * float64(third)))
	p := s.path(x0, y0, across, right)
	if len(p) < 3 {
		// Too near the edge it heads for: start from the other side.
		off := int(math.Floor(float64(Hash01(seed, n, 3)*float64(cols)) * 0.4))
		if right {
			p = s.path(off, y0, across, right)
		} else {
			p = s.path(cols-1-off, y0, across, right)
		}
	}
	if len(p) < 3 {
		return meteor{}, false
	}
	return meteor{speed: lerp(5.5, 7.0, Hash01(seed, n, 4)), path: p}, true
}

func (s *Stars) startShower(t float64) {
	seed, wave := s.seed, s.spawned
	count := 2
	if Hash01(seed, wave, 900) < 0.35 {
		count = 3
	}
	firstRight := Hash01(seed, wave, 901) < 0.5
	start := t
	for k := 0; k < count; k++ {
		n := s.spawned
		s.spawned++
		right := firstRight
		if !(k == 0 || Hash01(seed, n, 902) < 0.5) {
			right = !firstRight
		}
		if m, ok := s.plan(n, right); ok {
			m.start = start
			s.meteors = append(s.meteors, m)
		}
		start += lerp(0.15, 1.1, Hash01(seed, n, 903))
	}
}

func (s *Stars) moveMeteors(dt float64) {
	t := s.time
	s.trails = s.trails[:0]
	for i := range s.meteors {
		if t >= s.meteors[i].start {
			s.meteors[i].s += float64(s.meteors[i].speed * dt)
		}
	}
	kept := s.meteors[:0]
	for _, m := range s.meteors {
		if int(math.Floor(m.s)) < len(m.path)+trail {
			kept = append(kept, m)
		}
	}
	s.meteors = kept
	if len(s.meteors) == 0 && t-s.lastMeteor >= minGap {
		s.lastMeteor = t
		s.startShower(t)
	}
	for i := range s.flare {
		s.flare[i] = math.Max(s.flare[i]-float64(flareFall*dt), 0)
	}
	for _, m := range s.meteors {
		if t < m.start {
			continue
		}
		step := int(math.Floor(m.s))
		for back := 0; back <= trail; back++ {
			at := step - back
			if at < 0 || at >= len(m.path) {
				continue
			}
			if back == 0 {
				s.trails = append(s.trails, trailCell{m.path[at][0], m.path[at][1], head, 1})
			} else {
				s.trails = append(s.trails, trailCell{m.path[at][0], m.path[at][1], trailGlyphs[back-1], 1 - float64(back)/(trail+1)})
			}
		}
		if step >= 0 && step < len(m.path) {
			hx, hy := m.path[step][0], m.path[step][1]
			// Stars the head passes flare up.
			for j := range s.stars {
				if dx := s.stars[j].x - hx; s.stars[j].y == hy && dx >= -1 && dx <= 1 {
					s.flare[j] = 1
				}
			}
		}
	}
}

// Advance moves time on by dt wall seconds. True when anything moved.
func (s *Stars) Advance(dt float64, speedLevel int) bool {
	dt = math.Min(dt, 0.25) * speedStars[levelIndex(speedLevel)]
	s.time += dt
	changed := len(s.trails) > 0
	s.moveMeteors(dt)
	changed = changed || len(s.trails) > 0
	for i := range s.stars {
		level := starLevel(&s.stars[i], s.time, s.flare[i])
		want := int(clamp(round(float64((lift+float64((1-lift)*level))*(lv-1))), 1, lv-1))
		have := s.steps[i]
		diff := want - have
		if diff < 0 {
			diff = -diff
		}
		// Sticky: move only on a clear change, or to the very top.
		if (want == 0 || want == lv-1 || diff >= 2) && want != have {
			s.steps[i] = want
			changed = true
		}
	}
	return changed
}

func glyphOf(st *star) rune {
	switch st.size {
	case 0:
		return braille[st.dot%8]
	case 5:
		return giant[st.dot%5]
	}
	return sized[st.size-1]
}

func rgb8(c [3]float64) uint32 {
	var out uint32
	for _, v := range c {
		out = out<<8 | uint32(clamp(round(v), 0, 255))
	}
	return out
}

// Paint fills out (cols*rows, row by row). transparent: the terminal's own
// background is in use, so only glyphs are painted (no nebula wash).
func (s *Stars) Paint(base uint32, intensityLevel int, transparent bool, out []Cell) []Cell {
	sv := Strength(intensityLevel)
	wash := sv
	if transparent || s.flags.StarsOnly {
		wash = 0
	}
	bright := math.Min(sv*1.6, 1)
	black := s.flags.StarsOnly && !transparent
	// The still nebula.
	out = out[:0]
	for _, rgb := range s.rgb {
		bg := uint32(0)
		if !black {
			bg = Mix(base, rgb8(rgb), wash)
		}
		out = append(out, Cell{' ', bg, bg})
	}
	for i := range s.stars {
		st := &s.stars[i]
		if s.steps[i] == 0 {
			continue
		}
		c := &out[st.y*s.cols+st.x]
		c.Ch = glyphOf(st)
		c.Fg = Mix(c.Bg, ramp[st.kind][s.steps[i]], bright)
	}
	// Shooting stars: white-hot head, cooling trail.
	trailA, trailB := ramp[6][6], starColors[3][5]
	for _, tr := range s.trails {
		c := &out[tr.y*s.cols+tr.x]
		hot := Mix(trailA, trailB, math.Min(tr.v*1.25, 1))
		c.Ch = tr.ch
		c.Fg = Mix(c.Bg, hot, math.Min((0.25+float64(tr.v*1.1))*math.Max(bright, 0.6), 1))
	}
	return out
}

// ================================================================ line rule

// SolidSpan is the solid (theme background) span of a line in display
// columns, from the column of its first visible character and the column
// just after its last. The background shows outside [from, to).
func SolidSpan(first, end int) (from, to int) {
	from = first - 3
	if from < 0 {
		from = 0
	}
	return from, end + 3
}

var wide = [][2]rune{
	{0x1100, 0x115F}, {0x2E80, 0x303E}, {0x3041, 0x33FF}, {0x3400, 0x4DBF}, {0x4E00, 0x9FFF},
	{0xA000, 0xA4CF}, {0xAC00, 0xD7A3}, {0xF900, 0xFAFF}, {0xFE30, 0xFE4F}, {0xFF00, 0xFF60},
	{0xFFE0, 0xFFE6}, {0x1F300, 0x1F64F}, {0x1F900, 0x1F9FF}, {0x20000, 0x3FFFD},
}

// CharWidth is the display width of one rune under the spec's simple rule.
func CharWidth(c rune) int {
	for _, r := range wide {
		if c >= r[0] && c <= r[1] {
			return 2
		}
	}
	return 1
}

// LineSpan measures a line (tabs to multiples of tabWidth) and gives its
// solid span. A blank line gives (0, 0): all background. A byte that is not
// valid UTF-8 counts as one character.
func LineSpan(line string, tabWidth int) (from, to int) {
	if tabWidth < 1 {
		tabWidth = 1
	}
	col, first, end := 0, -1, 0
	for i := 0; i < len(line); {
		c, size := utf8.DecodeRuneInString(line[i:])
		if c == utf8.RuneError && size == 1 {
			c = rune(line[i])
		}
		i += size
		w := CharWidth(c)
		if c == '\t' {
			w = tabWidth - col%tabWidth
		}
		if c != ' ' && c != '\t' {
			if first < 0 {
				first = col
			}
			end = col + w
		}
		col += w
	}
	if first < 0 {
		return 0, 0
	}
	return SolidSpan(first, end)
}
