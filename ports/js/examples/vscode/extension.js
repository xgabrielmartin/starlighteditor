// extension.js: the Starlight background for VS Code (also VSCodium and Cursor).
//
// Copyright (c) 2026 Helsing. MIT license (see LICENSE.txt).
//
// Install it from the Visual Studio Marketplace (search "Starlight
// Background"), or from a .vsix: package.sh in this folder builds one, and
// install.sh builds and installs one without the Marketplace.
//
// WHAT IS IN THE PACKAGE
//
//   extension.js   this file: the commands, settings and first-run prompt
//   page.js        adds the background to VS Code's window page, and removes it
//   uninstall.js   run by VS Code after the extension is uninstalled: removes it
//   backdrop.js    runs inside VS Code's window and draws the sky
//   bgcore.js      the JavaScript core (from ports/js/)
//   skies/         the seven sky photos (from ports/shared/skies/)
//
// It needs VS Code 1.80 or newer (tested on 1.147 and 1.149), VSCodium or
// Cursor, installed where your user account can write to the app's own
// files, and nothing else: no npm packages at run time, plain JavaScript.
//
// WHY IT CHANGES VS CODE'S FILES
//
// An extension cannot draw under the editor's text: extensions run in a
// separate process and only reach the editor through its API, which has
// decorations but no background layer. So, like the other background
// extensions, this one adds a script to VS Code's window page (page.js).
// The first time it runs it asks before doing that; after that the
// "Starlight: Install into VS Code" and "Starlight: Remove from VS Code"
// commands add and remove it, and uninstalling the extension removes it
// too (uninstall.js), putting the original page back byte for byte.
//
// Because the page no longer matches the checksum VS Code shipped with,
// VS Code then says "Your Code installation appears to be corrupt". Nothing
// is broken; close the message. After a VS Code update the page is new
// again and the background is gone: the extension offers to add it again
// when it starts.
//
// SETTINGS (Settings, search "starlight", or settings.json)
//
//   "starlight.sky": 2           the sky, 1..7; 0 turns it off
//   "starlight.speed": 3         twinkle and meteor speed, 1..10
//   "starlight.intensity": 10    nebula strength, 1..10
//   "starlight.background": ""   a colour (#RRGGBB) to blend the nebula
//                                over; empty uses the theme's editor
//                                background
//
// Changes show within 2 seconds, no reload needed: the extension writes them
// to starlight-settings.json next to the page, which backdrop.js reads.

"use strict";
const vscode = require("vscode");
const path = require("path");

const page = require("./page.js");
const appRoot = vscode.env.appRoot;

function installed() {
  return page.isInstalled(appRoot);
}

function settings() {
  const c = vscode.workspace.getConfiguration("starlight");
  return {
    sky: c.get("sky", 0),
    speed: c.get("speed", 3),
    intensity: c.get("intensity", 10),
    background: c.get("background", ""),
  };
}

function writeSettings() {
  page.writeSettings(appRoot, settings());
}

function explain(err) {
  if (err && (err.code === "EACCES" || err.code === "EPERM")) {
    const dir = path.dirname(path.dirname(appRoot));
    return process.platform === "darwin"
      ? "macOS did not let VS Code change its own files. Open System Settings, Privacy & Security, " +
        "App Management, turn on Visual Studio Code, then run this command again."
      : `Your account cannot write to ${dir}. Make it yours once (sudo chown -R "$USER" "${dir}") ` +
        "or use VS Code's .tar.gz download, unpacked in your home folder, then run this command again.";
  }
  return String(err && err.message ? err.message : err);
}

async function install(context) {
  try {
    page.install(appRoot, context.extensionPath);
    writeSettings();
  } catch (err) {
    vscode.window.showErrorMessage(`Starlight: ${explain(err)}`);
    return;
  }
  if (settings().sky === 0) await vscode.workspace.getConfiguration("starlight").update("sky", 2, true);
  const pick = await vscode.window.showInformationMessage(
    "Starlight is installed. Reload the window to see it. VS Code will then say its installation " +
      "is corrupt, because its page changed: that is harmless, close the message.",
    "Reload Window");
  if (pick) vscode.commands.executeCommand("workbench.action.reloadWindow");
}

async function remove() {
  try {
    page.remove(appRoot);
  } catch (err) {
    vscode.window.showErrorMessage(`Starlight: ${explain(err)}`);
    return;
  }
  // Off, so it does not offer to install itself again.
  await vscode.workspace.getConfiguration("starlight").update("sky", 0, true);
  const pick = await vscode.window.showInformationMessage(
    "Starlight is removed from VS Code. Reload the window to finish.", "Reload Window");
  if (pick) vscode.commands.executeCommand("workbench.action.reloadWindow");
}

function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand("starlight.install", () => install(context)),
    vscode.commands.registerCommand("starlight.remove", remove),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (!e.affectsConfiguration("starlight")) return;
      try { writeSettings(); } catch (err) { /* shown on the next install */ }
      if (settings().sky > 0 && !installed()) offerInstall(context);
    }));
  try { writeSettings(); } catch (err) { /* shown on the next install */ }
  if (settings().sky > 0 && !installed()) offerInstall(context);
  else if (!context.globalState.get("starlight.welcomed")) welcome(context);
}

// The first time it runs (just installed from the Marketplace): offer to
// turn it on, since that changes VS Code's own files.
async function welcome(context) {
  await context.globalState.update("starlight.welcomed", true);
  if (installed()) return;
  const pick = await vscode.window.showInformationMessage(
    "Starlight puts a starry sky behind your code. To draw there it adds itself to VS Code's " +
      "window page; VS Code will then say its installation is corrupt, which is harmless.",
    "Turn On", "Not Now");
  if (pick === "Turn On") install(context);
}

let offered = false;
async function offerInstall(context) {
  if (offered) return;
  offered = true;
  const pick = await vscode.window.showInformationMessage(
    "Starlight needs to add itself to VS Code's window page (again after a VS Code update).",
    "Install into VS Code");
  offered = false;
  if (pick) install(context);
}

function deactivate() {}

module.exports = { activate, deactivate };
