// The page as ZenPen's writing surface: the intro text an empty box opens on,
// the text that survives a reload, the editable title the engine types into,
// and Save's three formats.

import { expect, test } from "@playwright/test";
import {
  candidates,
  expectState,
  expectText,
  open,
  preedit,
  saveAs,
  textAfterCaret,
} from "./helpers.mjs";

const TITLE = "台語齒盤簿仔紙";

test("an empty box opens on the intro, caret at its end", async ({ page }) => {
  const editor = await open(page, { intro: true });
  // trace: web.intro en, the browser's locale.
  await expectText(editor, /^TaigiKeyboard is a free/);
  expect(await textAfterCaret(editor)).toBe("");
  await editor.press("Backspace");
  await editor.press("Backspace");
  // trace: web.intro en ends on the signature "Bîn-hiân".
  await expectText(editor, /Bîn-hi$/);
});

test("an emptied box opens on the intro again", async ({ page }) => {
  const editor = await open(page, { intro: true });
  await editor.press("ControlOrMeta+a");
  await editor.press("Backspace");
  await expectText(editor, "");
  await page.reload();
  await expectText(editor, /^TaigiKeyboard is a free/);
});

test("the text survives a reload", async ({ page }) => {
  const editor = await open(page, { ready: false });
  await page.keyboard.insertText("台灣\n\nhó");
  await page.reload();
  await expectText(editor, "台灣\n\nhó");
  // Writing goes on where it stopped.
  await expect.poll(() => textAfterCaret(editor)).toBe("");
});

test("a tab opened earlier takes the text another tab saved", async ({
  page,
  context,
}) => {
  await open(page, { ready: false });
  const other = await context.newPage();
  await other.goto("/index.html");
  await expect(other.locator("#text")).toHaveAttribute(
    "contenteditable",
    "true",
  );
  await other.locator("#text").fill("台灣");
  await expectText(page.locator("#text"), "台灣");
});

test("the title is edited in place and kept", async ({ page }) => {
  const editor = await open(page, { ready: false });
  const title = page.locator("#title");
  await expect(title).toHaveText(TITLE);
  await title.click();
  await page.keyboard.press("ControlOrMeta+a");
  // English mode: the keys reach the title as typed.
  await page.keyboard.press("Shift");
  await page.keyboard.type("Lâu-bî");
  // One line: Enter moves on to the text.
  await page.keyboard.press("Enter");
  await expect(editor).toBeFocused();
  await expect(title).toHaveText("Lâu-bî");
  await page.reload();
  await expect(title).toHaveText("Lâu-bî");
});

test("the engine composes in the title, and Enter commits there", async ({
  page,
}) => {
  const editor = await open(page);
  const title = page.locator("#title");
  await title.click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("taiuan");
  await expect(preedit(page)).toContainText("taiuan");
  await expect(candidates(page).first()).toBeVisible();
  // The composition sits on the title's line, not under it in the text.
  const line = await title.boundingBox();
  const drawn = await preedit(page).boundingBox();
  expect(line).not.toBeNull();
  expect(drawn).not.toBeNull();
  const t = /** @type {NonNullable<typeof line>} */ (line);
  const d = /** @type {NonNullable<typeof drawn>} */ (drawn);
  expect(d.y).toBeGreaterThanOrEqual(t.y - 1);
  expect(d.y).toBeLessThan(t.y + t.height);
  // trace: helpers.mjs commitWord, "taiuan" + Enter → 台灣.
  await page.keyboard.press("Enter");
  await expect(title).toHaveText("台灣");
  await expect(title).toBeFocused();
  await expect(preedit(page)).toBeEmpty();
  await expectText(editor, "");
  // With no composition, Enter moves on to the text.
  await page.keyboard.press("Enter");
  await expect(editor).toBeFocused();
  await page.reload();
  await expect(title).toHaveText("台灣");
});

test("Backspace in the title goes through its composition", async ({
  page,
}) => {
  await open(page);
  const title = page.locator("#title");
  await title.click();
  await page.keyboard.press("End");
  await page.keyboard.type("ta");
  await expect(preedit(page)).toContainText("ta");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await expect(preedit(page)).toBeEmpty();
  await expect(title).toHaveText(TITLE);
  // No composition: Backspace is the title's own.
  await page.keyboard.press("Backspace");
  await expect(title).toHaveText(TITLE.slice(0, -1));
});

test("the composition stays on an emptied title's line", async ({ page }) => {
  await open(page);
  const title = page.locator("#title");
  await title.click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("Backspace");
  await expect(title).toHaveText("");
  await page.keyboard.type("taiuan");
  await expect(preedit(page)).toContainText("taiuan");
  const line = await title.boundingBox();
  const drawn = await preedit(page).boundingBox();
  const t = /** @type {NonNullable<typeof line>} */ (line);
  const d = /** @type {NonNullable<typeof drawn>} */ (drawn);
  // Inside the title's one line, not half a line down over the text.
  expect(d.y).toBeGreaterThanOrEqual(t.y - 1);
  expect(d.y + d.height).toBeLessThanOrEqual(t.y + t.height + 1);
});

test("an auto space at the title's end is a plain space", async ({ page }) => {
  await open(page, {
    settings: { candidateDisplayMode: "romanOnly", autoSpaceEnabled: true },
  });
  const title = page.locator("#title");
  await title.click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("taiuan");
  await page.keyboard.press("Enter");
  // trace: roman-only "taiuan" + Enter → "tâi-uân", then the auto space.
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem("taigi.title")))
    .toBe("tâi-uân ");
});

test("an emptied title opens on the default one", async ({ page }) => {
  await open(page, { ready: false });
  const title = page.locator("#title");
  await title.click();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("Backspace");
  await expect(title).toHaveText("");
  await page.reload();
  await expect(title).toHaveText(TITLE);
});

for (const [format, extension, expected] of [
  ["markdown", "md", `# ${TITLE}\n\n台灣\n\n<b>`],
  ["text", "txt", `${TITLE}\n\n台灣\n\n<b>`],
  ["html", "html", `<h1>${TITLE}</h1>\n<p>台灣</p>\n<p>&lt;b&gt;</p>`],
]) {
  test(`Save as ${format}: the title, then the text`, async ({ page }) => {
    await open(page, { ready: false });
    await page.keyboard.insertText("台灣\n\n<b>");
    const { name, text } = await saveAs(page, format);
    expect(name).toBe(`${TITLE}.${extension}`);
    expect(text).toContain(expected);
  });
}

test("a text the textarea stored reads as plain text, markers and all", async ({
  page,
}) => {
  await page.addInitScript(() => {
    if (sessionStorage.getItem("test.seeded") === null) {
      sessionStorage.setItem("test.seeded", "");
      localStorage.setItem("taigi.text", "1. 一\n*二* # 三\n\n- 四");
    }
  });
  const editor = await open(page, { intro: true });
  await expect(editor).toHaveText(/1\. 一\s*\*二\* # 三\s*- 四/);
  await expect(editor.locator("ol, ul, em, strong")).toHaveCount(0);
  // The old key is left as it was.
  expect(await page.evaluate(() => localStorage.getItem("taigi.text"))).toBe(
    "1. 一\n*二* # 三\n\n- 四",
  );
});

test("Delete Learning Records clears learned picks but keeps text and custom words", async ({
  page,
}) => {
  const RAW = "kausiu";
  const DEFAULT_TOP = "教授";
  const PICKED = "狗岫";
  const CUSTOM_RAW = "tsitesu";
  const CUSTOM_ROMAN = "tsit-e-su";
  const CUSTOM_HANJI = "自訂詞";

  /** @param {import("@playwright/test").Page} target */
  const topCell = (target) =>
    candidates(target)
      .filter({ has: target.locator(".index", { hasText: /^.+$/ }) })
      .first()
      .locator(".text");

  /**
   * @param {import("@playwright/test").Locator} targetEditor
   * @param {string} raw
   * @param {string} hanji
   */
  const expectTop = async (targetEditor, raw, hanji) => {
    await expect(async () => {
      await targetEditor.pressSequentially(raw);
      try {
        await expect(topCell(page)).toHaveText(hanji, { timeout: 500 });
      } finally {
        await targetEditor.press("Escape");
      }
    }).toPass();
  };

  /** @returns {Promise<string>} */
  const snapshotDigest = () =>
    page.evaluate(async () => {
      const { readSnapshot } = await import("./learning.js");
      const files = (await readSnapshot()) ?? {};
      return JSON.stringify(
        Object.keys(files)
          .sort()
          .map((name) => [name, Array.from(files[name])]),
      );
    });

  // Seed a custom word through the dev page (shares IndexedDB on the same origin).
  await page.goto("/dev.html");
  await expectState(page, "ready");
  await page.locator("#sidebar-toggle").click();
  await expect(page.locator("#custom-roman")).toBeEnabled();
  await page.locator("#custom-roman").fill(CUSTOM_ROMAN);
  await page.locator("#custom-hanji").fill(CUSTOM_HANJI);
  await page.locator("#custom-save").click();
  await expect(page.locator("#custom-list")).toContainText(CUSTOM_HANJI);
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const { readSnapshot } = await import("./learning.js");
        return Object.keys((await readSnapshot()) ?? {}).length;
      }),
    )
    .toBe(4);

  const editor = await open(page);
  await expectTop(editor, RAW, DEFAULT_TOP);
  await expectTop(editor, CUSTOM_RAW, CUSTOM_HANJI);

  // Pick a lower-ranked candidate three times so learning ranks it first.
  for (let round = 0; round < 3; round += 1) {
    await editor.pressSequentially(RAW);
    await candidates(page).filter({ hasText: PICKED }).first().click();
    await editor.press("Enter");
  }
  await expectText(editor, PICKED.repeat(3));
  await expectTop(editor, RAW, PICKED);

  const beforeClear = await snapshotDigest();
  const clearButton = page.locator("#clear-learning");
  // trace: web.clearLearningRecords / web.learningRecordsCleared en (browser locale).
  await expect(clearButton).toHaveText("Delete Learning Records");
  await clearButton.click();
  await expect(page.locator("#mode-flash")).toBeVisible();
  await expect(page.locator("#mode-flash")).toHaveText(
    "Learning records deleted",
  );
  await expect.poll(snapshotDigest).not.toBe(beforeClear);

  // Learning is gone, while editor text and custom words remain.
  await expectText(editor, PICKED.repeat(3));
  await expectTop(editor, RAW, DEFAULT_TOP);
  await expectTop(editor, CUSTOM_RAW, CUSTOM_HANJI);

  // The cleared learning state is persisted in IndexedDB across reloads.
  await page.reload();
  await expectState(page, "ready");
  await expectText(editor, PICKED.repeat(3));
  await expectTop(editor, RAW, DEFAULT_TOP);
  await expectTop(editor, CUSTOM_RAW, CUSTOM_HANJI);
});
