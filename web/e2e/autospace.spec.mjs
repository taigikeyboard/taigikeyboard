// Auto-space revamp Phase 3 (#1429) boundary coverage on the web page:
// 4 cascade states, in-word Han-Lo formatting across Syllable Separator values,
// look-behind prepend (combining marks, supplementary-plane Hanji, blocks,
// inline formatting, selections), look-ahead suppression (ASCII space, NBSP,
// attaching punctuation, vs line breaks and opening brackets), strict NBSP
// swallow guards, and TPS exemption (D5).

import { expect, test } from "@playwright/test";

import {
  candidates,
  caretTo,
  commitWord,
  expectText,
  open,
  select,
  textOf,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Locator} Locator */
/** @typedef {import("@playwright/test").Page} Page */

const AUTO_ON = { autoSpaceEnabled: true };
const HAN_LO_ON = { autoSpaceEnabled: true, hanLoAutoSpaceEnabled: true };
const IN_WORD_ON = {
  autoSpaceEnabled: true,
  hanLoAutoSpaceEnabled: true,
  hanLoInWordHyphenEnabled: true,
  hanLoMixedEnabled: true,
};

/**
 * Inserts raw text straight into the editor state without Markdown parsing, so
 * NBSP, decomposed combining marks, and supplementary-plane Hanji stay exact.
 * @param {Locator} editor
 * @param {string} value
 */
async function seedRaw(editor, value) {
  await editor.evaluate((element, text) => {
    const host =
      /** @type {HTMLElement & { taigiEditor: { setMarkdown(md: string): void, insertText(s: string): boolean, focus(): void } }} */ (
        element
      );
    host.taigiEditor.setMarkdown("");
    host.taigiEditor.focus();
    host.taigiEditor.insertText(text);
  }, value);
  await editor.evaluate(
    () =>
      new Promise((resolve) =>
        requestAnimationFrame(() => setTimeout(resolve)),
      ),
  );
}

/**
 * Commits the top candidate for `raw`.
 * @param {Locator} editor
 * @param {string} raw
 */
async function commitRaw(editor, raw) {
  await editor.pressSequentially(raw);
  await editor.press("Enter");
}

/**
 * Picks the candidate cell whose text matches `text` and commits it.
 * @param {Page} page
 * @param {Locator} editor
 * @param {string} raw
 * @param {string} text
 */
async function commitCandidate(page, editor, raw, text) {
  await editor.pressSequentially(raw);
  const cell = candidates(page)
    .filter({
      has: page.locator(".text", { hasText: new RegExp(`^${text}$`) }),
    })
    .first();
  await expect(cell).toBeVisible();
  await cell.click();
  await expect(cell).toHaveAttribute("aria-current", "true");
  await editor.press("Enter");
}

test("cascade (OFF, *, *) inserts no romanization or Han-Lo spaces", async ({
  page,
}) => {
  const editor = await open(page, {
    settings: {
      autoSpaceEnabled: false,
      hanLoAutoSpaceEnabled: true,
      hanLoInWordHyphenEnabled: true,
    },
  });
  await editor.press("`");
  await commitWord(editor);
  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "tâi-uân台灣");
});

test("cascade (ON, OFF, *) swallows RomanSpace before Hanji, keeps it before Roman and for brackets", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_ON });
  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "tâi-uân ");

  // RomanSpace + Roman keeps the separating space.
  await commitRaw(editor, "gua2");
  await expectText(editor, "tâi-uân guá ");

  // RomanSpace + Hanji swallows the trailing space when Han-Lo is OFF.
  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "tâi-uân guá台灣");

  // Annotate in Brackets (`BracketSpace`) keeps its trailing space before plain Hanji.
  await page.locator('input[name="outputBothScripts"]').check();
  await editor.focus();
  await commitWord(editor);
  await page.locator('input[name="outputBothScripts"]').uncheck();
  await editor.focus();
  await commitWord(editor);
  await expectText(editor, "tâi-uân guá台灣台灣 (tâi-uân) 台灣");
});

test("cascade (ON, ON, OFF) keeps inter-word Han-Lo spaces in both directions", async ({
  page,
}) => {
  const editor = await open(page, { settings: HAN_LO_ON });
  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "tâi-uân ");

  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "tâi-uân 台灣");

  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "tâi-uân 台灣 tâi-uân ");
});

test("in-word Han-Lo follows cascade and Syllable Separator while inter-commit stays spaced", async ({
  page,
}) => {
  // (ON, ON, OFF) + hyphen: in-word uses space.
  const editor = await open(page, {
    settings: { ...IN_WORD_ON, hanLoInWordHyphenEnabled: false },
  });
  await commitCandidate(page, editor, "siann2mih", "啥 mih");
  await expectText(editor, "啥 mih ");

  // (ON, ON, ON) + hyphen: in-word uses hyphen; inter-commit stays spaced.
  await page.locator('input[name="hanLoInWordHyphenEnabled"]').check();
  await editor.focus();
  await commitCandidate(page, editor, "siann2mih", "啥-mih");
  await expectText(editor, "啥 mih 啥-mih ");

  await commitWord(editor);
  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "啥 mih 啥-mih 台灣 tâi-uân ");

  // (ON, ON, ON) + space (return to Hanji-first so Han-Lo mixed rows appear).
  await editor.press("`");
  await page.locator('select[name="syllableSeparator"]').selectOption("space");
  await editor.focus();
  await commitCandidate(page, editor, "siann2mih", "啥 mih");
  await expectText(editor, "啥 mih 啥-mih 台灣 tâi-uân 啥 mih ");

  // (ON, ON, ON) + none.
  await page.locator('select[name="syllableSeparator"]').selectOption("none");
  await editor.focus();
  await commitCandidate(page, editor, "siann2mih", "啥mih");
  await expectText(editor, "啥 mih 啥-mih 台灣 tâi-uân 啥 mih 啥mih ");
});

test("look-behind prepends on Hanji, combining-mark Latin, and supplementary-plane Hanji only across scripts", async ({
  page,
}) => {
  const editor = await open(page, { settings: HAN_LO_ON });

  // Hanji| + Roman.
  await seedRaw(editor, "我");
  await editor.press("`");
  await commitRaw(editor, "gua2");
  await expectText(editor, "我 guá ");

  // Supplementary-plane Hanji| + Roman.
  await seedRaw(editor, "𣍐");
  await commitRaw(editor, "bai2");
  await expectText(editor, "𣍐 bái ");

  // Latin| + Roman never prepends.
  await seedRaw(editor, "guá");
  await commitWord(editor);
  await expectText(editor, "guátâi-uân ");

  // Latin (including decomposed combining marks)| + Hanji prepends.
  await editor.press("`");
  for (const prefix of ["guá", "m\u0304", "bô\u0358", "a\u030d"]) {
    await seedRaw(editor, prefix);
    await commitWord(editor);
    await expectText(editor, `${prefix} 台灣`);
  }
});

test("look-behind respects block boundaries, inline formatting, and non-collapsed selections", async ({
  page,
}) => {
  const editor = await open(page, { settings: HAN_LO_ON });

  // Paragraph 1 ends in Hanji; start of paragraph 2 gets no leading space.
  await commitWord(editor);
  await expectText(editor, "台灣");
  await editor.press("Enter");
  await editor.press("`");
  await commitWord(editor);
  await expectText(editor, "台灣\n\ntâi-uân ");

  // Inline bold Hanji followed immediately by Roman prepends a space.
  await editor.evaluate((element) => {
    /** @type {HTMLElement & { taigiEditor: { setMarkdown(md: string): void, focus(): void } }} */ (
      element
    ).taigiEditor.setMarkdown("**我**");
  });
  await caretTo(editor, 1);
  await commitRaw(editor, "gua2");
  await expectText(editor, "**我** guá ");

  // Replacing a non-collapsed selection inserts cleanly without bogus prepend or swallow.
  await seedRaw(editor, "我target");
  await select(editor, "target");
  await commitRaw(editor, "gua2");
  await expectText(editor, "我guá ");
});

test("look-ahead suppresses trailing space before whitespace, NBSP, and attaching punctuation, not newline or (", async ({
  page,
}) => {
  const editor = await open(page, { settings: HAN_LO_ON });
  await editor.press("`");

  for (const after of [" 台灣", "\u00a0台灣", ",x", "，x", "。x"]) {
    await seedRaw(editor, after);
    await caretTo(editor, 0);
    await commitWord(editor);
    await expectText(editor, `tâi-uân${after}`);
  }

  // Soft line break keeps trailing space.
  await seedRaw(editor, "\n台灣");
  await caretTo(editor, 0);
  await commitWord(editor);
  await expectText(editor, "tâi-uân \n台灣");

  // Opening parenthesis keeps trailing space.
  await seedRaw(editor, "(x)");
  await caretTo(editor, 0);
  await commitWord(editor);
  await expectText(editor, "tâi-uân (x)");
});

test("pre-existing NBSP before the caret is preserved across punctuation, Space, hyphen, and Hanji", async ({
  page,
}) => {
  // Note: seeding text directly triggers foreign-change disarming, so this
  // verifies end-to-end NBSP preservation in Lexical; armed-state strict
  // `\u00A0` refusal without disarming is covered in `taigi-web`'s
  // `host_cursor_guards_destructive_swallows_and_disarm` and `smoke.test.mjs`.
  const editor = await open(page, { settings: AUTO_ON });
  await editor.press("`");

  await seedRaw(editor, "tâi-uân\u00a0");
  await editor.press(".");
  await expectText(editor, "tâi-uân\u00a0.");

  await seedRaw(editor, "tâi-uân\u00a0");
  await editor.press(" ");
  await expectText(editor, "tâi-uân\u00a0 ");

  await seedRaw(editor, "tâi-uân\u00a0");
  await editor.pressSequentially("--ah");
  await editor.press("Shift+Enter");
  await expectText(editor, "tâi-uân\u00a0--ah ");

  // Hanji commit with Han-Lo OFF never deletes pre-existing NBSP.
  await editor.press("`");
  await seedRaw(editor, "tâi-uân\u00a0");
  await commitWord(editor);
  await expectText(editor, "tâi-uân\u00a0台灣");
  expect(await textOf(editor)).toContain("\u00a0");
});

test("TPS ignores all three auto-space switches", async ({ page }) => {
  const editor = await open(page, {
    settings: { ...IN_WORD_ON, inputMode: "tps" },
  });
  await seedRaw(editor, "tâi-uân ");
  await editor.pressSequentially("8");
  await editor.press("Shift+Enter");
  await expectText(editor, "tâi-uân ㄚ");
});

test("CommitThenPassThrough swallows preceding auto-space for leading-hyphen buffers without re-arming", async ({
  page,
}) => {
  const editor = await open(page, { settings: AUTO_ON });
  await editor.press("`");

  await commitRaw(editor, "gua2");
  await expectText(editor, "guá ");
  await editor.pressSequentially("-");
  await editor.press("Enter");
  await expectText(editor, "guá-\n\n");
  await editor.press(".");
  await expectText(editor, "guá-\n\n.");

  await seedRaw(editor, "");
  await commitRaw(editor, "gua2");
  await expectText(editor, "guá ");
  await editor.pressSequentially("--");
  await editor.press("Enter");
  await expectText(editor, "guá--\n\n");

  await seedRaw(editor, "");
  await commitRaw(editor, "gua2");
  await expectText(editor, "guá ");
  await editor.pressSequentially("-xyz");
  await editor.press("Enter");
  await expectText(editor, "guá-xyz\n\n");

  await seedRaw(editor, "");
  await commitRaw(editor, "gua2");
  await expectText(editor, "guá ");
  await editor.pressSequentially("-");
  await editor.press("ArrowLeft");
  await expectText(editor, "guá-");
});

test("page title probes host cursor for swap, Han-Lo look-behind/look-ahead, and CommitThenPassThrough", async ({
  page,
}) => {
  const exactTitle = (
    /** @type {import("@playwright/test").Locator} */ title,
  ) => title.evaluate((el) => el.textContent);
  const clearTitle = async (
    /** @type {import("@playwright/test").Locator} */ title,
  ) => {
    await title.click();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.press("Backspace");
    await expect.poll(() => exactTitle(title)).toBe("");
  };

  // Auto-Space ON, Han-Lo OFF: punctuation swap, Hanji swallow, and CommitThenPassThrough.
  await open(page, { settings: AUTO_ON });
  const title = page.locator("#title");
  await clearTitle(title);

  await page.keyboard.press("`");
  await commitRaw(title, "taiuan");
  await expect.poll(() => exactTitle(title)).toBe("tâi-uân ");
  await page.keyboard.press(".");
  await expect.poll(() => exactTitle(title)).toBe("tâi-uân. ");

  // RomanSpace + Hanji with Han-Lo OFF swallows the trailing space.
  await commitRaw(title, "gua2");
  await expect.poll(() => exactTitle(title)).toBe("tâi-uân. guá ");
  await page.keyboard.press("`");
  await commitWord(title);
  await expect.poll(() => exactTitle(title)).toBe("tâi-uân. guá台灣");

  // Leading-hyphen CommitThenPassThrough swallows the preceding space and
  // hands Enter to `keepTitle`, moving focus to `#editor`.
  await clearTitle(title);
  await page.keyboard.press("`");
  await commitRaw(title, "gua2");
  await expect.poll(() => exactTitle(title)).toBe("guá ");
  await page.keyboard.type("-");
  await page.keyboard.press("Enter");
  await expect.poll(() => exactTitle(title)).toBe("guá-");
  await expect(page.locator("#text")).toBeFocused();

  await clearTitle(title);
  await commitRaw(title, "gua2");
  await expect.poll(() => exactTitle(title)).toBe("guá ");
  await page.keyboard.type("-xyz");
  await page.keyboard.press("Enter");
  await expect.poll(() => exactTitle(title)).toBe("guá-xyz");
  await expect(page.locator("#text")).toBeFocused();

  // Han-Lo ON: look-behind prepends across Hanji→Roman and look-ahead suppresses before `,`.
  await open(page, { settings: HAN_LO_ON });
  await clearTitle(title);
  await commitWord(title);
  await expect.poll(() => exactTitle(title)).toBe("台灣");
  await page.keyboard.press("`");
  await commitRaw(title, "gua2");
  await expect.poll(() => exactTitle(title)).toBe("台灣 guá ");

  // Look-ahead before `,` suppresses trailing space.
  await clearTitle(title);
  await page.keyboard.insertText(",x");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  await commitRaw(title, "gua2");
  await expect.poll(() => exactTitle(title)).toBe("guá,x");
});

test("TitleField.batch coalesces commit and auto-space into one undo step", async ({
  page,
}) => {
  await open(page, { settings: AUTO_ON });
  const title = page.locator("#title");
  await title.click();
  const initial = await title.evaluate((el) => el.textContent ?? "");
  await page.keyboard.press("`");
  await commitRaw(title, "taiuan");
  await expect
    .poll(() => title.evaluate((el) => el.textContent))
    .toBe(`${initial}tâi-uân `);
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(() => title.evaluate((el) => el.textContent)).toBe(initial);
});

test("TPS mini-keyboard key press syncs host cursor and detects external caret moves", async ({
  page,
}) => {
  await open(page, {
    settings: {
      ...AUTO_ON,
      inputMode: "tps",
      tpsKeyboardShown: true,
    },
  });
  const editor = page.locator("#text");
  await seedRaw(editor, "abc");
  await caretTo(editor, 0);
  await page.locator('#tps-keyboard button[data-glyph="ㄍ"]').click();
  await page.locator('#tps-keyboard button[data-glyph="ㄨ"]').click();
  await page.locator('#tps-keyboard button[data-glyph="ㄚ"]').click();
  await page.locator('#tps-keyboard button[data-glyph="ˋ"]').click();
  await page.locator('#tps-keyboard button[data-shift="left"]').click();
  await editor.press("Enter");
  await expect.poll(() => textOf(editor)).toMatch(/^.+abc$/);
});

test("idle alphanumeric keys prepend Han-Lo space after Hanji without trailing auto-space", async ({
  page,
}) => {
  // Telex idle q/w after Hanji under HAN_LO_ON, followed by Hanji commit.
  const editor = await open(page, {
    settings: { ...HAN_LO_ON, toneInputScheme: "telex" },
  });
  await seedRaw(editor, "我");
  await editor.press("q");
  await editor.press("w");
  await expectText(editor, "我 qw");
  await commitWord(editor);
  await expectText(editor, "我 qw 台灣");

  // Standard idle digits after Hanji under HAN_LO_ON.
  const stdEditor = await open(page, { settings: HAN_LO_ON });
  await seedRaw(stdEditor, "我");
  await stdEditor.press("1");
  await stdEditor.press("0");
  await expectText(stdEditor, "我 10");
  await commitCandidate(page, stdEditor, "khoo", "箍");
  await expectText(stdEditor, "我 10 箍");

  // Digit before Hanji commit prepends space (100| + 箍 -> "100 箍").
  await seedRaw(stdEditor, "100");
  await commitCandidate(page, stdEditor, "khoo", "箍");
  await expectText(stdEditor, "100 箍");

  // Digit before Roman commit prepends under Switch 1 (100| + guá -> "100 guá ").
  await seedRaw(stdEditor, "100");
  await stdEditor.press("`");
  await commitRaw(stdEditor, "gua2");
  await expectText(stdEditor, "100 guá ");

  // Under AUTO_ON (Han-Lo OFF), idle digits, Telex tone keys, and digit-before-Hanji stay adjacent;
  // digit-before-Roman commits still prepend.
  const offEditor = await open(page, {
    settings: { ...AUTO_ON, toneInputScheme: "telex" },
  });
  await seedRaw(offEditor, "我");
  await offEditor.press("q");
  await offEditor.press("w");
  await expectText(offEditor, "我qw");
  await seedRaw(offEditor, "我");
  await offEditor.press("1");
  await offEditor.press("0");
  await expectText(offEditor, "我10");
  await seedRaw(offEditor, "100");
  await commitCandidate(page, offEditor, "khoo", "箍");
  await expectText(offEditor, "100箍");
  const autoOnStdEditor = await open(page, { settings: AUTO_ON });
  await seedRaw(autoOnStdEditor, "100");
  await autoOnStdEditor.press("`");
  await commitRaw(autoOnStdEditor, "gua2");
  await expectText(autoOnStdEditor, "100 guá ");

  // Under ALL_OFF (OFF, *, *), digit-before-Roman commits do not prepend.
  const allOffEditor = await open(page, {
    settings: { autoSpaceEnabled: false },
  });
  await seedRaw(allOffEditor, "100");
  await allOffEditor.press("`");
  await commitRaw(allOffEditor, "gua2");
  await expectText(allOffEditor, "100guá");
});
