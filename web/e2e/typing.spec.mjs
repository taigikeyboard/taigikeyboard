// Real keystrokes against the real engine and dictionaries. Words come from
// engine/composing/tests/walker_fixed_inputs_prod.rs, never from corpus/.

import { expect, test } from "@playwright/test";

import {
  candidates,
  commitWord,
  expectState,
  expectText,
  inputMethod,
  open,
  panel,
  preedit,
  romanization,
  TIER,
} from "./helpers.mjs";

test("Enter commits the highlighted candidate", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("taiuan");
  await expect(preedit(page)).toContainText("taiuan");
  await expect(candidates(page).first()).toBeVisible();
  await expectText(editor, "");
  await editor.press("Enter");
  await expectText(editor, "台灣");
  await expect(panel(page)).toBeHidden();
  // A commit inside the reply's one update is a write that took.
  await expectState(page, "ready");
});

/** @typedef {import("@playwright/test").Page} Page */

/**
 * The cell the slot key `key` picks.
 * @param {Page} page
 * @param {string} key
 */
const keyedCell = (page, key) =>
  candidates(page).filter({
    has: page.locator(".index", { hasText: new RegExp(`^${key}$`) }),
  });

test("a slot key picks its candidate", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("taiuan");
  const labelled = keyedCell(page, "w");
  const word = (await labelled.locator(".text").textContent()) ?? "";
  await editor.press("w");
  await expectText(editor, word);
});

test("a click selects, Enter commits", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("taiuan");
  const cell = keyedCell(page, "w");
  const word = (await cell.locator(".text").textContent()) ?? "";
  await cell.click();
  await expect(editor).toBeFocused();
  await expect(cell).toHaveAttribute("aria-current", "true");
  await expectText(editor, "");
  await editor.press("Enter");
  await expectText(editor, word);
});

test("the second page's cells select by position", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("taiuan");
  const firstPage = await candidates(page).allTextContents();
  await editor.press("PageDown");
  await expect
    .poll(() => candidates(page).allTextContents())
    .not.toEqual(firstPage);
  // A single syllable nails a segment rather than committing, so the highlight
  // is the assertion.
  const cell = candidates(page).nth(1);
  await cell.click();
  await expect(cell).toHaveAttribute("aria-current", "true");
  await expectText(editor, "");
});

test("undo takes a committed word back", async ({ page }) => {
  const editor = await open(page);
  await commitWord(editor);
  await expectText(editor, "台灣");
  await editor.press("ControlOrMeta+z");
  await expectText(editor, "");
});

test("Backspace goes through a composition and ends it", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("tai");
  await editor.press("Backspace");
  await expect(preedit(page)).toContainText("ta");
  await editor.press("Backspace");
  await editor.press("Backspace");
  await expect(panel(page)).toBeHidden();
  await expectText(editor, "");
});

test("TPS keys compose glyphs", async ({ page }) => {
  // trace: tps_layout.rs KEYS '8' → ㄚ.
  const editor = await open(page, { settings: { inputMode: "tps" } });
  await editor.press("8");
  await expect(preedit(page)).toContainText("ㄚ");
});

test("a Shift tap hands the keys to the page and back", async ({ page }) => {
  const editor = await open(page);
  await editor.press("Shift");
  await editor.pressSequentially("ab");
  await expectText(editor, "ab");
  await expect(panel(page)).toBeHidden();
  await editor.press("Shift");
  await editor.pressSequentially("a");
  await expect(preedit(page)).toContainText("a");
  await expectText(editor, "ab");
});

test("the mode line follows the script and the Shift tap", async ({ page }) => {
  // trace: Ctrl+Alt+C = ToggleRomanization, TL → POJ (`settings.pojMode`);
  // English names the way back behind a Shift cap (`mode_line_json`).
  const line = page.locator("#mode-line");
  const name = page.locator("#mode-name");
  const detail = page.locator("#mode-detail");
  const editor = await open(page);
  await expect(name).toHaveText("Taigi");
  await expect(detail).toHaveText("Tâi-lô");
  await expect(line).not.toHaveAttribute("data-english");
  await editor.press(`${TIER}+c`);
  await expect(detail).toContainText("Pe̍h-ōe-jī");
  await editor.press("Shift");
  await expect(line).toHaveAttribute("data-english");
  await expect(name).toHaveText("English");
  await expect(detail).toHaveText("⇧Taigi");
  await editor.press("Shift");
  await expect(line).not.toHaveAttribute("data-english");
  await expect(detail).toContainText("Pe̍h-ōe-jī");
});

test("every default chord reaches the page", async ({ page }) => {
  // trace: shortcut_actions.rs `default_chord`.
  const editor = await open(page);
  await page.evaluate(() => {
    const testWindow = /** @type {Window & { lastPrevented?: boolean }} */ (
      window
    );
    testWindow.addEventListener("keydown", (event) => {
      testWindow.lastPrevented = event.defaultPrevented;
    });
  });
  const prevented = () =>
    page.evaluate(
      () =>
        /** @type {Window & { lastPrevented?: boolean }} */ (window)
          .lastPrevented,
    );

  for (const chord of ["s", "c", "p", "h", ",", "/", "j"]) {
    await editor.press(`${TIER}+${chord}`);
    expect(await prevented(), chord).toBe(true);
    await editor.press("Escape");
  }
  await editor.press("`");
  expect(await prevented()).toBe(true);
});

test("a chord that writes the settings survives a reload", async ({ page }) => {
  // trace: Ctrl+Alt+C = ToggleRomanization, TL → POJ.
  const editor = await open(page);
  await editor.press(`${TIER}+c`);
  await expect(romanization(page)).toHaveValue("poj");
  await page.reload();
  await expect(romanization(page)).toHaveValue("poj");
});

test("a switch names the new mode, then gets out of the way", async ({
  page,
}) => {
  // trace: Ctrl+Alt+C = ToggleRomanization, TL → POJ; `switched_label` is the
  // romanization alone. A Shift tap flashes `flash_label_key`. The observer
  // keeps each label, so a slow machine cannot miss the 0.8 s the card is up.
  const flash = page.locator("#mode-flash");
  const editor = await open(page);
  await flash.evaluate((card) => {
    const testWindow = /** @type {Window & { flashed?: string[] }} */ (window);
    testWindow.flashed = [];
    new MutationObserver(() => {
      if (!(/** @type {HTMLElement} */ (card).hidden)) {
        testWindow.flashed?.push(card.textContent ?? "");
      }
    }).observe(card, { attributes: true, childList: true });
  });
  const flashed = () =>
    page.evaluate(() =>
      /** @type {Window & { flashed?: string[] }} */ (window).flashed?.at(-1),
    );

  await expect(flash).toBeHidden();
  await editor.press(`${TIER}+c`);
  await expect.poll(flashed).toBe("Pe̍h-ōe-jī");
  await expect(flash).toBeHidden();

  await editor.press(`${TIER}+c`);
  await expect.poll(flashed).toBe("Tâi-lô");
  await editor.press("Shift");
  await expect.poll(flashed).not.toContain("Tâi-lô");
  await expect(flash).toBeHidden();
});

test("the picker opens and closes at the caret", async ({ page }) => {
  const editor = await open(page);
  await editor.press(`${TIER}+,`);
  await expect(candidates(page).first()).toBeVisible();
  await editor.press("Escape");
  await expect(panel(page)).toBeHidden();
});

test("keys before the install type romanization", async ({ page }) => {
  /** @type {() => void} */
  let release = () => {};
  const held = new Promise((resolve) => {
    release = () => resolve(undefined);
  });
  await page.route("**/dictionaries/**", async (route) => {
    await held;
    await route.continue();
  });
  const editor = await open(page, { ready: false });
  await editor.press("a");
  await expect(preedit(page)).toContainText("a");
  await expect(candidates(page)).toHaveCount(0);
  await editor.press("Enter");
  await expectText(editor, /^a/);
  release();
  await expectState(page, "ready");
  await commitWord(editor);
  await expectText(editor, /^a\s*台灣$/);
});

test("a stored document the session refuses leaves the defaults", async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.setItem("taigi.settings", "[]");
  });
  const editor = await open(page);
  await expect(inputMethod(page)).toHaveValue("romanization");
  await expect(romanization(page)).toHaveValue("tl");
  await commitWord(editor);
  await expectText(editor, "台灣");
});

test("a failed download leaves romanization working", async ({ page }) => {
  await page.route("**/dictionaries/dictionary.bin.*", (route) =>
    route.fulfill({ status: 404 }),
  );
  const editor = await open(page, { ready: false });
  await expectState(page, "failed");
  await editor.press("a");
  await expect(preedit(page)).toContainText("a");
});

test("a trap loses the composition, not the text", async ({ page }) => {
  const editor = await open(page);
  await commitWord(editor);
  await expectText(editor, "台灣");
  await editor.pressSequentially("tai");

  // What a panic reaches the page as. Wrecking the instance's memory for a real
  // trap also crashed Chromium's renderer on Linux, through the allocator.
  await page.evaluate(async () => {
    const moduleUrl = "./pkg/taigi_web.js?instance=1";
    const { Session } =
      /** @type {typeof import("../types/site/pkg/taigi_web.js")} */ (
        await import(moduleUrl)
      );
    Session.prototype.keyDown = () => {
      throw new WebAssembly.RuntimeError("unreachable");
    };
  });
  await editor.press("a");

  await expect(panel(page)).toBeHidden();
  await expectText(editor, "台灣");
  await expectState(page, "ready");
  await commitWord(editor);
  await expectText(editor, "台灣台灣");
});

test("another input method's keys stay its own", async ({ page }) => {
  const editor = await open(page);
  const notice = page.locator("#notice");
  await expect(notice).toBeHidden();
  await editor.dispatchEvent("compositionstart");
  await expect(notice).toBeVisible();
  // Drawn in the mode chip, in the mode's place.
  await expect(page.locator("#mode-line > #notice")).toHaveText(
    "Another input method is active. Turn it off to type here.",
  );
  await expect(page.locator("#mode-name")).toBeHidden();
  await page.evaluate(() => {
    const event = new KeyboardEvent("keydown", {
      key: "a",
      code: "KeyA",
      isComposing: true,
      bubbles: true,
    });
    document.getElementById("text")?.dispatchEvent(event);
  });
  await expect(panel(page)).toBeHidden();
  await editor.dispatchEvent("compositionend");
  await expect(notice).toBeHidden();
  await expect(page.locator("#mode-name")).toBeVisible();
});

test("caret scopes candidates and supports in-composition reselection", async ({
  page,
}) => {
  // trace: desktop `caret_chord_modifiers` (Alt on macOS, Control on Linux/Windows).
  const caretMod = process.platform === "darwin" ? "Alt" : "Control";
  const wordCell = (/** @type {string} */ text) =>
    candidates(page).filter({
      has: page.locator(".text", { hasText: new RegExp(`^${text}$`) }),
    });

  const editor = await open(page);
  await editor.pressSequentially("guabeh");
  await expect(preedit(page)).toContainText("guabeh");
  await expect(wordCell("我欲")).toBeVisible();

  // `gua|beh`: scope strictly to `gua`.
  for (let i = 0; i < 3; i += 1) {
    await editor.press(`${caretMod}+ArrowLeft`);
  }
  await expect(wordCell("我")).toBeVisible();
  await expect(wordCell("外")).toBeVisible();
  await expect(wordCell("我欲")).toHaveCount(0);
  await expect(wordCell("欲")).toHaveCount(0);

  // `|guabeh`: empty prefix hides candidate panel instead of falling back to tail.
  await editor.press("Home");
  await expect(candidates(page)).toHaveCount(0);
  await expect(panel(page)).toBeHidden();

  // Back to `gua|beh`, pick `我` -> `我beh|`.
  for (let i = 0; i < 3; i += 1) {
    await editor.press(`${caretMod}+ArrowRight`);
  }
  await expect(wordCell("我")).toBeVisible();
  await wordCell("我").click();
  await editor.press("Enter");
  await expect(preedit(page)).toContainText("我beh");
  await expect(wordCell("欲")).toBeVisible();

  // `我|beh`: LastNailedSegment lists `gua` for reselection.
  await editor.press("Home");
  await expect(wordCell("外")).toBeVisible();
  await expect(wordCell("欲")).toHaveCount(0);

  // Reselect `外` -> `外beh|`, then pick `欲` -> finalized `外欲`.
  await wordCell("外").click();
  await editor.press("Enter");
  await expect(preedit(page)).toContainText("外beh");
  await expect(wordCell("欲")).toBeVisible();
  await wordCell("欲").click();
  await editor.press("Enter");
  await expectText(editor, "外欲");
  await expect(panel(page)).toBeHidden();
});
