// One timed pass over the desktop benchmark's keystrokes through the staged
// page in Chromium: real key events, the editor and the candidate window.
// A key's time is the page's work for it, engine included: the handlers, then
// the style, layout and paint of the next frame. The wait for that frame is
// the display's and is left out. `tools/typing_latency.py` runs it and holds
// the budget.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

import { chromium } from "@playwright/test";

/** @typedef {{ name: string, sentences: string[] }} Group */
/** @typedef {{ us: number, handled: boolean, listed: boolean }} Painted */
/** @typedef {Window & { taigiPainted: Promise<Painted> }} TimedWindow */

// Its own port (e2e 4173, extension e2e 4174, layout-sim 4175).
const PORT = 4176;
const ORIGIN = `http://127.0.0.1:${PORT}`;
const web = fileURLToPath(new URL("..", import.meta.url));
const out = process.env.TAIGI_LATENCY_OUT;
assert.ok(out, "TAIGI_LATENCY_OUT names the result file");
/** @type {Group[]} */
const groups = JSON.parse(
  readFileSync(
    new URL(
      "../../desktop/crates/taigi-desktop-soak/tests/typing_latency_keys.json",
      import.meta.url,
    ),
    "utf8",
  ),
);

/** Runs in the page, before its own scripts. */
function timeKeys() {
  const timed = /** @type {TimedWindow} */ (/** @type {unknown} */ (window));
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.key === "Shift") {
        return;
      }
      const started = performance.now();
      let handlers = 0;
      // The last listener the event reaches.
      window.addEventListener(
        "keydown",
        () => {
          handlers = performance.now() - started;
        },
        { once: true },
      );
      timed.taigiPainted = new Promise((resolve) => {
        requestAnimationFrame(() => {
          const frame = performance.now();
          const { port1, port2 } = new MessageChannel();
          // A task queued in a frame runs once the frame is painted.
          port1.onmessage = () =>
            resolve({
              us: handlers ? (handlers + performance.now() - frame) * 1000 : 0,
              handled: event.defaultPrevented,
              listed:
                document.getElementById("panel")?.checkVisibility() ?? false,
            });
          port2.postMessage(null);
        });
      });
    },
    { capture: true },
  );
}

/**
 * The key as Playwright names it, with Shift held for a capital.
 * @param {string} character
 * @returns {string}
 */
function keyName(character) {
  if (character === "\n") {
    return "Enter";
  }
  if (character === " ") {
    return "Space";
  }
  return /[A-Z]/.test(character) ? `Shift+Key${character}` : character;
}

const server = spawn(
  process.execPath,
  ["scripts/serve.mjs", "target/site", String(PORT)],
  { cwd: web, stdio: "ignore" },
);
const browser = await chromium.launch();
try {
  for (let tries = 0; ; tries += 1) {
    assert.equal(server.exitCode, null, `the server on ${PORT} stopped`);
    if (
      await fetch(ORIGIN).then(
        ({ ok }) => ok,
        () => false,
      )
    ) {
      break;
    }
    assert.ok(tries < 50, `nothing answers on ${PORT}`);
    await sleep(100);
  }
  /** @type {Record<string, number[]>} */
  const groupsUs = {};
  for (const { name, sentences } of groups) {
    // A context of its own: no settings, text or learned words from before.
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.addInitScript(
      (settings) => localStorage.setItem("taigi.settings", settings),
      JSON.stringify({ values: { inputMode: name.replace("-digits", "") } }),
    );
    await page.addInitScript(timeKeys);
    await page.goto(`${ORIGIN}/index.html`);
    await page.locator('#message[data-state="ready"]').waitFor({
      state: "attached",
    });
    const editor = page.locator("#text");
    await editor.evaluate((element) => {
      /** @type {HTMLElement & { taigiEditor: { setMarkdown(text: string): void } }} */ (
        element
      ).taigiEditor.setMarkdown("");
    });
    await editor.focus();
    const press = async (/** @type {string} */ character) => {
      await page.keyboard.press(keyName(character));
      return page.evaluate(
        () =>
          /** @type {TimedWindow} */ (/** @type {unknown} */ (window))
            .taigiPainted,
      );
    };
    // The first key builds the lookup tables and the window: startup, not typing.
    await press("a");
    await press("\n");
    const keys = [...sentences.join("")];
    groupsUs[name] = [];
    let listed = 0;
    for (const character of keys) {
      const painted = await press(character);
      // A group that stops composing would time keys nothing handles.
      assert.ok(painted.handled, `${name}: ${character} not handled`);
      assert.ok(painted.us > 0, `${name}: ${character} not timed`);
      listed += Number(painted.listed);
      groupsUs[name].push(painted.us);
    }
    // Bopomofo types without a list until the user opens one with Down.
    assert.ok(
      name === "tps" || listed > keys.length / 2,
      `${name}: no candidate window`,
    );
    await context.close();
  }
  writeFileSync(out, JSON.stringify({ groups_us: groupsUs }));
} finally {
  await browser.close();
  server.kill();
}
