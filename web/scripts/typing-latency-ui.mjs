// One timed pass over the desktop benchmark's keystrokes through the staged
// page in Chromium: real key events, the editor and the candidate window.
// A key's time is the page's work for it, engine included: the handlers, then
// the style, layout and paint of the next frame. The wait for that frame is
// the display's and is left out. `tools/typing_latency.py` runs it and holds
// the budget.

import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";

import { groups, keyName, withPage } from "./typing-latency-page.mjs";

/** @typedef {{ us: number, handled: boolean, listed: boolean }} Painted */
/** @typedef {Window & { taigiPainted: Promise<Painted> }} TimedWindow */

// Its own port (e2e 4173, extension e2e 4174, layout-sim 4175).
const PORT = 4176;
const out = process.env.TAIGI_LATENCY_OUT;
assert.ok(out, "TAIGI_LATENCY_OUT names the result file");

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

await withPage("target/site", PORT, async (browser, origin) => {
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
    await page.goto(`${origin}/index.html`);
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
});
