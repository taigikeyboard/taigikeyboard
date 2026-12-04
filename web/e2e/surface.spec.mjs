// docs/architecture/web-roadmap.md § Text surface, one test per row.

import { expect, test } from "@playwright/test";

import {
  candidates,
  caretTo,
  commitWord,
  expectNotText,
  expectText,
  open,
  panel,
  preedit,
  select,
  textAfterCaret,
  textOf,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Locator} Locator */

const AUTO_SPACE = { autoSpaceEnabled: true };

/**
 * Under the Hanji/romanization swap, the output that earns an auto space.
 * @param {Locator} editor
 * @returns {Promise<void>}
 */
async function commitRomanization(editor) {
  await editor.press("`");
  await commitWord(editor);
}

test("a click in the editor commits, then moves the caret", async ({
  page,
}) => {
  const editor = await open(page);
  await commitWord(editor);
  await editor.pressSequentially("tai");
  await editor.click({ position: { x: 4, y: 4 } });
  await expect(panel(page)).toBeHidden();
  // Committed after the click, it would land at the start.
  await expectText(editor, "台灣tai");
  // The caret left the end: text follows it.
  expect(await textAfterCaret(editor)).not.toBe("");
});

test("a click elsewhere commits before focus leaves", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("tai");
  await page.getByRole("heading", { level: 1 }).click();
  await expectText(editor, "tai");
  await expect(panel(page)).toBeHidden();
});

test("the auto-space swap survives the page's own write", async ({ page }) => {
  // trace: only romanization earns the space (`earns_auto_space`); `.` then
  // `swap_preceding_space`. A write of the page's own must not disarm it.
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await expectText(editor, "tâi-uân ");
  await editor.press(".");
  await expectText(editor, "tâi-uân. ");
});

test("the first idle Space after an auto space is swallowed, the second inserts", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await expectText(editor, "tâi-uân ");
  await editor.press(" ");
  await expectText(editor, "tâi-uân ");
  await editor.press(" ");
  await expectText(editor, "tâi-uân  ");
});

test("idle Space after an auto space consumes the arm so punctuation does not swap", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await expectText(editor, "tâi-uân ");
  await editor.press(" ");
  await expectText(editor, "tâi-uân ");
  await editor.press(".");
  await expectText(editor, "tâi-uân .");
});

test("leading-hyphen candidate click and Enter swallow auto space while Escape preserves it", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_SPACE });
  await editor.press("`");
  await editor.pressSequentially("tsiah8");
  await editor.press("Enter");
  await expectText(editor, "tsia̍h ");

  // Clicking a candidate in #panel selects it without triggering caretMoved();
  // pressing Enter then commits it and swallows the preceding auto space.
  await editor.pressSequentially("--ah");
  const cell = candidates(page).filter({ hasText: "--ah" }).first();
  await expect(cell).toBeVisible();
  await cell.click();
  await expect(cell).toHaveAttribute("aria-current", "true");
  await editor.press("Enter");
  await expectText(editor, "tsia̍h--ah ");

  // Raw Shift+Enter on `--ah` also swallows and re-arms.
  await editor.pressSequentially("--ah");
  await editor.press("Shift+Enter");
  await expectText(editor, "tsia̍h--ah--ah ");

  // Escape preserves the preceding space.
  await editor.pressSequentially("-");
  await editor.press("Escape");
  await expectText(editor, "tsia̍h--ah--ah ");
});

/**
 * The swap would delete the character before the caret, unseen.
 * @param {Locator} editor
 * @returns {Promise<void>}
 */
async function expectNothingLost(editor) {
  const typed = await textOf(editor);
  expect(typed.replace(/[.。]/, "")).toBe("tâi-uân ");
  expect(typed).toMatch(/[.。]/);
}

test("a click that moves the caret, then punctuation: no text is lost", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await editor.click({ position: { x: 4, y: 4 } });
  await editor.press(".");
  await expectNothingLost(editor);
});

test("a click that leaves the caret, then punctuation: no swap", async ({
  page,
}) => {
  // Caret and text compare equal here: only `pointerdown` disarms the swap.
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await page.getByRole("heading", { level: 1 }).click();
  // Enter in the title hands the focus back, the caret where it was.
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect(editor).toBeFocused();
  await editor.press(".");
  await expectText(editor, /^tâi-uân [.。]/);
});

test("a text change under a still caret, then punctuation: no swap", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  // A write the engine did not make: the editor's own, past `Surface`.
  await editor.evaluate((element) => {
    const host =
      /** @type {HTMLElement & { taigiEditor: { deleteBefore(n: number): void, insertText(s: string): boolean } }} */ (
        element
      );
    host.taigiEditor.deleteBefore(1);
    host.taigiEditor.insertText("x");
  });
  await editor.press(".");
  await expectText(editor, /^tâi-uânx[.。]/);
});

test("an arrow key, then punctuation: no text is lost", async ({ page }) => {
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await editor.press("ArrowLeft");
  await editor.press(".");
  await expectNothingLost(editor);
});

test("a caret moved by script, then punctuation: no text is lost", async ({
  page,
}) => {
  // No key or pointer announces this one: only the comparison at the next key
  // sees it.
  const editor = await open(page, { settings: AUTO_SPACE });
  await commitRomanization(editor);
  await caretTo(editor, 3);
  await editor.press(".");
  await expectNothingLost(editor);
});

test("a commit replaces the selection", async ({ page }) => {
  const editor = await open(page);
  await commitWord(editor);
  await commitWord(editor);
  await expectText(editor, "台灣台灣");
  await select(editor, "台灣");
  await commitWord(editor);
  await expectText(editor, "台灣台灣");
  await editor.press("ControlOrMeta+a");
  await editor.pressSequentially("tai");
  await editor.press("q");
  await expectNotText(editor, /台灣/);
});

test("the panel follows the caret and the scroll", async ({ page }) => {
  // The editor takes the window's room left over: a tall window gives the
  // list room below the caret at both scroll positions.
  await page.setViewportSize({ width: 1280, height: 1000 });
  const editor = await open(page);
  await editor.fill("\n".repeat(60));
  await caretTo(editor, 30);
  await editor.pressSequentially("tai");
  /** @param {number} position */
  const scrollTo = (position) =>
    editor.evaluate(async (element, top) => {
      element.scrollTop = top;
      await new Promise(requestAnimationFrame);
      await new Promise(requestAnimationFrame);
    }, position);
  const panelTop = () =>
    panel(page).evaluate(
      (element) => /** @type {HTMLElement} */ (element).offsetTop,
    );
  // The caret's line 60px, then 110px, down the box.
  const line = await editor.evaluate((element) => {
    // The character before the caret: a collapsed range there has no box.
    const selection = getSelection();
    if (!selection?.anchorNode) {
      throw new Error("no selection anchor");
    }
    const { anchorNode, anchorOffset } = selection;
    const probe = document.createRange();
    probe.setStart(anchorNode, anchorOffset - 1);
    probe.setEnd(anchorNode, anchorOffset);
    const { top } = probe.getClientRects()[0];
    return top - element.getBoundingClientRect().top + element.scrollTop;
  });
  await scrollTo(line - 60);
  const before = await panelTop();
  await scrollTo(line - 110);
  expect(await panelTop()).toBe(before + 50);
});

test("the panel moves along the line as text is committed", async ({
  page,
}) => {
  const editor = await open(page);
  await editor.pressSequentially("tai");
  const left = () =>
    panel(page).evaluate(
      (element) => /** @type {HTMLElement} */ (element).offsetLeft,
    );
  const start = await left();
  await editor.press("Enter");
  await editor.pressSequentially("tai");
  expect(await left()).toBeGreaterThan(start);
});

test("a refused write says what it could not write", async ({ page }) => {
  const editor = await open(page);
  await editor.evaluate((element) => {
    /** @type {HTMLElement & { taigiEditor: { insertText(s: string): boolean } }} */ (
      element
    ).taigiEditor.insertText = () => false;
  });
  await commitWord(editor);
  await expect(page.locator("#message")).toContainText("台灣");
  await expect(panel(page)).toBeHidden();
});

test("a Shift-click is no tap", async ({ page }) => {
  const editor = await open(page);
  await page.keyboard.down("Shift");
  await editor.click({ position: { x: 4, y: 4 } });
  await page.keyboard.up("Shift");
  // Still composing: a tap would have handed the key to the page.
  await editor.pressSequentially("a");
  await expect(preedit(page)).toContainText("a");
});

test("a Shift held across the window losing focus is no tap", async ({
  page,
}) => {
  const editor = await open(page);
  await page.keyboard.down("Shift");
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await page.keyboard.up("Shift");
  await expect(editor).toBeFocused();
  await editor.pressSequentially("a");
  await expect(preedit(page)).toContainText("a");
});

test("the window losing focus writes nothing", async ({ page }) => {
  const editor = await open(page);
  await editor.pressSequentially("tai");
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await expectText(editor, "");
  await expect(preedit(page)).toContainText("tai");
  await editor.pressSequentially("uan");
  await expect(preedit(page)).toContainText("taiuan");
});
