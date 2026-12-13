# Starlight: the Go port

Standard library only. Package `bgcore` in `go/bgcore`; add it to your editor's `go.mod` with a `replace bgcore => /path/to/starlighteditor/ports/go/bgcore` line, or copy `bgcore.go` into your editor's tree.

**Tested:** `go test ./...` passes the golden frames with Go 1.27.4 on macOS (arm64). The core follows the spec line by line, including the `float64(a*b)` wrappers that keep Go from fusing multiply-adds; keep those when editing.

```go
photo, _ := os.ReadFile("shared/skies/starlight1.bin")
stars := bgcore.NewStars(seed, photo, bgcore.SkyFlagsFor(1))
var cells []bgcore.Cell
stars.Resize(cols, rows)
if stars.Advance(dt, speed) {
	cells = stars.Paint(themeBg, intensity, transparent, cells)
}
```

The comment at the top of the core says what your editor must provide and
how one frame goes; `../SPEC.md` has the exact rules; `../../SPEC.md` from `go/bgcore`.

## Test

`go test ./...` in `go/bgcore` runs the golden test.

## Examples

See `examples/`: each folder has a README that says how far that editor's
API lets the background go and whether the example was built and run.
