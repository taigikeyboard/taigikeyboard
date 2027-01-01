// One timed pass over the desktop benchmark's keystrokes through the shipped
// wasm, in Node: the same JavaScript engine as Chrome and Edge. Each key is
// what the page does for one: `keyDown`, then parse the reply it draws from.
// `tools/typing_latency.py` runs it and holds the budget.

import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";

import { initSync, Session } from "../target/pkg/taigi_web.js";

/** @typedef {{ name: string, sentences: string[] }} Group */

const root = new URL("../../", import.meta.url);
const out = process.env.TAIGI_LATENCY_OUT;
assert.ok(out, "TAIGI_LATENCY_OUT names the result file");
/** @type {Group[]} */
const groups = JSON.parse(
  readFileSync(
    new URL(
      "desktop/crates/taigi-desktop-soak/tests/typing_latency_keys.json",
      root,
    ),
    "utf8",
  ),
);

/**
 * The key as a US keyboard sends it, in the page's words (`src/session.js`).
 * @param {string} character
 * @returns {string}
 */
function keyJson(character) {
  const isEnter = character === "\n";
  return JSON.stringify({
    key: isEnter ? "Enter" : character,
    code: isEnter ? "Enter" : "",
    shift: /[A-Z!@#$%^&*()_+{}|:"<>?~]/.test(character),
    ctrl: false,
    alt: false,
    meta: false,
    repeat: false,
  });
}

const startedWith = process.memoryUsage.rss();
initSync({
  module: readFileSync(
    new URL("../target/pkg/taigi_web_bg.wasm", import.meta.url),
  ),
});
const dictionaries = new URL("assets/dictionaries/", root);
let setupUs = 0;
let loaded = process.cpuUsage();
/** @type {Record<string, number[]>} */
const groupsUs = {};
for (const [index, { name, sentences }] of groups.entries()) {
  const inputMode = name.replace("-digits", "");
  const settings = JSON.stringify({ revision: 0, values: { inputMode } });
  const session = new Session(settings, "linux", "en");
  // The dictionaries and the stores belong to the wasm instance, not a session.
  if (index === 0) {
    const files = session
      .dictionaryFiles()
      .map((file) => ({
        file,
        bytes: readFileSync(new URL(file, dictionaries)),
      }));
    const started = performance.now();
    assert.equal(session.openUserData(), true);
    for (const { file, bytes } of files) {
      session.addDictionary(file, bytes);
    }
    session.install();
    // The first key builds the lookup tables; the desktops do that before one.
    session.keyDown(keyJson("a"));
    session.commitComposition();
    setupUs = (performance.now() - started) * 1000;
    loaded = process.cpuUsage();
  }
  groupsUs[name] = [...sentences.join("")].map((character) => {
    const event = keyJson(character);
    const started = performance.now();
    const reply = JSON.parse(session.keyDown(event));
    const elapsed = (performance.now() - started) * 1000;
    // A group that stops composing would time keys nothing handles.
    assert.equal(reply.handled, true, `${name}: ${character} not handled`);
    return elapsed;
  });
}
const used = process.cpuUsage(loaded);
writeFileSync(
  out,
  JSON.stringify({
    setup_us: setupUs,
    groups_us: groupsUs,
    cpu_ms: (used.user + used.system) / 1000,
    memory_bytes: process.memoryUsage.rss() - startedWith,
  }),
);
