// The format bubble over a selection: bold, italic, quote and link as Markdown
// markers, the Command / Control shortcuts, Save's HTML reading them, and the
// same formats typed as Markdown.

import { expect, test } from "@playwright/test";
import {
  commitWord,
  emptyBox,
  expectText,
  open,
  preedit,
  saveAs,
  seedText,
  select,
  selected,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Locator} Locator */
/** @typedef {import("@playwright/test").Page} Page */

const TEXT = "我欲去台北揣朋友";

/** @param {Page} page */
const bubble = (page) => page.locator("#format-bubble");
/**
 * @param {Page} page
 * @param {string} kind
 */
const button = (page, kind) =>
  page.locator(`#format-bubble button[data-markup="${kind}"]`);

/**
 * The page with `TEXT` stored by a past visit, its undo history empty (WebKit
 * folds consecutive edits into one undo step).
 * @param {Page} page
 * @returns {Promise<Locator>}
 */
async function openWithText(page) {
  await seedText(page, TEXT);
  const editor = await open(page, { intro: true });
  await expectText(editor, TEXT);
  return editor;
}

test("a selection shows the bubble inside the editor, and bold toggles", async ({
  page,
}) => {
  const editor = await openWithText(page);
  await expect(bubble(page)).toBeHidden();
  await select(editor, "台北");
  await expect(bubble(page)).toBeVisible();
  const box = await bubble(page).boundingBox();
  const area = await page.locator("#editor").boundingBox();
  expect(box).not.toBeNull();
  expect(area).not.toBeNull();
  const b = /** @type {NonNullable<typeof box>} */ (box);
  const a = /** @type {NonNullable<typeof area>} */ (area);
  expect(b.x).toBeGreaterThanOrEqual(a.x);
  expect(b.y).toBeGreaterThanOrEqual(a.y);
  expect(b.x + b.width).toBeLessThanOrEqual(a.x + a.width + 1);

  await button(page, "bold").click();
  await expectText(editor, "我欲去**台北**揣朋友");
  expect(await selected(editor)).toBe("台北");
  await expect(editor).toBeFocused();
  await expect(bubble(page)).toBeVisible();

  await button(page, "bold").click();
  await expectText(editor, TEXT);
});

test("one undo takes a format back", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await button(page, "italic").click();
  await expectText(editor, "我欲去*台北*揣朋友");
  await editor.press("ControlOrMeta+z");
  await expectText(editor, TEXT);
});

test("quote marks the paragraph", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await button(page, "quote").click();
  await expectText(editor, `> ${TEXT}`);
});

test("Command or Control + B and I format the selection", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "朋友");
  await editor.press("ControlOrMeta+b");
  await expectText(editor, "我欲去台北揣**朋友**");
  await editor.press("ControlOrMeta+i");
  await expectText(editor, "我欲去台北揣***朋友***");
});

test("with nothing selected the shortcut does nothing to the text", async ({
  page,
}) => {
  const editor = await openWithText(page);
  await editor.press("ControlOrMeta+b");
  await expectText(editor, TEXT);
});

test("the link field takes a URL with slashes and writes the link", async ({
  page,
}) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await editor.press("ControlOrMeta+k");
  const url = page.locator("#format-bubble input");
  await expect(url).toBeFocused();
  await expect(button(page, "bold")).toBeHidden();
  await url.pressSequentially("taigikeyboard.tw/a/b");
  await expect(url).toHaveValue("taigikeyboard.tw/a/b");
  await url.press("Enter");
  await expectText(editor, "我欲去[台北](https://taigikeyboard.tw/a/b)揣朋友");
  await expect(editor).toBeFocused();
  expect(await selected(editor)).toBe("台北");

  // On the link, the field holds its URL; emptied, it takes the link off.
  await button(page, "link").click();
  await expect(url).toHaveValue("https://taigikeyboard.tw/a/b");
  await url.fill("");
  await url.press("Enter");
  await expectText(editor, TEXT);
});

test("Escape leaves the link field with the text as it was", async ({
  page,
}) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await button(page, "link").click();
  await page.locator("#format-bubble input").press("Escape");
  await expect(editor).toBeFocused();
  await expectText(editor, TEXT);
  expect(await selected(editor)).toBe("台北");
  await expect(button(page, "bold")).toBeVisible();
});

test("a composition hides the bubble", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await expect(bubble(page)).toBeVisible();
  await editor.press("t");
  await expect(preedit(page)).not.toBeEmpty();
  await expect(bubble(page)).toBeHidden();
});

test("Save's HTML reads the markers", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await button(page, "bold").click();
  await expectText(editor, "我欲去**台北**揣朋友");
  const { text } = await saveAs(page, "html");
  expect(text).toContain("<p>我欲去<strong>台北</strong>揣朋友</p>");
});

test("headings, lists and underline from the bubble", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await button(page, "h2").click();
  await expectText(editor, `## ${TEXT}`);
  await button(page, "bulletList").click();
  await expectText(editor, `- ${TEXT}`);
  await button(page, "numberedList").click();
  await expectText(editor, `1. ${TEXT}`);
  await button(page, "numberedList").click();
  await expectText(editor, TEXT);
  await select(editor, "台北");
  await button(page, "underline").click();
  await expectText(editor, "我欲去<u>台北</u>揣朋友");
});

test("a click on the bubble's padding keeps it and the selection", async ({
  page,
}) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  // The left padding, halfway down: clear of the rounded corner.
  await bubble(page).click({ position: { x: 2, y: 20 } });
  await expect(bubble(page)).toBeVisible();
  await expect(editor).toBeFocused();
  expect(await selected(editor)).toBe("台北");
});

test("the link button again closes the URL field", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await button(page, "link").click();
  await expect(page.locator("#format-bubble input")).toBeVisible();
  await button(page, "link").click();
  await expect(page.locator("#format-bubble input")).toBeHidden();
  await expect(editor).toBeFocused();
  await expectText(editor, TEXT);
});

test("typing hides the bubble", async ({ page }) => {
  const editor = await openWithText(page);
  await select(editor, "台北");
  await expect(bubble(page)).toBeVisible();
  await editor.press("Backspace");
  await expect(bubble(page)).toBeHidden();
});

/**
 * The page with an empty text, in English mode: the keys reach the editor as
 * typed, half-width.
 * @param {Page} page
 * @returns {Promise<Locator>}
 */
async function openInEnglish(page) {
  const editor = await open(page);
  await editor.press("Shift");
  return editor;
}

test("a block's Markdown marker and a space turn the line into that block", async ({
  page,
}) => {
  const editor = await openInEnglish(page);
  for (const [keys, markdown] of [
    ["# Title", "# Title"],
    ["### Title", "### Title"],
    ["> said", "> said"],
    ["- item", "- item"],
    ["3. item", "3. item"],
  ]) {
    await emptyBox(editor);
    await editor.pressSequentially(keys);
    await expectText(editor, markdown);
  }
  // No block of the format bubble's: the marker stays text.
  await emptyBox(editor);
  await editor.pressSequentially("#### x");
  await expectText(editor, "#### x");
});

test("an inline Markdown span turns into its format as it closes", async ({
  page,
}) => {
  const editor = await openInEnglish(page);
  // What is typed after the span is not formatted.
  await editor.pressSequentially("a **b** *c* ***d*** <u>e</u> f");
  await expectText(editor, "a **b** *c* ***d*** <u>e</u> f");
  await emptyBox(editor);
  await editor.pressSequentially("see [here](taigikeyboard.tw) now");
  await expectText(editor, "see [here](https://taigikeyboard.tw) now");
});

test("one undo brings the Markdown markers back as text", async ({ page }) => {
  const editor = await openInEnglish(page);
  await editor.pressSequentially("**b**");
  await expectText(editor, "**b**");
  await editor.press("ControlOrMeta+z");
  await expectText(editor, "\\*\\*b\\*\\*");
});

test("Backspace joining a line to literal markers formats nothing", async ({
  page,
}) => {
  const editor = await openInEnglish(page);
  await editor.pressSequentially("**b**");
  await expectText(editor, "**b**");
  await editor.press("ControlOrMeta+z");
  await expectText(editor, "\\*\\*b\\*\\*");
  await editor.press("Enter");
  await editor.pressSequentially("x");
  await expectText(editor, "\\*\\*b\\*\\*\n\nx");
  await select(editor, "x", { collapse: true });
  await editor.press("Backspace");
  await expectText(editor, "\\*\\*b\\*\\*x");
});

test("pasted Markdown stays text", async ({ page }) => {
  const editor = await openInEnglish(page);
  // A made event: the system clipboard is shared by tests run in parallel.
  await editor.evaluate((element) => {
    const data = new DataTransfer();
    data.setData("text/plain", "a **b**");
    const event = new ClipboardEvent("paste", {
      bubbles: true,
      cancelable: true,
    });
    Object.defineProperty(event, "clipboardData", { value: data });
    element.dispatchEvent(event);
  });
  await expectText(editor, "a \\*\\*b\\*\\*");
  // Typing goes on converting.
  await editor.pressSequentially(" *c*");
  await expectText(editor, "a \\*\\*b\\*\\* *c*");
});

test("Taigi mode's full-width ＃ and ＊ format as their Markdown twins", async ({
  page,
}) => {
  const editor = await open(page);
  // trace: the engine commits `#` as `＃` and `*` as `＊` in Taigi mode.
  await editor.pressSequentially("# ");
  await commitWord(editor);
  await expectText(editor, "# 台灣");
  await editor.press("Enter");
  await editor.pressSequentially("**");
  await commitWord(editor);
  await editor.pressSequentially("**");
  await expectText(editor, "# 台灣\n\n**台灣**");
});
