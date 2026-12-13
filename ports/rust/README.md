# Starlight: the Rust port

A crate with no dependencies (`std` only). Add it as a path dependency, or copy `src/lib.rs` into your editor as a module.

```rust
let photo = std::fs::read("shared/skies/starlight1.bin")?;
let mut stars = bgcore::Stars::new(seed, photo, bgcore::sky_flags(1));
let mut cells = Vec::new();
stars.resize(cols, rows);
if stars.advance(dt, speed) {
    stars.paint(theme_bg, intensity, transparent, &mut cells);
}
```

The comment at the top of the core says what your editor must provide and
how one frame goes; `../SPEC.md` has the exact rules.

## Test

`cargo test` runs the golden test.

## Examples

See `examples/`: each folder has a README that says how far that editor's
API lets the background go and whether the example was built and run.
