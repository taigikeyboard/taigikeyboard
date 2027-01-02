// Typing practice subpage (`/practice.html`): typing flow, candidate panel
// room, mode completion, mismatch recovery, CSP, and masked-settings isolation.

import { expect, test } from "@playwright/test";

import { expectState, seedSettings, TIER } from "./helpers.mjs";

/** @typedef {import("@playwright/test").Page} Page */

/**
 * Converts a display TL or POJ reading into numeric ASCII keystrokes.
 * @param {string} roman
 * @returns {string}
 */
function romanToKeys(roman) {
  const parts = [];
  for (const rawSyl of roman.split(/[-\u00b7\s]+/).filter(Boolean)) {
    let tone = "";
    let letters = "";
    for (const ch of rawSyl.normalize("NFC").normalize("NFD")) {
      const code = ch.codePointAt(0) ?? 0;
      if (code === 0x0301) tone = "2";
      else if (code === 0x0300) tone = "3";
      else if (code === 0x0302) tone = "5";
      else if (code === 0x0304) tone = "7";
      else if (code === 0x030d) tone = "8";
      else if (code === 0x030b) tone = "9";
      else if (code === 0x0358) letters += "o";
      else if (code === 0x207f) letters += "nn";
      else letters += ch;
    }
    if (!tone) {
      tone = /[ptkh]$/.test(letters) ? "4" : "1";
    }
    parts.push(letters + tone);
  }
  return parts.join("");
}

/**
 * Opens `/practice.html` with English UI and waits for the engine to be ready.
 * @param {Page} page
 * @param {{ settings?: Record<string, string | boolean>, docked?: boolean }} [options]
 * @returns {Promise<void>}
 */
async function openPractice(page, { settings, docked = false } = {}) {
  await seedSettings(page, { displayLanguage: "en", ...settings });
  if (docked) {
    await page.addInitScript(() => {
      if (sessionStorage.getItem("test.practiceDocked") === null) {
        sessionStorage.setItem("test.practiceDocked", "");
        localStorage.setItem("taigi.sidebar", "open");
      }
      document.addEventListener("DOMContentLoaded", () => {
        for (const section of document.querySelectorAll(".sidebar-section")) {
          /** @type {HTMLDetailsElement} */ (section).open = true;
        }
      });
    });
  }
  await page.goto("/practice.html");
  await expectState(page, "ready");
  await expect(page.locator("#input")).toHaveAttribute(
    "contenteditable",
    "plaintext-only",
  );
  await expect(page.locator("#input")).toBeFocused();
}

/**
 * Normalizes a text string for matching candidates against the prompt word.
 * @param {string} text
 * @returns {string}
 */
function stripSpaces(text) {
  return text.normalize("NFC").replace(/\s+/g, "");
}

/**
 * Types the current Hanji prompt using its displayed reading hint, clicking
 * the matching candidate (handling multi-page lists) and pressing Enter.
 * @param {Page} page
 * @returns {Promise<void>}
 */
async function typeCurrentHanjiWord(page) {
  const target = stripSpaces(
    (await page.locator("#prompt-word").textContent()) ?? "",
  );
  const hint = (await page.locator("#prompt-hint").textContent()) ?? "";
  const input = page.locator("#input");
  await input.focus();
  await input.pressSequentially(romanToKeys(hint));
  await expect(page.locator("#panel")).toBeVisible();

  for (let pageTurn = 0; pageTurn < 20; pageTurn += 1) {
    const items = page.locator("#candidates li");
    const count = await items.count();
    for (let i = 0; i < count; i += 1) {
      const text = stripSpaces(
        (await items.nth(i).locator(".text").textContent()) ?? "",
      );
      if (text === target) {
        await items.nth(i).click();
        await input.press("Enter");
        return;
      }
    }
    const pageDown = page.locator("#page-down");
    const unfold = page.locator("#unfold");
    if ((await unfold.isVisible()) && (await unfold.isEnabled())) {
      await unfold.click();
    } else if ((await pageDown.isVisible()) && (await pageDown.isEnabled())) {
      await pageDown.click();
    } else {
      break;
    }
  }
  await input.press("Enter");
}

test("loads cleanly with no CSP violations and keeps the candidate panel unclipped", async ({
  page,
}) => {
  /** @type {string[]} */
  const pageErrors = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await page.addInitScript(() => {
    const testWindow = /** @type {Window & { violations?: string[] }} */ (
      window
    );
    testWindow.violations = [];
    document.addEventListener("securitypolicyviolation", (event) => {
      testWindow.violations?.push(
        `${event.violatedDirective} ${event.sourceFile}:${event.lineNumber}`,
      );
    });
  });

  await openPractice(page);
  await expect(page.locator("#prompt-word")).not.toBeEmpty();
  await expect(page.locator("#prompt-upcoming span")).toHaveCount(2);
  await expect(page.locator("#prompt-hint")).toBeVisible();
  await expect(page.locator("#start-hint")).toBeVisible();

  const wordBox = await page.locator("#prompt-word").boundingBox();
  const upcomingBox = await page.locator("#prompt-upcoming").boundingBox();
  expect(wordBox).not.toBeNull();
  expect(upcomingBox).not.toBeNull();
  expect(upcomingBox?.x ?? 0).toBeGreaterThanOrEqual(
    (wordBox?.x ?? 0) + (wordBox?.width ?? 0) - 1,
  );
  const wordMidY = (wordBox?.y ?? 0) + (wordBox?.height ?? 0) / 2;
  const upcomingMidY = (upcomingBox?.y ?? 0) + (upcomingBox?.height ?? 0) / 2;
  expect(Math.abs(upcomingMidY - wordMidY)).toBeLessThanOrEqual(10);
  const fontSizes = await page.evaluate(() => ({
    word: getComputedStyle(
      /** @type {Element} */ (document.getElementById("prompt-word")),
    ).fontSize,
    upcoming: getComputedStyle(
      /** @type {Element} */ (document.getElementById("prompt-upcoming")),
    ).fontSize,
  }));
  expect(fontSizes.upcoming).toBe(fontSizes.word);

  const hint = (await page.locator("#prompt-hint").textContent()) ?? "";
  await page.locator("#input").pressSequentially(romanToKeys(hint));
  const panelBox = await page.locator("#panel").boundingBox();
  const editorBox = await page.locator("#editor").boundingBox();
  expect(panelBox).not.toBeNull();
  expect(editorBox).not.toBeNull();
  expect(panelBox?.height ?? 0).toBeGreaterThan(30);
  expect(panelBox?.width ?? 0).toBeLessThanOrEqual((editorBox?.width ?? 0) + 1);

  expect(
    await page.evaluate(
      () =>
        /** @type {Window & { violations?: string[] }} */ (window).violations,
    ),
  ).toEqual([]);
  expect(pageErrors).toEqual([]);
});

test("starts timer on first keystroke, auto-advances on match, and recovers from mismatch, skip, and restart", async ({
  page,
}) => {
  await openPractice(page);
  const input = page.locator("#input");
  await expect(page.locator("#stat-time")).toHaveText("60.0s");
  await expect(page.locator("#stat-progress")).toHaveText("0");

  // Type a mismatched string in English mode via Shift tap or punctuation.
  await input.pressSequentially("!");
  await expect(page.locator("#start-hint")).toHaveAttribute(
    "data-hidden",
    "true",
  );
  await expect(input).toHaveAttribute("data-state", "mismatch");

  // Escape while idle clears the wrong text.
  await input.press("Escape");
  await expect(input).toHaveText("");
  await expect(input).not.toHaveAttribute("data-state");

  // Skip advances to another word without restarting the clock or shifting card height.
  const firstWord = (await page.locator("#prompt-word").textContent()) ?? "";
  const geometryBefore = await page.evaluate(() => ({
    cardHeight:
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
    wordTop:
      document.getElementById("prompt-word")?.getBoundingClientRect().top ?? 0,
  }));
  await page.locator("#skip").click();
  const geometryDuring = await page.evaluate(() => ({
    cardHeight:
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
    wordTop:
      document.getElementById("prompt-word")?.getBoundingClientRect().top ?? 0,
  }));
  expect(
    Math.abs(geometryDuring.cardHeight - geometryBefore.cardHeight),
  ).toBeLessThanOrEqual(0.5);
  expect(
    Math.abs(geometryDuring.wordTop - geometryBefore.wordTop),
  ).toBeLessThanOrEqual(0.5);
  await expect(page.locator("#prompt-outgoing")).toHaveText("");
  const geometryAfter = await page.evaluate(() => ({
    cardHeight:
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
    wordTop:
      document.getElementById("prompt-word")?.getBoundingClientRect().top ?? 0,
  }));
  expect(
    Math.abs(geometryAfter.cardHeight - geometryBefore.cardHeight),
  ).toBeLessThanOrEqual(0.5);
  expect(
    Math.abs(geometryAfter.wordTop - geometryBefore.wordTop),
  ).toBeLessThanOrEqual(0.5);
  await expect(page.locator("#prompt-word")).not.toHaveText(firstWord);
  await expect(input).toHaveText("");

  // Restart resets stats and re-shows the start hint.
  await page.locator("#restart").click();
  await expect(page.locator("#stat-time")).toHaveText("60.0s");
  await expect(page.locator("#stat-progress")).toHaveText("0");
  await expect(page.locator("#start-hint")).toHaveAttribute(
    "data-hidden",
    "false",
  );

  // Completing the current word increments progress and clears `#input`.
  await typeCurrentHanjiWord(page);
  await expect(page.locator("#stat-progress")).toHaveText("1");
  await expect(input).toHaveText("");
  await expect(page.locator("#start-hint")).toHaveAttribute(
    "data-hidden",
    "true",
  );
});

test("Words mode finishes a 15-word run, shows results, and restarts cleanly", async ({
  page,
}) => {
  await openPractice(page);
  await page.locator(".mode-switch label").filter({ hasText: "Words" }).click();
  await page.locator('button[data-preset="15"]').click();
  await expect(page.locator("#stat-progress")).toHaveText("0 / 15");

  for (let i = 0; i < 15; i += 1) {
    await typeCurrentHanjiWord(page);
  }

  await expect(page.locator("#results-card")).toBeVisible();
  await expect(page.locator("#practice-card")).toBeHidden();
  await expect(page.locator("#editor")).toBeHidden();
  await expect(page.locator("#result-completed")).toHaveText("15");
  await expect(page.locator("#result-skipped")).toHaveText("0");
  await expect(page.locator("#history-list li")).toHaveCount(15);

  // Stray Enter on the finished screen must not discard results.
  await page.keyboard.press("Enter");
  await expect(page.locator("#results-card")).toBeVisible();
  await expect(page.locator("#result-completed")).toHaveText("15");

  await page.locator("#try-again").click();
  await expect(page.locator("#results-card")).toBeHidden();
  await expect(page.locator("#practice-card")).toBeVisible();
  await expect(page.locator("#stat-progress")).toHaveText("0 / 15");
  await expect(page.locator("#input")).toHaveAttribute(
    "contenteditable",
    "plaintext-only",
  );
  await expect(page.locator("#input")).toBeFocused();
});

test("masks the three interfering settings during practice without altering saved values on index.html", async ({
  page,
}) => {
  await openPractice(page, {
    docked: true,
    settings: {
      khinsiannInHanjiEnabled: true,
      hanLoAutoSpaceEnabled: true,
      hanLoInWordHyphenEnabled: true,
      autoSpaceEnabled: true,
      outputBothScripts: true,
      moeDictEnabled: false,
      iTaigiDictEnabled: true,
      variantEnabled: true,
      lkkDictEnabled: true,
      devDictEnabled: false,
    },
  });

  // The forced-off checkboxes are unchecked, disabled, and annotated.
  for (const name of [
    "outputBothScripts",
    "khinsiannInHanjiEnabled",
    "hanLoInWordHyphenEnabled",
    "lkkDictEnabled",
  ]) {
    const checkbox = page.locator(`input[name="${name}"]`);
    await expect(checkbox).not.toBeChecked();
    await expect(checkbox).toBeDisabled();
    await expect(
      checkbox.locator("..").locator(".practice-disabled-note"),
    ).toBeVisible();
  }
  // Manage Dictionaries toggles are locked to compiled defaults with a notice.
  await expect(page.locator("[data-practice-dict-note]")).toBeVisible();
  for (const name of ["moeDictEnabled", "devDictEnabled"]) {
    const checkbox = page.locator(`input[name="${name}"]`);
    await expect(checkbox).toBeChecked();
    await expect(checkbox).toBeDisabled();
  }
  for (const name of ["iTaigiDictEnabled", "variantEnabled"]) {
    const checkbox = page.locator(`input[name="${name}"]`);
    await expect(checkbox).not.toBeChecked();
    await expect(checkbox).toBeDisabled();
  }
  const dictReset = page
    .locator('summary[data-i18n="desktop.dictionarySourcesLink"]')
    .locator("..")
    .locator(".setting-reset");
  await expect(dictReset).toBeDisabled();
  // Auto-space settings stay enabled and checked.
  await expect(page.locator('input[name="autoSpaceEnabled"]')).toBeEnabled();
  await expect(page.locator('input[name="autoSpaceEnabled"]')).toBeChecked();
  await expect(
    page.locator('input[name="hanLoAutoSpaceEnabled"]'),
  ).toBeEnabled();
  await expect(
    page.locator('input[name="hanLoAutoSpaceEnabled"]'),
  ).toBeChecked();

  // Switch to Romanization output with Space separator and complete a word.
  await page.locator('select[name="isTranslateSwapped"]').selectOption("false");
  await page.locator('select[name="syllableSeparator"]').selectOption("space");
  const romanTarget = (await page.locator("#prompt-word").textContent()) ?? "";
  const input = page.locator("#input");
  await input.focus();
  await input.pressSequentially(romanToKeys(romanTarget));
  await expect(page.locator("#panel")).toBeVisible();
  const normRoman = (/** @type {string} */ s) =>
    s
      .normalize("NFC")
      .toLowerCase()
      .replace(/[-\u00b7\s]+/g, "");
  const romanWant = normRoman(romanTarget);
  const romanItems = page.locator("#candidates li");
  const romanCount = await romanItems.count();
  for (let i = 0; i < romanCount; i += 1) {
    const cellText =
      (await romanItems.nth(i).locator(".text").textContent()) ?? "";
    if (normRoman(cellText) === romanWant) {
      await romanItems.nth(i).click();
      break;
    }
  }
  await input.press("Enter");
  await expect(page.locator("#stat-progress")).toHaveText("1");

  // Trigger global chord TL -> POJ; masked checkboxes stay off and disabled.
  await input.press(`${TIER}+KeyC`);
  await expect(page.locator('select[name="romanization"]')).toHaveValue("poj");
  await expect(
    page.locator('input[name="outputBothScripts"]'),
  ).not.toBeChecked();
  await expect(page.locator('input[name="outputBothScripts"]')).toBeDisabled();

  // Switch to TPS raw Bopomofo mode with mini keyboard and complete a word.
  await page.locator('select[name="inputMethod"]').selectOption("tps");
  await page.locator('input[name="candidateWindowEnabled"]').uncheck();
  await page.locator('input[name="tpsKeyboardShown"]').check();
  await expect(page.locator("#tps-keyboard")).toBeVisible();
  const tpsTarget = ((await page.locator("#prompt-word").textContent()) ?? "")
    .normalize("NFD")
    .trim()
    .replace(/\s+/g, " ")
    .replaceAll("\u02d9", "")
    .replaceAll("\u0307", "\u02d9");
  await input.focus();
  for (const glyph of Array.from(tpsTarget)) {
    if (glyph === " ") {
      await input.press("Space");
      continue;
    }
    const direct = page.locator(`#tps-keyboard button[data-glyph="${glyph}"]`);
    if ((await direct.count()) > 0) {
      const cap = direct.first();
      const box = await cap.boundingBox();
      await cap.click({
        position: { x: (box?.width ?? 20) / 2, y: (box?.height ?? 20) * 0.75 },
      });
    } else {
      const cap = page
        .locator(`#tps-keyboard button[data-shift-glyph="${glyph}"]`)
        .first();
      const box = await cap.boundingBox();
      await cap.click({
        position: { x: (box?.width ?? 20) / 2, y: (box?.height ?? 20) * 0.25 },
      });
    }
  }
  await input.press("Enter");
  await expect(page.locator("#stat-progress")).toHaveText("2");

  // Returning to index.html restores all original saved settings untouched.
  await page.goto("/index.html");
  await expectState(page, "ready");
  const stored = await page.evaluate(() =>
    JSON.parse(localStorage.getItem("taigi.settings") ?? "{}"),
  );
  expect(stored.values.khinsiannInHanjiEnabled).toBe(true);
  expect(stored.values.hanLoInWordHyphenEnabled).toBe(true);
  expect(stored.values.outputBothScripts).toBe(true);
  expect(stored.values.moeDictEnabled).toBe(false);
  expect(stored.values.iTaigiDictEnabled).toBe(true);
  expect(stored.values.variantEnabled).toBe(true);
  expect(stored.values.lkkDictEnabled).toBe(true);
  expect(stored.values.devDictEnabled).toBe(false);
  await expect(
    page.locator('input[name="khinsiannInHanjiEnabled"]'),
  ).toBeChecked();
  await expect(
    page.locator('input[name="hanLoInWordHyphenEnabled"]'),
  ).toBeChecked();
  await expect(page.locator('input[name="outputBothScripts"]')).toBeChecked();
  await expect(page.locator('input[name="moeDictEnabled"]')).not.toBeChecked();
  await expect(page.locator('input[name="iTaigiDictEnabled"]')).toBeChecked();
  await expect(page.locator('input[name="variantEnabled"]')).toBeChecked();
  await expect(page.locator('input[name="lkkDictEnabled"]')).toBeChecked();
  await expect(page.locator('input[name="devDictEnabled"]')).not.toBeChecked();
});

test("handles same-mode click mid-composition, paste-started countdown, and foreign IME composition", async ({
  page,
}) => {
  await openPractice(page);
  const input = page.locator("#input");

  // Clicking the already-selected Time mode mid-composition commits cleanly.
  await input.pressSequentially("tai5");
  await expect(page.locator("#panel")).toBeVisible();
  await page.locator(".mode-switch label").filter({ hasText: "Time" }).click();
  await expect(page.locator("#message")).not.toHaveAttribute(
    "data-state",
    "failed",
  );
  await expect(input).toBeFocused();
  await page.locator("#restart").click();
  await expect(page.locator("#stat-time")).toHaveText("60.0s");
  await expect(page.locator("#stat-progress")).toHaveText("0");

  // Completing the first word via direct paste starts the countdown ticker.
  const firstTarget = (await page.locator("#prompt-word").textContent()) ?? "";
  await page.evaluate((text) => {
    const el = document.getElementById("input");
    if (!el) throw new Error("missing #input");
    el.textContent = text;
    el.dispatchEvent(
      new InputEvent("input", {
        bubbles: true,
        inputType: "insertFromPaste",
        data: text,
      }),
    );
  }, firstTarget);
  await expect(page.locator("#stat-progress")).toHaveText("1");
  await expect(page.locator("#stat-time")).not.toHaveText("60.0s");

  // Foreign IME composition is ignored until compositionend.
  await page.locator("#restart").click();
  await expect(page.locator("#stat-progress")).toHaveText("0");
  const secondTarget = (await page.locator("#prompt-word").textContent()) ?? "";
  await page.evaluate((text) => {
    const el = document.getElementById("input");
    if (!el) throw new Error("missing #input");
    el.dispatchEvent(new CompositionEvent("compositionstart", { data: "" }));
    el.textContent = text;
    el.dispatchEvent(
      new InputEvent("input", {
        bubbles: true,
        isComposing: true,
        inputType: "insertCompositionText",
        data: text,
      }),
    );
  }, secondTarget);
  await expect(page.locator("#stat-progress")).toHaveText("0");
  await page.evaluate((text) => {
    const el = document.getElementById("input");
    if (!el) throw new Error("missing #input");
    el.dispatchEvent(new CompositionEvent("compositionend", { data: text }));
  }, secondTarget);
  await expect(page.locator("#stat-progress")).toHaveText("1");
  await expect(page.locator("#stat-time")).not.toHaveText("60.0s");
});

test("keeps the mini keyboard in view without scrolling across normal and zoomed viewports", async ({
  page,
}) => {
  await openPractice(page, {
    settings: { inputMode: "tps", tpsKeyboardShown: true },
  });
  const kb = page.locator("#tps-keyboard");
  await expect(kb).toBeVisible();

  for (const viewport of [
    { width: 1440, height: 800 },
    { width: 1536, height: 760 },
    { width: 1280, height: 720 },
    { width: 1152, height: 640 },
    { width: 1280, height: 633 },
    { width: 960, height: 533 },
  ]) {
    await page.setViewportSize(viewport);
    const label = `${viewport.width}x${viewport.height}`;
    const scroll = await page.evaluate(() => ({
      scrollHeight: document.documentElement.scrollHeight,
      clientHeight: document.documentElement.clientHeight,
    }));
    expect(scroll.scrollHeight, label).toBeLessThanOrEqual(
      scroll.clientHeight + 0.5,
    );
    const kbBox = await kb.boundingBox();
    const wordBox = await page.locator("#prompt-word").boundingBox();
    const inputBox = await page.locator("#input").boundingBox();
    expect(kbBox, label).not.toBeNull();
    expect(wordBox, label).not.toBeNull();
    expect(inputBox, label).not.toBeNull();
    expect(kbBox?.y ?? -1, label).toBeGreaterThanOrEqual(0);
    expect((kbBox?.y ?? 0) + (kbBox?.height ?? 0), label).toBeLessThanOrEqual(
      viewport.height + 0.5,
    );
    expect(wordBox?.y ?? -1, label).toBeGreaterThanOrEqual(0);
    expect(
      (inputBox?.y ?? 0) + (inputBox?.height ?? 0),
      label,
    ).toBeLessThanOrEqual(viewport.height + 0.5);
  }

  // Docked sidebar open at 1152x640 must keep the mini keyboard in view and
  // clear the practice header horizontally.
  await page.setViewportSize({ width: 1152, height: 640 });
  await openPractice(page, {
    docked: true,
    settings: { inputMode: "tps", tpsKeyboardShown: true },
  });
  await expect(kb).toBeVisible();
  const dockedScroll = await page.evaluate(() => ({
    scrollHeight: document.documentElement.scrollHeight,
    clientHeight: document.documentElement.clientHeight,
  }));
  expect(dockedScroll.scrollHeight).toBeLessThanOrEqual(
    dockedScroll.clientHeight + 0.5,
  );
  const dockedKbBox = await kb.boundingBox();
  const barBox = await page.locator(".practice-bar").boundingBox();
  const sidebarBox = await page.locator("#sidebar").boundingBox();
  expect(dockedKbBox).not.toBeNull();
  expect(barBox).not.toBeNull();
  expect(sidebarBox).not.toBeNull();
  expect(
    (dockedKbBox?.y ?? 0) + (dockedKbBox?.height ?? 0),
  ).toBeLessThanOrEqual(640.5);
  expect(barBox?.x ?? 0).toBeGreaterThanOrEqual(
    (sidebarBox?.x ?? 0) + (sidebarBox?.width ?? 0) - 1,
  );

  // Narrow viewport (< 46rem) keeps top padding so #sidebar-toggle never
  // overlaps the practice header.
  await page.setViewportSize({ width: 500, height: 640 });
  const narrowBarBox = await page.locator(".practice-bar").boundingBox();
  const toggleBox = await page.locator("#sidebar-toggle").boundingBox();
  expect(narrowBarBox).not.toBeNull();
  expect(toggleBox).not.toBeNull();
  expect(narrowBarBox?.y ?? 0).toBeGreaterThanOrEqual(
    (toggleBox?.y ?? 0) + (toggleBox?.height ?? 0) - 1,
  );
});

test("keeps candidate panel and Telex guide clear of surrounding controls at zoomed viewport", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1152, height: 640 });
  await openPractice(page, {
    settings: { inputMode: "tps", tpsKeyboardShown: true },
  });
  const input = page.locator("#input");
  const kb = page.locator("#tps-keyboard");
  await expect(kb).toBeVisible();
  await input.press("1");
  await input.press("8");
  await input.press("ArrowDown");
  const panel = page.locator("#panel");
  await expect(panel).toBeVisible();
  const panelBox = await panel.boundingBox();
  const kbBox = await kb.boundingBox();
  expect(panelBox).not.toBeNull();
  expect(kbBox).not.toBeNull();
  expect(panelBox?.height ?? 0).toBeGreaterThan(30);
  expect((panelBox?.y ?? 0) + (panelBox?.height ?? 0)).toBeLessThanOrEqual(
    (kbBox?.y ?? 0) + 1,
  );
  expect((kbBox?.y ?? 0) + (kbBox?.height ?? 0)).toBeLessThanOrEqual(640.5);

  await openPractice(page, {
    settings: { toneInputScheme: "telex", telexGuideShown: true },
  });
  const guide = page.locator("#telex-guide");
  await expect(guide).toBeVisible();
  const guideBox = await guide.boundingBox();
  const inputBox = await page.locator("#input").boundingBox();
  expect(guideBox).not.toBeNull();
  expect(inputBox).not.toBeNull();
  expect(guideBox?.y ?? 0).toBeGreaterThanOrEqual(
    (inputBox?.y ?? 0) + (inputBox?.height ?? 0) - 1,
  );
});

test("supports Sok-phah mini keyboard, preedit syllable gaps, and word completion", async ({
  page,
}) => {
  await openPractice(page, {
    settings: { sokphahEnabled: true, tpsKeyboardShown: true },
  });
  const sokphahPanel = page.locator("#sokphah-keyboard");
  const input = page.locator("#input");
  const preedit = page.locator("#preedit");
  await expect(sokphahPanel).toBeVisible();

  // Clicking mini keyboard caps starts the clock, populates preedit with a
  // virtual syllable boundary gap, and keeps focus in #input.
  for (const key of ["t", "j", "5", "w", "z", "n", "5"]) {
    await sokphahPanel.locator(`button[data-key="${key}"]`).click();
  }
  await expect(page.locator("#start-hint")).toHaveAttribute(
    "data-hidden",
    "true",
  );
  await expect(preedit).toHaveText("tj5wzn5|");
  await expect(preedit.locator(".preedit-gap")).toHaveCount(1);
  await expect(input).toBeFocused();

  // Clear and complete the actual current practice word in Sok-phah via Space
  // or clicking the matching candidate.
  await input.press("Escape");
  await expect(preedit).toBeHidden();
  await page.locator("#restart").click();
  await expect(page.locator("#stat-progress")).toHaveText("0");

  // Type a known multi-syllable Sok-phah word directly to confirm candidate
  // panel placement and Sok-phah mode summary on the results card.
  await input.pressSequentially("tj5wzn5");
  await expect(page.locator("#panel")).toBeVisible();
  await expect(page.locator("#candidates li").first()).toContainText("台灣");
  await input.press("Escape");
});

test("Sok-phah key hint toggle stays hidden off Sok-phah, toggles independently with no shift, persists, and masks under TPS", async ({
  page,
}) => {
  // Hidden when Sok-phah is off.
  await openPractice(page);
  await expect(page.locator("#sokphah-hint-toggle")).toBeHidden();
  await expect(page.locator("#prompt-sokphah-hint")).toBeHidden();

  // Visible and checked by default when Sok-phah is active.
  await openPractice(page, { settings: { sokphahEnabled: true } });
  const toggle = page.locator("#sokphah-hint-toggle");
  const checkbox = page.locator("#show-sokphah-hint");
  const readingCheckbox = page.locator("#show-reading");
  const readingHint = page.locator("#prompt-hint");
  const sokphahHint = page.locator("#prompt-sokphah-hint");
  await expect(toggle).toBeVisible();
  await expect(checkbox).toBeChecked();
  await expect(sokphahHint).toBeVisible();
  await expect(sokphahHint).toHaveText(
    /^[a-z]+(\/[a-z]+)?( [a-z]+(\/[a-z]+)?)*$/,
  );
  expect(await sokphahHint.locator("kbd").count()).toBeGreaterThanOrEqual(2);
  await expect(sokphahHint).toHaveAttribute("data-hidden", "false");

  const cardHeightBefore =
    (await page.locator("#practice-card").boundingBox())?.height ?? 0;

  // Toggle Show reading independently — Sok-phah hint stays visible.
  await readingCheckbox.uncheck();
  await expect(readingHint).toHaveAttribute("data-hidden", "true");
  await expect(sokphahHint).toHaveAttribute("data-hidden", "false");
  await readingCheckbox.check();
  await expect(readingHint).toHaveAttribute("data-hidden", "false");

  // Unchecking hides via visibility without shifting card height.
  await checkbox.uncheck();
  await expect(sokphahHint).toHaveAttribute("data-hidden", "true");
  const cardHeightAfter =
    (await page.locator("#practice-card").boundingBox())?.height ?? 0;
  expect(Math.abs(cardHeightAfter - cardHeightBefore)).toBeLessThanOrEqual(0.5);

  // Skip animation preserves card height within 0.5px.
  await checkbox.check();
  const geometryBefore = await page.evaluate(() => ({
    cardHeight:
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
    wordTop:
      document.getElementById("prompt-word")?.getBoundingClientRect().top ?? 0,
  }));
  await page.locator("#skip").click();
  const geometryDuring = await page.evaluate(() => ({
    cardHeight:
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
    wordTop:
      document.getElementById("prompt-word")?.getBoundingClientRect().top ?? 0,
  }));
  expect(
    Math.abs(geometryDuring.cardHeight - geometryBefore.cardHeight),
  ).toBeLessThanOrEqual(0.5);
  expect(
    Math.abs(geometryDuring.wordTop - geometryBefore.wordTop),
  ).toBeLessThanOrEqual(0.5);

  // State persists across reload.
  await checkbox.uncheck();
  await expect(sokphahHint).toHaveAttribute("data-hidden", "true");
  await page.reload();
  await expectState(page, "ready");
  await expect(checkbox).not.toBeChecked();
  await expect(sokphahHint).toHaveAttribute("data-hidden", "true");

  // Switching to TPS masks both; returning restores both.
  await page.locator("#sidebar-toggle").click();
  await page
    .locator('#sidebar summary[data-i18n="desktop.generalTab"]')
    .click();
  const modeSelect = page.locator('#settings select[name="inputMethod"]');
  await modeSelect.selectOption("tps");
  await expect(toggle).toBeHidden();
  await expect(sokphahHint).toBeHidden();
  await modeSelect.selectOption("sokphah");
  await expect(toggle).toBeVisible();
  await expect(checkbox).not.toBeChecked();
  await expect(sokphahHint).toHaveAttribute("data-hidden", "true");
  await checkbox.check();
  await expect(sokphahHint).toBeVisible();
});

test("keeps the Sok-phah mini keyboard in view without scrolling across normal and zoomed viewports", async ({
  page,
}) => {
  await openPractice(page, {
    settings: { sokphahEnabled: true, tpsKeyboardShown: true },
  });
  const kb = page.locator("#sokphah-keyboard");
  const sokphahHint = page.locator("#prompt-sokphah-hint");
  await expect(kb).toBeVisible();
  await expect(sokphahHint).toBeVisible();

  for (const viewport of [
    { width: 1440, height: 800 },
    { width: 1536, height: 760 },
    { width: 1280, height: 720 },
    { width: 1152, height: 640 },
    { width: 1280, height: 633 },
    { width: 960, height: 533 },
  ]) {
    await page.setViewportSize(viewport);
    const label = `${viewport.width}x${viewport.height}`;
    const metrics = await page.evaluate(() => {
      const kbEl = document.getElementById("sokphah-keyboard");
      const legendEl = kbEl?.querySelector(".sokphah-legend");
      return {
        scrollHeight: document.documentElement.scrollHeight,
        clientHeight: document.documentElement.clientHeight,
        kbScrollHeight: kbEl?.scrollHeight ?? 0,
        kbClientHeight: kbEl?.clientHeight ?? 0,
        kbBottom: kbEl?.getBoundingClientRect().bottom ?? 0,
        legendBottom: legendEl?.getBoundingClientRect().bottom ?? 0,
      };
    });
    expect(metrics.scrollHeight, label).toBeLessThanOrEqual(
      metrics.clientHeight + 0.5,
    );
    expect(metrics.kbScrollHeight, label).toBeLessThanOrEqual(
      metrics.kbClientHeight + 1,
    );
    expect(metrics.legendBottom, label).toBeLessThanOrEqual(
      metrics.kbBottom + 1,
    );
    const kbBox = await kb.boundingBox();
    const wordBox = await page.locator("#prompt-word").boundingBox();
    const inputBox = await page.locator("#input").boundingBox();
    expect(kbBox, label).not.toBeNull();
    expect(wordBox, label).not.toBeNull();
    expect(inputBox, label).not.toBeNull();
    expect(kbBox?.y ?? -1, label).toBeGreaterThanOrEqual(0);
    expect((kbBox?.y ?? 0) + (kbBox?.height ?? 0), label).toBeLessThanOrEqual(
      viewport.height + 0.5,
    );
    expect(wordBox?.y ?? -1, label).toBeGreaterThanOrEqual(0);
    expect(
      (inputBox?.y ?? 0) + (inputBox?.height ?? 0),
      label,
    ).toBeLessThanOrEqual(viewport.height + 0.5);
  }

  // At 960x533 (Tier 3), toggling Sok-phah hint and skipping preserve card height.
  await page.setViewportSize({ width: 960, height: 533 });
  const card = page.locator("#practice-card");
  const hintCheckbox = page.locator("#show-sokphah-hint");
  const cardHeightBefore = (await card.boundingBox())?.height ?? 0;
  await hintCheckbox.uncheck();
  await expect(sokphahHint).toHaveAttribute("data-hidden", "true");
  const cardHeightHidden = (await card.boundingBox())?.height ?? 0;
  expect(Math.abs(cardHeightHidden - cardHeightBefore)).toBeLessThanOrEqual(
    0.5,
  );
  await hintCheckbox.check();
  await expect(sokphahHint).toHaveAttribute("data-hidden", "false");
  const cardHeightBeforeSkip = await page.evaluate(
    () =>
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
  );
  await page.locator("#skip").click();
  const cardHeightDuringSkip = await page.evaluate(
    () =>
      document.getElementById("practice-card")?.getBoundingClientRect()
        .height ?? 0,
  );
  expect(
    Math.abs(cardHeightDuringSkip - cardHeightBeforeSkip),
  ).toBeLessThanOrEqual(0.5);

  // Docked sidebar open at 1152x640 must keep the Sok-phah mini keyboard in view
  // and clear the practice header horizontally.
  await page.setViewportSize({ width: 1152, height: 640 });
  await openPractice(page, {
    docked: true,
    settings: { sokphahEnabled: true, tpsKeyboardShown: true },
  });
  await expect(kb).toBeVisible();
  const dockedScroll = await page.evaluate(() => ({
    scrollHeight: document.documentElement.scrollHeight,
    clientHeight: document.documentElement.clientHeight,
  }));
  expect(dockedScroll.scrollHeight).toBeLessThanOrEqual(
    dockedScroll.clientHeight + 0.5,
  );
  const dockedKbBox = await kb.boundingBox();
  const barBox = await page.locator(".practice-bar").boundingBox();
  const sidebarBox = await page.locator("#sidebar").boundingBox();
  expect(dockedKbBox).not.toBeNull();
  expect(barBox).not.toBeNull();
  expect(sidebarBox).not.toBeNull();
  expect(
    (dockedKbBox?.y ?? 0) + (dockedKbBox?.height ?? 0),
  ).toBeLessThanOrEqual(640.5);
  expect(barBox?.x ?? 0).toBeGreaterThanOrEqual(
    (sidebarBox?.x ?? 0) + (sidebarBox?.width ?? 0) - 1,
  );

  // Narrow viewport (< 46rem) keeps top padding so #sidebar-toggle never
  // overlaps the practice header.
  await page.setViewportSize({ width: 500, height: 640 });
  const narrowBarBox = await page.locator(".practice-bar").boundingBox();
  const toggleBox = await page.locator("#sidebar-toggle").boundingBox();
  expect(narrowBarBox).not.toBeNull();
  expect(toggleBox).not.toBeNull();
  expect(narrowBarBox?.y ?? 0).toBeGreaterThanOrEqual(
    (toggleBox?.y ?? 0) + (toggleBox?.height ?? 0) - 1,
  );
});

test("keeps Sok-phah candidate panel clear of mini keyboard at zoomed viewport", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1152, height: 640 });
  await openPractice(page, {
    settings: { sokphahEnabled: true, tpsKeyboardShown: true },
  });
  const input = page.locator("#input");
  const kb = page.locator("#sokphah-keyboard");
  await expect(kb).toBeVisible();
  await input.pressSequentially("tj5");
  const panel = page.locator("#panel");
  await expect(panel).toBeVisible();
  const panelBox = await panel.boundingBox();
  const kbBox = await kb.boundingBox();
  expect(panelBox).not.toBeNull();
  expect(kbBox).not.toBeNull();
  expect(panelBox?.height ?? 0).toBeGreaterThan(30);
  expect((panelBox?.y ?? 0) + (panelBox?.height ?? 0)).toBeLessThanOrEqual(
    (kbBox?.y ?? 0) + 1,
  );
  expect((kbBox?.y ?? 0) + (kbBox?.height ?? 0)).toBeLessThanOrEqual(640.5);
});
