// Auto-space revamp Phase 3 (#1429) boundary coverage across browser-extension
// fields: `<input>`, `<textarea>`, Quill, Lexical, CodeMirror 6, and Slate.

import {
  A,
  commitWord,
  expect,
  openTyping,
  storeSettings,
  test,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Page} Page */

const FIELDS = `${A}/fields.html`;
const QUILL = `${A}/quill.html`;
const LEXICAL = `${A}/lexical.html`;
const CM6 = `${A}/codemirror6.html`;
const SLATE = `${A}/slate.html`;

const AUTO_ON = { autoSpaceEnabled: true };
const HAN_LO_ON = { autoSpaceEnabled: true, hanLoAutoSpaceEnabled: true };

for (const selector of ["#text", "#area"]) {
  test(`Han-Lo OFF swallows RomanSpace before Hanji in ${selector}`, async ({
    context,
    worker,
    page,
  }) => {
    await storeSettings(worker, AUTO_ON);
    const field = await openTyping(context, worker, page, FIELDS, selector);
    await page.keyboard.press("`");
    await commitWord(page);
    await expect(field).toHaveValue("tâi-uân ");
    await page.keyboard.press("`");
    await commitWord(page);
    await expect(field).toHaveValue("tâi-uân台灣");
  });

  test(`look-behind, look-ahead, NBSP guard, and selection work in ${selector}`, async ({
    context,
    worker,
    page,
  }) => {
    await storeSettings(worker, HAN_LO_ON);
    const field = await openTyping(context, worker, page, FIELDS, selector);

    // Hanji| + Roman and supplementary-plane Hanji| + Roman prepend a space.
    await field.fill("我");
    await field.evaluate((el) =>
      /** @type {HTMLInputElement | HTMLTextAreaElement} */ (
        el
      ).setSelectionRange(1, 1),
    );
    await page.keyboard.press("`");
    await commitWord(page);
    await expect(field).toHaveValue("我 tâi-uân ");

    await field.fill("𣍐");
    await field.evaluate((el) =>
      /** @type {HTMLInputElement | HTMLTextAreaElement} */ (
        el
      ).setSelectionRange(2, 2),
    );
    await commitWord(page);
    await expect(field).toHaveValue("𣍐 tâi-uân ");

    // Decomposed combining-mark Latin| + Hanji prepends a space.
    await page.keyboard.press("`");
    await field.fill("m\u0304");
    await field.evaluate((el) =>
      /** @type {HTMLInputElement | HTMLTextAreaElement} */ (
        el
      ).setSelectionRange(2, 2),
    );
    await commitWord(page);
    await expect(field).toHaveValue("m\u0304 台灣");

    // Look-ahead suppresses trailing space before ASCII space, NBSP, and `。`.
    await page.keyboard.press("`");
    for (const after of [" end", "\u00a0end", "。"]) {
      await field.fill(after);
      await field.evaluate((el) =>
        /** @type {HTMLInputElement | HTMLTextAreaElement} */ (
          el
        ).setSelectionRange(0, 0),
      );
      await commitWord(page);
      await expect(field).toHaveValue(`tâi-uân${after}`);
    }

    // Pre-existing NBSP after foreign document seed is never deleted.
    // (Armed-state strict `\u00A0` refusal is verified in `taigi-web` unit tests
    // and `smoke.test.mjs`.)
    await field.fill("tâi-uân\u00a0");
    await field.evaluate((el) =>
      /** @type {HTMLInputElement | HTMLTextAreaElement} */ (
        el
      ).setSelectionRange(8, 8),
    );
    await page.keyboard.press(".");
    await expect(field).toHaveValue("tâi-uân\u00a0.");

    // Non-collapsed selection replaces cleanly without prepend or swallow.
    await field.fill("我abcd");
    await field.evaluate((el) =>
      /** @type {HTMLInputElement | HTMLTextAreaElement} */ (
        el
      ).setSelectionRange(1, 5),
    );
    await commitWord(page);
    await expect(field).toHaveValue("我tâi-uân ");
  });
}

test("newline look-ahead keeps trailing space in textarea", async ({
  context,
  worker,
  page,
}) => {
  await storeSettings(worker, HAN_LO_ON);
  const field = await openTyping(context, worker, page, FIELDS, "#area");
  await field.fill("\nnext");
  await field.evaluate((el) =>
    /** @type {HTMLTextAreaElement} */ (el).setSelectionRange(0, 0),
  );
  await page.keyboard.press("`");
  await commitWord(page);
  await expect(field).toHaveValue("tâi-uân \nnext");
});

test("programmatic focus switch disarms auto-space before typing in another field", async ({
  context,
  worker,
  page,
}) => {
  await storeSettings(worker, AUTO_ON);
  const first = await openTyping(context, worker, page, FIELDS, "#text");
  const second = page.locator("#second");
  await second.fill("keep ");
  await first.click();
  await page.keyboard.press("`");
  await commitWord(page);
  await expect(first).toHaveValue("tâi-uân ");

  await page.evaluate(() => {
    const target = /** @type {HTMLInputElement | null} */ (
      document.getElementById("second")
    );
    target?.focus();
    target?.setSelectionRange(5, 5);
  });
  await page.keyboard.press(".");
  await expect(second).toHaveValue("keep .");
});

/**
 * Shared boundary suite for rich-text `contenteditable` editors.
 * @typedef {{
 *   name: string,
 *   url: string,
 *   selector: string,
 *   read: (page: Page) => Promise<string>,
 *   seedAt: (page: Page, value: string, caret: number) => Promise<void>,
 *   normalize?: (text: string) => string,
 * }} EditableHost
 */

/** @type {EditableHost[]} */
const EDITABLE_HOSTS = [
  {
    name: "Quill",
    url: QUILL,
    selector: ".ql-editor",
    read: (page) => page.evaluate(() => window.quill.getText()),
    seedAt: (page, value, caret) =>
      page.evaluate(
        ([text, offset]) => {
          window.quill.setText(`${text}\n`);
          window.quill.setSelection(offset, 0);
        },
        /** @type {const} */ ([value, caret]),
      ),
    normalize: (text) => text.replace(/\n$/, ""),
  },
  {
    name: "Lexical",
    url: LEXICAL,
    selector: "#editor",
    read: (page) => page.evaluate(() => window.lexicalFixture.text()),
    seedAt: (page, value, caret) =>
      page.evaluate(
        ([text, offset]) =>
          window.lexicalFixture.setSelectedText(text, offset, offset),
        /** @type {const} */ ([value, caret]),
      ),
  },
  {
    name: "CodeMirror 6",
    url: CM6,
    selector: ".cm-content",
    read: (page) => page.evaluate(() => window.cm6Fixture.text()),
    seedAt: (page, value, caret) =>
      page.evaluate(
        ([text, offset]) => window.cm6Fixture.setDocument(text, offset),
        /** @type {const} */ ([value, caret]),
      ),
  },
  {
    name: "Slate",
    url: SLATE,
    selector: "#editor",
    read: (page) => page.evaluate(() => window.slateFixture.text()),
    seedAt: (page, value, caret) =>
      page.evaluate(
        ([text, offset]) =>
          window.slateFixture.setSelectedText(text, offset, offset),
        /** @type {const} */ ([value, caret]),
      ),
  },
];

for (const host of EDITABLE_HOSTS) {
  test(`${host.name}: Han-Lo OFF swallows RomanSpace before Hanji`, async ({
    context,
    worker,
    page,
  }) => {
    const read = async () => {
      const value = await host.read(page);
      return host.normalize ? host.normalize(value) : value;
    };
    await storeSettings(worker, AUTO_ON);
    await openTyping(context, worker, page, host.url, host.selector);
    await page.keyboard.press("`");
    await commitWord(page);
    await expect.poll(read).toBe("tâi-uân ");
    await page.keyboard.press("`");
    await commitWord(page);
    await expect.poll(read).toBe("tâi-uân台灣");
  });

  test(`${host.name}: Han-Lo ON look-behind, look-ahead, and NBSP guard`, async ({
    context,
    worker,
    page,
  }) => {
    const read = async () => {
      const value = await host.read(page);
      return host.normalize ? host.normalize(value) : value;
    };
    await storeSettings(worker, HAN_LO_ON);
    await openTyping(context, worker, page, host.url, host.selector);

    // Consecutive Hanji + Roman keeps a single space.
    await commitWord(page);
    await expect.poll(read).toBe("台灣");
    await page.keyboard.press("`");
    await commitWord(page);
    await expect.poll(read).toBe("台灣 tâi-uân ");

    // Pre-existing Hanji| + Roman prepends a space.
    await host.seedAt(page, "我", 1);
    await commitWord(page);
    await expect.poll(read).toBe("我 tâi-uân ");

    // Look-ahead suppresses trailing space before ASCII space, NBSP, and `。`.
    for (const after of [" end", "\u00a0end", "。"]) {
      await host.seedAt(page, after, 0);
      await commitWord(page);
      await expect.poll(read).toBe(`tâi-uân${after}`);
    }

    // Pre-existing NBSP after foreign seed is never deleted.
    await host.seedAt(page, "tâi-uân\u00a0", 8);
    await page.keyboard.press(".");
    await expect.poll(read).toBe("tâi-uân\u00a0.");
  });
}

test("plain contenteditable (white-space: normal): swaps, swallows, and protects foreign NBSP and replaced elements", async ({
  context,
  worker,
  page,
}) => {
  const editable = page.locator("#editable");
  const read = () => editable.evaluate((el) => el.textContent ?? "");
  const readNormalized = async () => (await read()).replaceAll("\u00a0", " ");

  await storeSettings(worker, AUTO_ON);
  await openTyping(context, worker, page, FIELDS, "#editable");

  // Chromium stores a trailing ASCII space in default `white-space: normal`
  // contenteditable as U+00A0; verify that path is actually exercised, then
  // confirm `.` swaps it cleanly.
  await page.keyboard.press("`");
  await commitWord(page);
  await expect.poll(read).toBe("tâi-uân\u00a0");
  await page.keyboard.press(".");
  await expect.poll(readNormalized).toBe("tâi-uân. ");

  // First idle Space swallows our own rendered NBSP; second Space inserts one.
  await commitWord(page);
  await expect.poll(read).toBe("tâi-uân. tâi-uân\u00a0");
  await page.keyboard.press(" ");
  await expect.poll(readNormalized).toBe("tâi-uân. tâi-uân ");
  await page.keyboard.press(" ");
  await expect.poll(readNormalized).toBe("tâi-uân. tâi-uân  ");

  // Han-Lo OFF RomanSpace + Hanji swallows our own rendered NBSP.
  await editable.evaluate((el) => {
    el.textContent = "";
    const range = document.createRange();
    range.setStart(el, 0);
    range.collapse(true);
    const sel = getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  });
  await page.keyboard.press("`");
  await page.keyboard.press("`");
  await commitWord(page);
  await expect.poll(read).toBe("tâi-uân\u00a0");
  await page.keyboard.press("`");
  await commitWord(page);
  await expect.poll(read).toBe("tâi-uân台灣");

  // Foreign/pre-existing NBSP is never promoted or deleted (switch back to
  // Roman-first for ASCII `.`; Chromium turns a no-longer-trailing NBSP into
  // ASCII space when `.` is inserted after it, keeping the gap before `.`).
  await editable.evaluate((el) => {
    el.textContent = "tâi-uân\u00a0";
    const text = /** @type {Text} */ (el.firstChild);
    const sel = getSelection();
    sel?.collapse(text, text.length);
  });
  await page.keyboard.press("`");
  await page.keyboard.press(".");
  await expect.poll(readNormalized).toBe("tâi-uân .");
});

test("a commit the editor refuses never lets the auto-space swap delete the user's text", async ({
  context,
  worker,
  page,
}) => {
  await storeSettings(worker, AUTO_ON);
  await openTyping(context, worker, page, FIELDS, "#editable");
  const editable = page.locator("#editable");
  // An editor at its length limit: it cancels the insertion and changes nothing.
  await editable.evaluate((el) => {
    el.textContent = "abc";
    getSelection()?.collapse(el.firstChild, 3);
    el.addEventListener("beforeinput", (event) => {
      const heard = el.dataset.heard ?? "";
      el.dataset.heard = `${heard}${/** @type {InputEvent} */ (event).inputType} `;
      event.preventDefault();
    });
  });
  await page.keyboard.press("`");
  await commitWord(page);
  await expect(editable).toHaveAttribute("data-heard", "insertText ");
  await page.keyboard.press(".");
  await expect(editable).toHaveAttribute(
    "data-heard",
    "insertText insertText ",
  );
  await expect(editable).toHaveText("abc");
});

test("plain contenteditable: Han-Lo ON spaces Hanji+Roman and stops at replaced elements", async ({
  context,
  worker,
  page,
}) => {
  const editable = page.locator("#editable");
  const readNormalized = () =>
    editable.evaluate((el) => (el.textContent ?? "").replaceAll("\u00a0", " "));

  await storeSettings(worker, HAN_LO_ON);
  await openTyping(context, worker, page, FIELDS, "#editable");

  // Hanji| + Roman prepends a space.
  await editable.evaluate((el) => {
    el.textContent = "我";
    const text = /** @type {Text} */ (el.firstChild);
    getSelection()?.collapse(text, text.length);
  });
  await page.keyboard.press("`");
  await commitWord(page);
  await expect.poll(readNormalized).toBe("我 tâi-uân ");

  // Replaced element `<img>` blocks look-behind (`我<img>|`) so no space is prepended.
  await editable.evaluate((el) => {
    el.innerHTML = '我<img alt="x">';
    const range = document.createRange();
    range.setStart(el, el.childNodes.length);
    range.collapse(true);
    const sel = getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  });
  await commitWord(page);
  await expect.poll(readNormalized).toBe("我tâi-uân ");

  // Replaced element `<img>` blocks look-ahead (`|<img>,`) so trailing space is kept.
  await editable.evaluate((el) => {
    el.innerHTML = '<img alt="x">,';
    const range = document.createRange();
    range.setStart(el, 0);
    range.collapse(true);
    const sel = getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  });
  await commitWord(page);
  await expect.poll(readNormalized).toBe("tâi-uân ,");
});

test("CommitThenPassThrough swallows preceding auto-space for leading-hyphen buffers in textarea and plain contenteditable", async ({
  context,
  worker,
  page,
}) => {
  await storeSettings(worker, AUTO_ON);
  const area = await openTyping(context, worker, page, FIELDS, "#area");
  await page.keyboard.press("`");
  await commitWord(page);
  await expect(area).toHaveValue("tâi-uân ");
  await page.keyboard.type("-");
  await page.keyboard.press("Enter");
  await expect(area).toHaveValue("tâi-uân-\n");

  await area.fill("");
  await commitWord(page);
  await expect(area).toHaveValue("tâi-uân ");
  await page.keyboard.type("-xyz");
  await page.keyboard.press("Enter");
  await expect(area).toHaveValue("tâi-uân-xyz\n");

  const editable = page.locator("#editable");
  const read = () => editable.evaluate((el) => el.textContent ?? "");
  await editable.click();
  await commitWord(page);
  await expect.poll(read).toBe("tâi-uân\u00a0");
  await page.keyboard.type("-");
  await page.keyboard.press("ArrowLeft");
  await expect.poll(read).toBe("tâi-uân-");
});
