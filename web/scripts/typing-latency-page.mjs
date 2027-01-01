// What typing-latency-ui.mjs and typing-latency-rime.mjs share: the
// benchmark's keystrokes, and a page served to a browser.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

import { chromium } from "@playwright/test";

/** @type {{ name: string, sentences: string[] }[]} */
export const groups = JSON.parse(
  readFileSync(
    new URL(
      "../../desktop/crates/taigi-desktop-soak/tests/typing_latency_keys.json",
      import.meta.url,
    ),
    "utf8",
  ),
);

/**
 * The key as Playwright names it, with Shift held for a capital.
 * @param {string} character
 * @returns {string}
 */
export function keyName(character) {
  if (character === "\n") {
    return "Enter";
  }
  if (character === " ") {
    return "Space";
  }
  return /[A-Z]/.test(character) ? `Shift+Key${character}` : character;
}

/**
 * Serves `folder` on `port` while `use` runs, and closes everything after it.
 * @param {string} folder
 * @param {number} port
 * @param {(browser: import("@playwright/test").Browser, origin: string) => Promise<void>} use
 */
export async function withPage(folder, port, use) {
  const origin = `http://127.0.0.1:${port}`;
  const server = spawn(
    process.execPath,
    ["scripts/serve.mjs", folder, String(port)],
    { cwd: fileURLToPath(new URL("..", import.meta.url)), stdio: "ignore" },
  );
  const browser = await chromium.launch();
  try {
    for (let tries = 0; ; tries += 1) {
      assert.equal(server.exitCode, null, `the server on ${port} stopped`);
      // Any answer: the root of a folder may have no page.
      if (
        await fetch(origin).then(
          () => true,
          () => false,
        )
      ) {
        break;
      }
      assert.ok(tries < 50, `nothing answers on ${port}`);
      await sleep(100);
    }
    await use(browser, origin);
  } finally {
    await browser.close();
    server.kill();
  }
}
