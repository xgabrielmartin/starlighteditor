// uninstall.js: run by VS Code (the "vscode:uninstall" script in
// package.json) once the extension has been uninstalled and VS Code has
// restarted. It takes the Starlight background out of VS Code's window
// page, as the "Starlight: Remove from VS Code" command does, so
// uninstalling from the Extensions view leaves VS Code as it was.
//
// Copyright (c) 2026 Helsing. MIT license (see LICENSE).
//
// It runs in plain Node, without the VS Code API, so it finds VS Code's app
// folder from the program running it: on macOS the .app bundle's
// Contents/Resources/app, elsewhere resources/app next to the program.

"use strict";
const path = require("path");
const page = require("./page.js");

function appRoot() {
  const exe = process.execPath;
  const i = exe.indexOf(".app/Contents/");
  if (i >= 0) return path.join(exe.slice(0, i + 4), "Contents", "Resources", "app");
  return path.join(path.dirname(exe), "resources", "app");
}

try {
  page.remove(appRoot());
} catch (err) {
  console.error(`Starlight: could not clean up VS Code's window page: ${err.message}`);
}
