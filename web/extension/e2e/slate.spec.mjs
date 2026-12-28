// A stock Slate editor shaped like a chat message box (Discord's is Slate).
// Slate edits its model from `beforeinput` alone, which Chromium's
// `execCommand` does not fire: `EditableWrites` dispatches it. The message is
// read from Slate's model, not from the DOM.

import {
  A,
  candidates,
  chip,
  commitWord,
  expect,
  openTyping,
  preedit,
  storeSettings,
  test,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Page} Page */

const SLATE = `${A}/slate.html`;
const EDITOR = "#editor";

/** @param {Page} page */
const text = (page) => page.evaluate(() => window.slateFixture.text());
/** @param {Page} page */
const sent = (page) => page.evaluate(() => window.slateFixture.sent());

/**
 * Lets a test hold back Slate's renders, as a busy page does: React's
 * scheduler posts itself a message for each. Called before the page opens;
 * the answer holds them, or lets the held ones go.
 * @param {Page} page
 * @returns {Promise<(isHeld: boolean) => Promise<void>>}
 */
async function controlRenders(page) {
  await page.addInitScript(() => {
    const post = MessagePort.prototype.postMessage;
    /** @type {(() => void)[]} */
    let held = [];
    let isHeld = false;
    MessagePort.prototype.postMessage = function (
      /** @type {[any, any]} */ ...message
    ) {
      const send = () => post.apply(this, message);
      if (isHeld) {
        held.push(send);
      } else {
        send();
      }
    };
    Object.assign(window, {
      holdRenders(/** @type {boolean} */ next) {
        isHeld = next;
        if (!isHeld) {
          for (const send of held) {
            send();
          }
          held = [];
        }
      },
    });
  });
  return (isHeld) =>
    page.evaluate((isHeld) => {
      const { holdRenders } =
        /** @type {{ holdRenders: (isHeld: boolean) => void }} */ (
          /** @type {unknown} */ (window)
        );
      holdRenders(isHeld);
    }, isHeld);
}

test("a word composes beside the caret and commits into Slate's model", async ({
  context,
  worker,
  page,
}) => {
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.type("taiuan");
  await expect(preedit(page)).toContainText("taiuan");
  await expect(candidates(page).first()).toContainText("台灣");
  expect(await text(page)).toBe("");
  await page.keyboard.press("Enter");
  await expect.poll(() => text(page)).toBe("台灣");
  // Enter picked the candidate: nothing was sent.
  expect(await sent(page)).toEqual([]);
  // The model's caret follows the commit.
  await expect
    .poll(() => page.evaluate(() => window.slateFixture.selection()))
    .toEqual({ anchor: 2, focus: 2 });
  // The DOM is Slate's: one copy of the text, and no placeholder over it.
  await expect(page.locator(EDITOR)).toHaveText("台灣");
});

test("commits in a row and punctuation all reach the message that is sent", async ({
  context,
  worker,
  page,
}) => {
  await openTyping(context, worker, page, SLATE, EDITOR);
  await commitWord(page);
  await commitWord(page);
  await page.keyboard.press(",");
  await expect.poll(() => text(page)).toBe("台灣台灣，");
  // With nothing composing, Enter is the site's: it sends the message.
  await page.keyboard.press("Enter");
  await expect.poll(() => sent(page)).toEqual(["台灣台灣，"]);
  await expect.poll(() => text(page)).toBe("");
  // The emptied box takes the next commit.
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("台灣");
});

test("the chip follows the box when sending a message shrinks it", async ({
  context,
  worker,
  page,
}) => {
  await openTyping(context, worker, page, SLATE, EDITOR);
  const box = page.locator(EDITOR);
  const heightOf = async () => (await box.boundingBox())?.height ?? 0;
  const oneLine = await heightOf();
  // Enough text to wrap: the box grows a line.
  for (let i = 0; i < 20; i++) {
    await commitWord(page);
  }
  await expect.poll(heightOf).toBeGreaterThan(oneLine);
  // Sent with no key the engine takes after it: only the box's own resize
  // can move the chip.
  await page.keyboard.press("Enter");
  await expect.poll(heightOf).toBe(oneLine);
  // Under the box's right end, `CHIP_GAP` (4 px) below it (`overlay.js`).
  await expect
    .poll(async () => {
      const field = await box.boundingBox();
      const drawn = await chip(page).boundingBox();
      return field && drawn
        ? Math.round(drawn.y - (field.y + field.height))
        : null;
    })
    .toBe(4);
});

test("a commit replaces the selection", async ({ context, worker, page }) => {
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.evaluate(() => window.slateFixture.setSelectedText("abcd", 1, 3));
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("a台灣d");
});

test("the auto-space swap replaces the trailing space in one edit", async ({
  context,
  worker,
  page,
}) => {
  await worker.evaluate(() =>
    chrome.storage.sync.set({
      "taigi.settings": JSON.stringify({
        revision: 1,
        values: { autoSpaceEnabled: true },
      }),
    }),
  );
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.press("`");
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("tâi-uân ");
  await page.keyboard.press(".");
  await expect.poll(() => text(page)).toBe("tâi-uân. ");
});

test("auto-space swap after a Slate zero-width sentinel deletes the space instead of the sentinel", async ({
  context,
  worker,
  page,
}) => {
  await worker.evaluate(() =>
    chrome.storage.sync.set({
      "taigi.settings": JSON.stringify({
        revision: 1,
        values: { autoSpaceEnabled: true },
      }),
    }),
  );
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.press("`");
  // Simulate Slate rendering a `[data-slate-zero-width]` sentinel at the end of
  // the committed line in the same render turn as `commitWord`, before
  // `EditableWrites.#awaitRender()` observes the settled DOM.
  await page.evaluate(() => {
    const editor = document.querySelector("#editor");
    if (!editor) {
      throw new Error("missing #editor");
    }
    const observer = new MutationObserver(() => {
      if (!(editor.textContent ?? "").includes("tâi-uân ")) {
        return;
      }
      const sel = window.getSelection();
      if (!sel || sel.rangeCount === 0) {
        return;
      }
      observer.disconnect();
      const sentinel = document.createElement("span");
      sentinel.setAttribute("data-slate-zero-width", "true");
      const sentinelText = document.createTextNode("\uFEFF");
      sentinel.appendChild(sentinelText);
      const range = sel.getRangeAt(0);
      range.insertNode(sentinel);
      const after = document.createRange();
      after.setStart(sentinelText, 1);
      after.collapse(true);
      sel.removeAllRanges();
      sel.addRange(after);
    });
    observer.observe(editor, {
      childList: true,
      subtree: true,
      characterData: true,
    });
  });
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("tâi-uân ");
  await page.keyboard.press(",");
  await expect.poll(() => text(page)).toBe("tâi-uân, ");
});

test("the auto-space swap finds the space in a commit Slate has not rendered yet", async ({
  context,
  worker,
  page,
}) => {
  const holdRenders = await controlRenders(page);
  await storeSettings(worker, { autoSpaceEnabled: true });
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.press("`");
  await holdRenders(true);
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("tâi-uân ");
  await page.keyboard.press(".");
  await expect.poll(() => text(page)).toBe("tâi-uân. ");
  await expect(page.locator(EDITOR)).not.toContainText("tâi-uân");
  await holdRenders(false);
  await expect(page.locator(EDITOR)).toHaveText("tâi-uân. ");
  // The next word lands after the swap, and its space is swapped too.
  await commitWord(page);
  await page.keyboard.press(",");
  await expect.poll(() => text(page)).toBe("tâi-uân. tâi-uân, ");
});

for (const isRenderedAfterShift of [false, true]) {
  const when = isRenderedAfterShift ? "between Shift and ?" : "after ?";
  test(`the auto-space swap takes a shifted mark when Slate renders ${when}`, async ({
    context,
    worker,
    page,
  }) => {
    const holdRenders = await controlRenders(page);
    await storeSettings(worker, { autoSpaceEnabled: true });
    await openTyping(context, worker, page, SLATE, EDITOR);
    await page.keyboard.press("`");
    await holdRenders(true);
    await commitWord(page);
    await expect.poll(() => text(page)).toBe("tâi-uân ");
    await page.keyboard.down("Shift");
    if (isRenderedAfterShift) {
      await holdRenders(false);
      await expect(page.locator(EDITOR)).toContainText("tâi-uân");
    }
    await page.keyboard.press("?");
    await page.keyboard.up("Shift");
    await expect.poll(() => text(page)).toBe("tâi-uân? ");
  });
}

test("undo takes back an unrendered auto-space swap in one step", async ({
  context,
  worker,
  page,
}) => {
  const holdRenders = await controlRenders(page);
  await storeSettings(worker, { autoSpaceEnabled: true });
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.press("`");
  await holdRenders(true);
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("tâi-uân ");
  await page.keyboard.press(".");
  await expect.poll(() => text(page)).toBe("tâi-uân. ");
  await holdRenders(false);
  await expect(page.locator(EDITOR)).toHaveText("tâi-uân. ");
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(() => text(page)).toBe("tâi-uân ");
});

test("a candidate clicked before Slate renders the last word swallows its space", async ({
  context,
  worker,
  page,
}) => {
  const holdRenders = await controlRenders(page);
  await storeSettings(worker, { autoSpaceEnabled: true });
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.press("`");
  await holdRenders(true);
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("tâi-uân ");
  await page.keyboard.press("`");
  await page.keyboard.type("taiuan");
  await candidates(page).first().click();
  await page.keyboard.press("Enter");
  await expect.poll(() => text(page)).toBe("tâi-uân台灣");
});

test("a render that lands while the next word composes is not a caret move", async ({
  context,
  worker,
  page,
}) => {
  const holdRenders = await controlRenders(page);
  await storeSettings(worker, { autoSpaceEnabled: true });
  await openTyping(context, worker, page, SLATE, EDITOR);
  await page.keyboard.press("`");
  await holdRenders(true);
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("tâi-uân ");
  await page.keyboard.press("`");
  await page.keyboard.type("tai");
  await expect(preedit(page)).toContainText("tai");
  await holdRenders(false);
  await expect(page.locator(EDITOR)).toContainText("tâi-uân");
  await page.keyboard.type("uan");
  await page.keyboard.press("Enter");
  // Hanji swallows the space the word before it left.
  await expect.poll(() => text(page)).toBe("tâi-uân台灣");
});

test("undo and redo are Slate's own", async ({ context, worker, page }) => {
  await openTyping(context, worker, page, SLATE, EDITOR);
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("台灣");
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(() => text(page)).toBe("");
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect.poll(() => text(page)).toBe("台灣");
});

test("Slate's own keys still work around a composition", async ({
  context,
  worker,
  page,
}) => {
  await openTyping(context, worker, page, SLATE, EDITOR);
  await commitWord(page);
  await page.keyboard.press("Shift+Enter");
  await commitWord(page);
  await expect.poll(() => text(page)).toBe("台灣\n台灣");
  await page.keyboard.press("Backspace");
  await expect.poll(() => text(page)).toBe("台灣\n台");
});
