package bgcore

// Golden-frame test: runs ../../shared/cases.txt and compares every dump
// with ../../shared/golden/ byte for byte (format: SPEC.md, section 7).

import (
	"fmt"
	"os"
	"strconv"
	"strings"
	"testing"
)

type goldenCase struct {
	name, kind                             string
	cols, rows, intensity, speed, sky, tab int
	seed                                   uint32
	base                                   uint32
	transparent                            bool
	snaps                                  []int
	lines                                  []string
}

func shared(rest string) string { return "../../shared/" + rest }

func dumpFrame(b *strings.Builder, c *goldenCase, cells []Cell, frame int) {
	fmt.Fprintf(b, "frame %d\n", frame)
	for y := 0; y < c.rows; y++ {
		from, to := 0, 0
		if y < len(c.lines) {
			from, to = LineSpan(c.lines[y], c.tab)
		}
		row := make([]string, c.cols)
		for x := 0; x < c.cols; x++ {
			cell := cells[y*c.cols+x]
			if x >= from && x < to {
				row[x] = "T"
			} else {
				row[x] = fmt.Sprintf("%04X/%06x/%06x", cell.Ch, cell.Fg, cell.Bg)
			}
		}
		b.WriteString(strings.Join(row, " ") + "\n")
	}
}

func runCase(t *testing.T, c *goldenCase) string {
	var b strings.Builder
	fmt.Fprintf(&b, "case %s\n", c.name)
	var cells []Cell
	last := c.snaps[len(c.snaps)-1]
	snap := 0
	photo, err := os.ReadFile(shared(fmt.Sprintf("skies/starlight%d.bin", c.sky)))
	if err != nil || len(photo) != SkyBytes {
		t.Fatalf("sky %d: %v", c.sky, err)
	}
	s := NewStars(c.seed, photo, SkyFlagsFor(c.sky))
	s.Resize(c.cols, c.rows)
	for f := 1; f <= last; f++ {
		s.Advance(1.0/24.0, c.speed)
		if f == c.snaps[snap] {
			cells = s.Paint(c.base, c.intensity, c.transparent, cells)
			dumpFrame(&b, c, cells, f)
			snap++
		}
	}
	return b.String()
}

func golden(t *testing.T, name string) string {
	data, err := os.ReadFile(shared("golden/" + name + ".txt"))
	if err != nil {
		t.Fatal(err)
	}
	return string(data)
}

func TestHash01Vectors(t *testing.T) {
	v := [][3]uint64{
		{0, 0, 0}, {1, 0, 0}, {7, 1, 1}, {7, 2, 1}, {42, 1000, 16}, {2147483647, 123456789, 903},
		{5, 0, 7}, {5, 1, 7}, {5, 2, 7}, {99, 1099511627775, 1073741823},
	}
	var b strings.Builder
	for _, x := range v {
		// C's %.17g, trailing zeros cut (every vector here is in [0.1, 1), where
		// 17 significant digits are 17 decimals).
		s := strconv.FormatFloat(Hash01(x[0], x[1], x[2]), 'f', 17, 64)
		s = strings.TrimRight(strings.TrimRight(s, "0"), ".")
		if s == "" {
			s = "0"
		}
		fmt.Fprintf(&b, "hash01(%d, %d, %d) = %s\n", x[0], x[1], x[2], s)
	}
	if got, want := b.String(), golden(t, "hash01"); got != want {
		t.Errorf("hash01 vectors differ:\n%s\nwant:\n%s", got, want)
	}
}

func TestGoldenFrames(t *testing.T) {
	data, err := os.ReadFile(shared("cases.txt"))
	if err != nil {
		t.Fatal(err)
	}
	c := &goldenCase{}
	inLines, ran := false, 0
	for _, line := range strings.Split(strings.TrimSuffix(string(data), "\n"), "\n") {
		if inLines {
			if line == "end" {
				inLines = false
				ran++
				if runCase(t, c) != golden(t, c.name) {
					t.Errorf("case %s differs from its golden frames", c.name)
				}
				c = &goldenCase{}
			} else {
				c.lines = append(c.lines, line)
			}
			continue
		}
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		key, rest, _ := strings.Cut(line, " ")
		num := func() int { n, _ := strconv.Atoi(rest); return n }
		hex := func(s string) uint32 { n, _ := strconv.ParseUint(s, 16, 32); return uint32(n) }
		switch key {
		case "case":
			c.name = rest
		case "kind":
			c.kind = rest
		case "size":
			fmt.Sscanf(rest, "%d %d", &c.cols, &c.rows)
		case "seed":
			c.seed = uint32(num())
		case "intensity":
			c.intensity = num()
		case "speed":
			c.speed = num()
		case "sky":
			c.sky = num()
		case "transparent":
			c.transparent = rest == "1"
		case "tab":
			c.tab = num()
		case "base":
			c.base = hex(rest)
		case "snap":
			for _, f := range strings.Fields(rest) {
				n, _ := strconv.Atoi(f)
				c.snaps = append(c.snaps, n)
			}
		case "lines":
			inLines = true
		default:
			t.Fatalf("cases.txt: cannot read %q", line)
		}
	}
	if ran < 7 {
		t.Fatalf("only %d cases ran", ran)
	}
}
