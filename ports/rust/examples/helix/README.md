# Helix: the Starlight background

**Status: tested.** Built against Helix `ffcec2e` (master, 2026-11-30) and
checked in a real terminal: the sky draws around the text, on
blank lines and on the rows past the end of the file.

## What Helix's API allows

Helix has no plugin system in its released versions (the Steel plugin work
is not merged), and no layer behind the text. So this is a **source patch**:
a small module that paints the background into Helix's frame buffer right
after each view's text is drawn. Helix diffs each frame against the last one
and sends only the cells that changed, so painting every frame is cheap.

It only touches cells that Helix left as a plain space on `ui.background`.
The cursor line or column (if you turn them on), selections, rulers, inline
diagnostics and visible-whitespace glyphs keep their own look.

## Install

Step by step, with the tools to install on each system: see
[INSTALL.md](../../../INSTALL.md#helix). In short, from a Helix checkout:

```bash
sh /path/to/starlighteditor/ports/rust/examples/helix/apply.sh /path/to/helix
```

```bash
cd /path/to/helix && cargo install --path helix-term --locked
```

`apply.sh` copies `backdrop.rs` into `helix-term/src/ui/`, applies
`helix.patch`, points the `bgcore` dependency at this ports folder's
`rust/` crate wherever it is, and adds that crate to `Cargo.lock`.

The patch adds `mod backdrop;` to `ui/mod.rs`, a `bgcore` path dependency
to `helix-term/Cargo.toml`, a `RefCell<Backdrop>` field to `EditorView`, and
one call after `render_document(...)` in `EditorView::render_view`. If it
no longer applies, those four edits are all there is.

The `bgcore` crate has no dependencies, so this adds nothing to Helix's
dependency tree.

## Use

It is off unless `STARLIGHT` is set, so a patched Helix behaves exactly
like stock Helix by default.

```bash
STARLIGHT=3 STARLIGHT_SKIES=~/Developer/starlighteditor/ports/shared/skies hx file.c
```

| Variable | Values |
| --- | --- |
| `STARLIGHT` | `1` … `7`: which sky |
| `STARLIGHT_SKIES` | folder with `starlight1.bin` … `starlight7.bin` |
| `STARLIGHT_INTENSITY` | 1–10, default 10 |
| `STARLIGHT_SPEED` | 1–10, default 3 |

A thread asks Helix for a redraw 24 times a second while it is on.

## Limits

- Needs a truecolor terminal. With a theme that sets no `ui.background`,
  only the stars are drawn (no nebula wash).
- Settings come from the environment, not `config.toml`: adding a config
  section means touching `helix-view`'s `Config`, which a patch this small
  avoids. There is no command to switch it at runtime.
- Soft-wrapped lines: rows are matched one per document line, so with
  `soft-wrap` on, rows below a wrapped line are off by the wrap count.
- Inlay hints and other virtual text are measured as if absent (the line
  rule uses the document's own text).
