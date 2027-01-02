// The measure of typing-latency-ui.mjs on RIME's own page, which
// tools/rime_baseline/build.sh puts in the folder the first argument names.
// Its engine runs in a worker, so a key's handlers end when the page changes.
// The limits of the macOS candidate window come from it
// (docs/architecture/typing-latency.md).

import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";

import { groups, keyName, withPage } from "./typing-latency-page.mjs";

/** @typedef {{ us: number, listed: boolean } | null} Painted */
/** @typedef {Window & { rimePainted: Promise<Painted> }} TimedWindow */

// Its own port (typing-latency-ui 4176).
const PORT = 4177;
const out = process.env.TAIGI_LATENCY_OUT;
const site = process.argv[2];
assert.ok(out && site, "TAIGI_LATENCY_OUT and the page's folder");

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
      timed.rimePainted = new Promise((resolve) => {
        const observer = new MutationObserver(() => {
          const handlers = performance.now() - started;
          observer.disconnect();
          requestAnimationFrame(() => {
            const frame = performance.now();
            const { port1, port2 } = new MessageChannel();
            // A task queued in a frame runs once the frame is painted.
            port1.onmessage = () =>
              resolve({
                us: (handlers + performance.now() - frame) * 1000,
                listed: document.querySelector("#cands .cand") !== null,
              });
            port2.postMessage(null);
          });
        });
        for (const id of ["cands", "preedit", "out"]) {
          const element = document.getElementById(id);
          if (element) {
            observer.observe(element, {
              childList: true,
              characterData: true,
              subtree: true,
            });
          }
        }
        setTimeout(() => resolve(null), 3000);
      });
    },
    { capture: true },
  );
}

await withPage(site, PORT, async (browser, origin) => {
  const context = await browser.newContext();
  // The page alone: no visitor counting, no other site's scripts.
  await context.route(
    (url) => url.origin !== origin,
    (route) => route.abort(),
  );
  const page = await context.newPage();
  await page.addInitScript(timeKeys);
  await page.goto(`${origin}/try/index.html`);
  const editor = page.locator("#editor");
  await editor.waitFor({ timeout: 90_000 });
  await editor.focus();
  const press = async (/** @type {string} */ character) => {
    // RIME commits with Space.
    await page.keyboard.press(
      character === "\n" ? "Space" : keyName(character),
    );
    return page.evaluate(
      () =>
        /** @type {TimedWindow} */ (/** @type {unknown} */ (window))
          .rimePainted,
    );
  };
  await press("a");
  await press("\n");
  /** @type {Record<string, number[]>} */
  const groupsUs = {};
  for (const { name, sentences } of groups) {
    // RIME's scheme has no Bopomofo.
    if (name === "tps") {
      continue;
    }
    const keys = [...sentences.join("")];
    groupsUs[name] = [];
    let listed = 0;
    for (const character of keys) {
      const painted = await press(character);
      assert.ok(painted, `${name}: ${character} changed nothing`);
      listed += Number(painted.listed);
      groupsUs[name].push(painted.us);
    }
    assert.ok(listed > keys.length / 2, `${name}: no candidates`);
  }
  writeFileSync(out, JSON.stringify({ groups_us: groupsUs }));
});
