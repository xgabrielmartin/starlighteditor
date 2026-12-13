// backdrop.js: draws the Starlight background inside VS Code's window.
//
// Copyright (c) 2026 Helsing. MIT license (see LICENSE.txt).
//
// This is not part of the extension host: the extension (extension.js)
// copies it into VS Code's own folder, as starlight-background.js, next to
// workbench.html, and adds a <script> tag for it there, right after one for
// the core (bgcore.js, copied as starlight-bgcore.js). VS Code then loads it
// into every window, where it can reach the editors' page. It needs nothing
// else: no Node, no VS Code API.
//
// WHAT IT DOES
//
// Every 1/24 s it looks at each text editor in the editor area. It puts a
// canvas behind the editor's text (the editor's own background is made
// see-through, and the canvas paints that colour itself), measures where
// each visible line's first and last characters are on screen, keeps
// 3 plain cells either side (the line rule, bgcore.solidSpan) and paints
// the sky in the other cells: a still nebula from the sky photo, blended
// over the theme's editor background, with twinkling stars and shooting
// stars. The cells are the editor's own character width by its line
// height, so the sky lines up with the text. Rows past the end of the file
// are all sky. The gutter (line numbers), the minimap, the current-line
// highlight, selections and find matches are drawn by VS Code on top, as
// usual. Each editor gets its own sky.
//
// SETTINGS
//
// It reads starlight-settings.json from its folder every 2 seconds; the
// extension writes that file from your VS Code settings (starlight.sky,
// starlight.speed, starlight.intensity, starlight.background), so a change
// shows within 2 seconds, without a reload. starlight.sky = 0 hides it.

(function () {
  "use strict";
  const bg = globalThis.bgcore; // loaded just before this file; keep our own handle
  if (!bg || !bg.Stars) return;

  const TICK = 1000 / 24;
  let settings = { sky: 0, speed: 3, intensity: 10, background: "" };
  const photos = {};
  const editors = new Map(); // .monaco-editor element -> its sky

  async function loadSettings() {
    try {
      const r = await fetch("./starlight-settings.json", { cache: "no-store" });
      if (r.ok) settings = Object.assign(settings, await r.json());
    } catch (e) { /* keep the last settings */ }
    const n = settings.sky | 0;
    if (n >= 1 && n <= 7 && !photos[n]) {
      try {
        const r = await fetch(`./starlight-skies/starlight${n}.bin`);
        if (r.ok) photos[n] = new Uint8Array(await r.arrayBuffer());
      } catch (e) { /* tried again next time */ }
    }
  }

  // The editors' own background goes see-through while the sky is on.
  const style = document.createElement("style");
  style.textContent =
    ".starlight-on .part.editor .monaco-editor," +
    ".starlight-on .part.editor .monaco-editor .monaco-editor-background," +
    ".starlight-on .part.editor .monaco-editor .overflow-guard > .monaco-scrollable-element" +
    "{ background-color: transparent !important; }";

  function parseColor(s) {
    s = (s || "").trim();
    let m = /^#?([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(s);
    if (m) return parseInt(m[1], 16);
    m = /^#([0-9a-f])([0-9a-f])([0-9a-f])([0-9a-f])?$/i.exec(s);
    if (m) return parseInt(m[1] + m[1] + m[2] + m[2] + m[3] + m[3], 16);
    m = /^rgba?\(\s*(\d+)\D+(\d+)\D+(\d+)/i.exec(s);
    if (m) return (+m[1] << 16) | (+m[2] << 8) | +m[3];
    return null;
  }

  const css = (c) => "#" + c.toString(16).padStart(6, "0");

  function textEditors() {
    const out = [];
    for (const ed of document.querySelectorAll(".part.editor .monaco-editor")) {
      if (ed.offsetHeight >= 60 && ed.offsetWidth >= 60 && ed.querySelector(".view-lines")) out.push(ed);
    }
    return out;
  }

  // Where the text of each visible line starts and ends, in screen pixels.
  function lineExtents(viewLines) {
    const out = [];
    const range = document.createRange();
    for (const line of viewLines.querySelectorAll(".view-line")) {
      const box = line.getBoundingClientRect();
      if (box.height <= 0) continue;
      const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
      const nodes = [];
      for (let node = walker.nextNode(); node; node = walker.nextNode()) nodes.push(node);
      // The first visible character from the start, the last from the end:
      // two measurements per line, however long it is.
      const rectAt = (node, i) => {
        const c = node.data.charCodeAt(i);
        if (c === 32 || c === 9 || c === 0xa0 || c === 0x200c || (c >= 0xdc00 && c < 0xe000)) return null;
        range.setStart(node, i);
        range.setEnd(node, i + (c >= 0xd800 && c < 0xdc00 ? 2 : 1));
        const r = range.getBoundingClientRect();
        return r.width > 0 ? r : null;
      };
      let left = null, right = null;
      for (let k = 0; k < nodes.length && left === null; k++) {
        for (let i = 0; i < nodes[k].data.length; i++) {
          const r = rectAt(nodes[k], i);
          if (r) { left = r.left; break; }
        }
      }
      for (let k = nodes.length - 1; k >= 0 && left !== null && right === null; k--) {
        for (let i = nodes[k].data.length - 1; i >= 0; i--) {
          const r = rectAt(nodes[k], i);
          if (r) { right = r.right; break; }
        }
      }
      out.push({ top: box.top, bottom: box.bottom, left, right });
    }
    return out;
  }

  function skyFor(ed) {
    let s = editors.get(ed);
    if (!s) {
      const canvas = document.createElement("canvas");
      canvas.className = "starlight-background";
      canvas.style.cssText = "position:absolute;pointer-events:none;left:0;top:0;";
      s = { canvas, ctx: canvas.getContext("2d"), stars: null, sky: 0, cols: 0, rows: 0,
        frame: bg.newFrame(), nebula: null, key: "", last: performance.now() };
      editors.set(ed, s);
    }
    if (s.canvas.parentNode !== ed) ed.insertBefore(s.canvas, ed.firstChild);
    return s;
  }

  function drop(ed) {
    const s = editors.get(ed);
    if (s && s.canvas.parentNode) s.canvas.parentNode.removeChild(s.canvas);
    editors.delete(ed);
  }

  function paintEditor(ed, n, now) {
    const scroll = ed.querySelector(".overflow-guard > .monaco-scrollable-element");
    const viewLines = ed.querySelector(".view-lines");
    if (!scroll || !viewLines) return;
    const s = skyFor(ed);
    const edBox = ed.getBoundingClientRect(), area = scroll.getBoundingClientRect();
    const W = Math.floor(area.width), H = Math.floor(area.height);
    if (W <= 0 || H <= 0) return;

    // Cell size: the editor's own character width and line height.
    const vs = getComputedStyle(viewLines);
    const font = `${vs.fontWeight} ${vs.fontSize} ${vs.fontFamily}`;
    const firstLine = viewLines.querySelector(".view-line");
    const lh = (firstLine && firstLine.offsetHeight) || parseFloat(vs.lineHeight) || 18;
    s.ctx.font = font;
    const cw = s.ctx.measureText("MMMMMMMMMMMMMMMMMMMM").width / 20 || 8;
    const cols = Math.max(1, Math.ceil(W / cw)), rows = Math.max(1, Math.ceil(H / lh));

    // The background: the setting, else the theme's editor background.
    let base = parseColor(settings.background);
    if (base === null) base = parseColor(getComputedStyle(ed).getPropertyValue("--vscode-editor-background"));
    if (base === null) base = 0x1e1e1e;

    if (!s.stars || s.sky !== n) {
      s.stars = new bg.Stars((Math.random() * 2147483647) | 0, photos[n], bg.skyFlags(n));
      s.sky = n; s.cols = 0;
    }
    const dpr = window.devicePixelRatio || 1;
    const key = [cols, rows, W, H, dpr, base, settings.intensity, cw, lh].join(",");
    if (cols !== s.cols || rows !== s.rows) {
      s.stars.resize(cols, rows);
      s.cols = cols; s.rows = rows;
    }
    s.stars.advance(Math.min((now - s.last) / 1000, 0.25), settings.speed | 0 || 3);
    s.last = now;
    s.stars.paint(base, settings.intensity | 0 || 10, false, s.frame);

    const c = s.canvas, ctx = s.ctx;
    if (s.key !== key) {
      // Size and place the canvas over the text area; build the still nebula.
      s.key = key;
      c.style.left = `${area.left - edBox.left}px`;
      c.style.top = `${area.top - edBox.top}px`;
      c.style.width = `${W}px`;
      c.style.height = `${H}px`;
      c.width = Math.round(W * dpr);
      c.height = Math.round(H * dpr);
      const neb = document.createElement("canvas");
      neb.width = c.width; neb.height = c.height;
      const nx = neb.getContext("2d");
      nx.setTransform(dpr, 0, 0, dpr, 0, 0);
      for (let y = 0; y < rows; y++) {
        for (let x = 0; x < cols; x++) {
          nx.fillStyle = css(s.frame.bg[y * cols + x]);
          nx.fillRect(x * cw, y * lh, cw + 0.5, lh + 0.5);
        }
      }
      s.nebula = neb;
    }

    // The line rule, on what the editor shows on each row.
    const from = new Array(rows).fill(0), to = new Array(rows).fill(0);
    for (const e of lineExtents(viewLines)) {
      if (e.left === null) continue;
      const first = Math.floor((e.left - area.left) / cw + 0.02);
      const end = Math.ceil((e.right - area.left) / cw - 0.02);
      const span = bg.solidSpan(first, end);
      const y0 = Math.max(0, Math.floor((e.top - area.top) / lh + 0.02));
      const y1 = Math.min(rows - 1, Math.ceil((e.bottom - area.top) / lh - 0.02) - 1);
      for (let y = y0; y <= y1; y++) {
        if (to[y] > from[y]) {
          from[y] = Math.min(from[y], span[0]);
          to[y] = Math.max(to[y], span[1]);
        } else {
          from[y] = span[0];
          to[y] = span[1];
        }
      }
    }

    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(s.nebula, 0, 0);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = css(base);
    for (let y = 0; y < rows; y++) {
      if (to[y] > from[y]) ctx.fillRect(from[y] * cw, y * lh, (to[y] - from[y]) * cw, lh + 0.5);
    }
    ctx.font = font;
    ctx.textBaseline = "middle";
    ctx.textAlign = "center";
    const f = s.frame;
    for (let y = 0; y < rows; y++) {
      for (let x = 0; x < cols; x++) {
        if (x >= from[y] && x < to[y]) continue;
        const i = y * cols + x;
        if (f.ch[i] === 32) continue;
        ctx.fillStyle = css(f.fg[i]);
        ctx.fillText(String.fromCodePoint(f.ch[i]), (x + 0.5) * cw, (y + 0.5) * lh);
      }
    }
  }

  function tick() {
    const n = settings.sky | 0;
    const on = n >= 1 && n <= 7 && !!photos[n];
    const root = document.querySelector(".monaco-workbench");
    if (root) root.classList.toggle("starlight-on", on);
    if (on && !style.parentNode && document.head) document.head.appendChild(style);
    const now = performance.now();
    const live = on ? textEditors() : [];
    for (const ed of Array.from(editors.keys())) if (!live.includes(ed)) drop(ed);
    for (const ed of live) {
      try { paintEditor(ed, n, now); } catch (e) { /* skip this editor this frame */ }
    }
  }

  loadSettings();
  setInterval(loadSettings, 2000);
  setInterval(tick, TICK);
})();
