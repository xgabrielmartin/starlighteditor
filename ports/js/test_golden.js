// Golden-frame test for the JavaScript core: runs shared/cases.txt and
// compares every dump with shared/golden/ byte for byte (format: SPEC.md,
// section 7).
//
//   node test_golden.js ..
//
// No Node at hand? VS Code carries one:
//   ELECTRON_RUN_AS_NODE=1 "/Applications/Visual Studio Code.app/Contents/MacOS/Code" test_golden.js ..
"use strict";
const fs = require("fs");
const path = require("path");
const bg = require("./bgcore.js");
const root = process.argv[2] || "..";

const readFile = (p) => { try { return fs.readFileSync(p); } catch (e) { return null; } };
let passed = 0, failed = 0;
function check(name, got) {
  const want = readFile(path.join(root, "shared", "golden", name + ".txt"));
  const ok = want !== null && want.toString("utf8") === got;
  console.log((ok ? "ok   " : "FAIL ") + name);
  if (ok) passed++; else failed++;
}

// %.17g, as C prints it.
function g17(x) {
  if (x === 0) return "0";
  let s = x.toPrecision(17);
  if (s.includes("e")) {
    let [m, e] = s.split("e");
    if (m.includes(".")) m = m.replace(/0+$/, "").replace(/\.$/, "");
    const n = parseInt(e, 10);
    return m + "e" + (n < 0 ? "-" : "+") + String(Math.abs(n)).padStart(2, "0");
  }
  if (s.includes(".")) s = s.replace(/0+$/, "").replace(/\.$/, "");
  return s;
}

// hash01 test vectors: the first thing to check in a new port.
const V = [[0, 0, 0], [1, 0, 0], [7, 1, 1], [7, 2, 1], [42, 1000, 16], [2147483647, 123456789, 903],
  [5, 0, 7], [5, 1, 7], [5, 2, 7], [99, 1099511627775, 1073741823]];
check("hash01", V.map((v) => `hash01(${v[0]}, ${v[1]}, ${v[2]}) = ${g17(bg.hash01(v[0], v[1], v[2]))}\n`).join(""));

const hex = (n, w) => n.toString(16).padStart(w, "0");

// `T` for cells left to the text, else ch/fg/bg.
function dumpFrame(parts, c, frame, n) {
  parts.push(`frame ${n}\n`);
  for (let y = 0; y < c.rows; y++) {
    let span = [0, 0];
    if (c.lines[y] !== undefined) span = bg.lineSpan(c.lines[y], c.tab);
    const row = [];
    for (let x = 0; x < c.cols; x++) {
      const i = y * c.cols + x;
      if (x >= span[0] && x < span[1]) row.push("T");
      else row.push(`${hex(frame.ch[i], 4).toUpperCase()}/${hex(frame.fg[i], 6)}/${hex(frame.bg[i], 6)}`);
    }
    parts.push(row.join(" ") + "\n");
  }
}

function runCase(c) {
  const parts = [`case ${c.name}\n`];
  const frame = bg.newFrame();
  const photo = readFile(path.join(root, "shared", "skies", `starlight${c.sky}.bin`));
  const layer = new bg.Stars(c.seed, new Uint8Array(photo), bg.skyFlags(c.sky));
  layer.resize(c.cols, c.rows);
  let snap = 0;
  for (let n = 1; n <= c.snaps[c.snaps.length - 1]; n++) {
    layer.advance(1 / 24, c.speed);
    if (n === c.snaps[snap]) {
      layer.paint(c.base, c.intensity, c.transparent === 1, frame);
      dumpFrame(parts, c, frame, n);
      snap++;
    }
  }
  return parts.join("");
}

const text = readFile(path.join(root, "shared", "cases.txt")).toString("utf8");
let c = { lines: [], snaps: [] }, inLines = false;
for (const line of text.split("\n")) {
  if (inLines) {
    if (line === "end") {
      inLines = false;
      check(c.name, runCase(c));
      c = { lines: [], snaps: [] };
    } else c.lines.push(line);
  } else if (line !== "" && line[0] !== "#") {
    const m = line.match(/^(\S+)\s*(.*)$/);
    const key = m[1], rest = m[2];
    if (key === "case") c.name = rest;
    else if (key === "kind") c.kind = rest;
    else if (key === "size") { const [w, h] = rest.split(" ").map(Number); c.cols = w; c.rows = h; }
    else if (key === "base") c.base = parseInt(rest, 16);
    else if (key === "snap") c.snaps = rest.match(/\d+/g).map(Number);
    else if (key === "lines") inLines = true;
    else c[key] = Number(rest);
  }
}
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed === 0 ? 0 : 1);
