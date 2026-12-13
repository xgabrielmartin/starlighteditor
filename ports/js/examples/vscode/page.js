// page.js: adds the Starlight background to VS Code's window page, and takes
// it out again. Used by extension.js (the commands) and uninstall.js (run by
// VS Code after the extension is uninstalled). Plain Node, no VS Code API.
//
// Copyright (c) 2026 Helsing. MIT license (see LICENSE).
//
// The window page is out/vs/code/electron-browser/workbench/workbench.html
// inside VS Code's app folder (appRoot). install() copies backdrop.js, the
// core (bgcore.js) and the sky photos next to it, as starlight-background.js,
// starlight-bgcore.js and starlight-skies/, and adds two <script> tags for
// them, keeping the page as it shipped in workbench.html.starlight-orig.
// remove() takes all of that out again and, when nothing else was added to
// the page, puts the original back byte for byte.

"use strict";
const fs = require("fs");
const path = require("path");

const TAG_START = "<!-- starlight-background -->";
const TAG_END = "<!-- /starlight-background -->";
const BLOCK =
  `${TAG_START}<script src="./starlight-bgcore.js"></script>` +
  `<script src="./starlight-background.js"></script>${TAG_END}`;
const BACKUP = "workbench.html.starlight-orig";
const FILES = ["starlight-bgcore.js", "starlight-background.js", "starlight-settings.json"];
const DIRS = ["starlight-skies"];

// The folder and file of the window page, in this version of VS Code.
function find(appRoot) {
  for (const host of ["electron-browser", "electron-sandbox"]) {
    for (const name of ["workbench.html", "workbench.esm.html"]) {
      const dir = path.join(appRoot, "out", "vs", "code", host, "workbench");
      if (fs.existsSync(path.join(dir, name))) return { dir, page: path.join(dir, name) };
    }
  }
  return null;
}

function isInstalled(appRoot) {
  const where = find(appRoot);
  return !!where && fs.readFileSync(where.page, "utf8").includes(TAG_START);
}

// own: the extension's folder, which holds backdrop.js, bgcore.js, skies/.
function install(appRoot, own) {
  const where = find(appRoot);
  if (!where) throw new Error("could not find VS Code's window page (workbench.html)");
  let html = fs.readFileSync(where.page, "utf8");
  const backup = path.join(where.dir, BACKUP);
  // Keep the page as it shipped (only one <script>: VS Code's own).
  if (!fs.existsSync(backup) && (html.match(/<script/g) || []).length === 1) fs.writeFileSync(backup, html);
  fs.copyFileSync(path.join(own, "bgcore.js"), path.join(where.dir, "starlight-bgcore.js"));
  fs.copyFileSync(path.join(own, "backdrop.js"), path.join(where.dir, "starlight-background.js"));
  fs.mkdirSync(path.join(where.dir, "starlight-skies"), { recursive: true });
  for (let n = 1; n <= 7; n++) {
    fs.copyFileSync(path.join(own, "skies", `starlight${n}.bin`),
      path.join(where.dir, "starlight-skies", `starlight${n}.bin`));
  }
  if (!html.includes(TAG_START)) {
    html = html.replace(/<\/html>\s*$/, `${BLOCK}\n</html>\n`);
    if (!html.includes(TAG_START)) throw new Error("workbench.html has an unexpected shape");
    fs.writeFileSync(where.page, html);
  }
}

function remove(appRoot) {
  const where = find(appRoot);
  if (!where) return;
  let html = fs.readFileSync(where.page, "utf8");
  const a = html.indexOf(TAG_START), b = html.indexOf(TAG_END);
  if (a >= 0 && b > a) html = html.slice(0, a) + html.slice(b + TAG_END.length).replace(/^\n/, "");
  const backup = path.join(where.dir, BACKUP);
  // Back to the page exactly as shipped, if nothing else was added to it.
  if (fs.existsSync(backup) && (html.match(/<script/g) || []).length === 1) {
    fs.copyFileSync(backup, where.page);
    fs.unlinkSync(backup);
  } else if (a >= 0) {
    fs.writeFileSync(where.page, html);
  }
  for (const f of FILES) fs.rmSync(path.join(where.dir, f), { force: true });
  for (const d of DIRS) fs.rmSync(path.join(where.dir, d), { recursive: true, force: true });
}

// The settings backdrop.js reads, next to the page.
function writeSettings(appRoot, settings) {
  const where = find(appRoot);
  if (where && isInstalled(appRoot)) {
    fs.writeFileSync(path.join(where.dir, "starlight-settings.json"), JSON.stringify(settings));
  }
}

module.exports = { find, isInstalled, install, remove, writeSettings };
