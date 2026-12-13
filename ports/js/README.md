# JavaScript core

`bgcore.js`: the Starlight background core in plain JavaScript (ES2020, no
dependencies). It works as a CommonJS module (`require("./bgcore.js")`) and
as a plain `<script>`, where it sets the global `bgcore`. The top of the
file says what a host has to provide and how one frame goes.

Used by the VS Code extension in [examples/vscode](examples/vscode).

## Test

It must reproduce the frames in `../shared/golden/` exactly:

```bash
cd js && node test_golden.js ..
```

Without Node, VS Code's own works (macOS path shown):

```bash
cd js && ELECTRON_RUN_AS_NODE=1 "/Applications/Visual Studio Code.app/Contents/MacOS/Code" test_golden.js ..
```
