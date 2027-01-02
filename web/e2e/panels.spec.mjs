// The TPS key panel, the Telex guide, the symbol picker through the candidate panel, and the
// a11y rows of docs/architecture/web-roadmap.md § Phase 5.

import { expect, test } from "@playwright/test";

import {
  candidates,
  expectNotText,
  expectText,
  open,
  panel,
  preedit,
  setRootTextSize,
  TIER,
  textOf,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Locator} Locator */
/** @typedef {import("@playwright/test").Page} Page */

/** @param {Page} page */
const keyPanel = (page) => page.locator("#tps-keyboard");
/**
 * @param {Page} page
 * @param {string} glyph
 */
const cap = (page, glyph) =>
  page.locator(`#tps-keyboard button[data-glyph="${glyph}"]`);
/** @param {Page} page */
const shownSetting = (page) =>
  page.getByRole("checkbox", { name: "Show Mini Keyboard" });
const typingTps = { inputMode: "tps", tpsKeyboardShown: true };
/**
 * The bottom half of a cap, its bare layer.
 */
const bareLayer = { position: { x: 10, y: 35 } };

test("the chord shows and hides the key panel, and a reload keeps it", async ({
  page,
}) => {
  // No `settings`: a seed would run again on the reload. Ctrl+Alt+P = ToggleTps.
  const editor = await open(page);
  await editor.press(`${TIER}+p`);
  await expect(keyPanel(page)).toBeHidden();
  await editor.press(`${TIER}+j`);
  await expect(keyPanel(page)).toBeVisible();
  await page.reload();
  await expect(cap(page, "ㄅ")).toBeVisible();
  await editor.press(`${TIER}+j`);
  await expect(keyPanel(page)).toBeHidden();
});

test("the panel's chord leaves a composition standing", async ({ page }) => {
  const editor = await open(page, { settings: { inputMode: "tps" } });
  await editor.press("8");
  await editor.press(`${TIER}+j`);
  await expect(preedit(page)).toContainText("ㄚ");
  await expectText(editor, "");
});

test("the panel follows the mode, and the choice waits for the way back", async ({
  page,
}) => {
  // trace: Ctrl+Alt+P = ToggleTps; `tpsKeyboardShown` is kept.
  const editor = await open(page, { settings: typingTps });
  await expect(keyPanel(page)).toBeVisible();
  await editor.press(`${TIER}+p`);
  await expect(keyPanel(page)).toBeHidden();
  await expect(shownSetting(page)).toBeDisabled();
  await expect(shownSetting(page)).toBeChecked();
  await editor.press(`${TIER}+p`);
  await expect(keyPanel(page)).toBeVisible();
  await expect(shownSetting(page)).toBeEnabled();
});

test("the sidebar row shows the panel", async ({ page }) => {
  await open(page, { settings: { inputMode: "tps" } });
  await shownSetting(page).check();
  await expect(keyPanel(page)).toBeVisible();
});

test("the panel leaves the text on screen", async ({ page }) => {
  const editor = await open(page, { settings: typingTps });
  await expect(editor).toBeInViewport();
  await expect(cap(page, "ㄅ")).toBeInViewport();
});

/** @param {Page} page */
const guide = (page) => page.locator("#telex-guide");

test("the guide's chord shows and hides its card, and a reload keeps it", async ({
  page,
}) => {
  // No `settings`: a seed would run again on the reload. Ctrl+Alt+/ =
  // ShowTelexGuide; English `settings.toneSchemeTelex` = "Telex",
  // `desktop.telexGuideTone` = "Tone {tone}", ROWS[0] = x → "1 / 4".
  const editor = await open(page);
  await expect(guide(page)).toBeHidden();
  await editor.press(`${TIER}+/`);
  await expect(guide(page)).toBeVisible();
  await expect(guide(page).locator("h2")).toHaveText("Telex");
  await expect(guide(page).locator("dt").first()).toHaveText("x");
  await expect(guide(page).locator("dd").first()).toHaveText("Tone 1 / 4");
  await expect(panel(page)).toBeHidden();
  await page.reload();
  // The rows are the session's: wait for them, not for the page.
  await expect(guide(page)).toBeVisible();
  await expect(guide(page).locator("h2")).toHaveText("Telex");
  await editor.press(`${TIER}+/`);
  await expect(guide(page)).toBeHidden();
});

test("the guide floats over the editor and moves nothing", async ({ page }) => {
  const editor = await open(page);
  const before = await editor.boundingBox();
  await editor.press(`${TIER}+/`);
  await expect(guide(page).locator("h2")).toHaveText("Telex");
  expect(await editor.boundingBox()).toEqual(before);
  const card = await guide(page).boundingBox();
  expect(before).not.toBeNull();
  expect(card).not.toBeNull();
  const b = /** @type {NonNullable<typeof before>} */ (before);
  const c = /** @type {NonNullable<typeof card>} */ (card);
  expect(c.y + c.height).toBeLessThanOrEqual(b.y + b.height);
});

test("the guide stays up beside the candidate list", async ({ page }) => {
  const editor = await open(page, { settings: { telexGuideShown: true } });
  await editor.pressSequentially("tai");
  await expect(candidates(page).first()).toBeVisible();
  await expect(guide(page)).toBeVisible();
  await expect(candidates(page).first()).not.toHaveText(/Telex/);
  await editor.press("Escape");
  await expect(guide(page)).toBeVisible();
});

test("the guide goes under TPS and comes back after", async ({ page }) => {
  // trace: Ctrl+Alt+P = ToggleTps; `is_telex_guide_wanted`.
  const editor = await open(page, { settings: { telexGuideShown: true } });
  await editor.press(`${TIER}+p`);
  await expect(guide(page)).toBeHidden();
  await editor.press(`${TIER}+p`);
  await expect(guide(page)).toBeVisible();
});

test("the guide is spelled in the display language", async ({ page }) => {
  // trace: Hanji `desktop.telexGuideTone` = "第 {tone} 調"; English "Tone {tone}".
  await open(page, { settings: { telexGuideShown: true } });
  await page.locator('select[name="displayLanguage"]').selectOption("hanji");
  await expect(guide(page).locator("dd").first()).toHaveText("第 1 / 4 調");
});

test("a click types the bare glyph, and the focus stays", async ({ page }) => {
  const editor = await open(page, { settings: typingTps });
  await cap(page, "ㄚ").click(bareLayer);
  await expect(preedit(page)).toContainText("ㄚ");
  await expect(editor).toBeFocused();
  await expectText(editor, "");
});

test("the top half or a held Shift types the Shift glyph", async ({ page }) => {
  // trace: tps_layout.rs KEYS '1' → ㄅ, '!' → ㆠ, '8' → ㄚ, '*' → ㆩ.
  await open(page, { settings: typingTps });
  await cap(page, "ㄅ").click({ position: { x: 10, y: 3 } });
  await expect(preedit(page)).toContainText("ㆠ");
  await cap(page, "ㄚ").click({ modifiers: ["Shift"] });
  await expect(preedit(page)).toContainText("ㆩ");
});

test("a click on a cap keeps the running composition", async ({ page }) => {
  const editor = await open(page, { settings: typingTps });
  await editor.press("1");
  await cap(page, "ㄚ").click(bareLayer);
  await expect(preedit(page)).toContainText("ㄅㄚ");
  await expectText(editor, "");
});

test("a key lights its cap for a moment", async ({ page }) => {
  const editor = await open(page, { settings: typingTps });
  await editor.press("8");
  await expect(cap(page, "ㄚ")).toHaveAttribute("data-lit");
  await expect(cap(page, "ㄚ")).not.toHaveAttribute("data-lit");
});

test("both Shift caps show ⇧, flash on tap, and stay lit while held", async ({
  page,
}) => {
  const editor = await open(page, { settings: typingTps });
  const left = page.locator('#tps-keyboard button[data-shift="left"]');
  const right = page.locator('#tps-keyboard button[data-shift="right"]');
  await expect(left).toContainText("⇧");
  await expect(right).toContainText("⇧");

  // Quick tap flashes then extinguishes. The page notes the flash itself: it
  // can be over between two of Playwright's looks.
  for (const shift of [left, right]) {
    await shift.evaluate((button) => {
      new MutationObserver(() => {
        if (button.hasAttribute("data-lit")) {
          button.setAttribute("data-was-lit", "");
        }
      }).observe(button, { attributeFilter: ["data-lit"] });
    });
  }
  await editor.press("ShiftLeft");
  await expect(left).toHaveAttribute("data-was-lit");
  await expect(left).not.toHaveAttribute("data-lit");

  await editor.press("ShiftRight");
  await expect(right).toHaveAttribute("data-was-lit");
  await expect(right).not.toHaveAttribute("data-lit");

  // Hold past both FLASH_MS (150 ms) and SHIFT_TAP_MAX_MILLISECONDS (500 ms)
  // so the cap stays lit while held and releasing does not toggle English mode.
  await page.keyboard.down("ShiftLeft");
  await expect(left).toHaveAttribute("data-lit");
  await page.waitForTimeout(550);
  await expect(left).toHaveAttribute("data-lit");
  await page.keyboard.up("ShiftLeft");
  await expect(left).not.toHaveAttribute("data-lit");

  // Clicking on-screen ⇧ with nothing composed stays in Taigi, and cycles a
  // pending TPS glyph.
  await left.click();
  await editor.press("1");
  await expect(preedit(page)).toContainText("ㄅ");
  await left.click();
  await expect(preedit(page)).toContainText("ㆠ");
  await right.click();
  await expect(preedit(page)).toContainText("ㆴ");
});

test("swap bopomofo keys switch updates the mini keyboard live and remaps typing", async ({
  page,
}) => {
  const editor = await open(page, { settings: typingTps });
  const swapSwitch = page.locator('input[name="tpsSwapBopomofoKeysEnabled"]');
  const swapDisclosure = page.locator("[data-tps-swap-toggle]");

  // Default OFF: `t` cap shows `ㆴ`, `1` shift shows `ㆠ`, no `'` cap, disclosure hidden.
  await expect(swapSwitch).toBeEnabled();
  await expect(swapSwitch).not.toBeChecked();
  await expect(swapDisclosure).toBeHidden();
  await expect(page.locator("[data-tps-swap-rule]:not([hidden])")).toHaveCount(
    0,
  );
  await expect(cap(page, "ㆴ")).toBeVisible();
  await expect(page.locator("#tps-keyboard .tps-cap-hint")).toHaveCount(0);
  await expect(cap(page, "ㄅ")).toHaveAttribute("data-shift-glyph", "ㆠ");
  await expect(
    page.locator("#tps-keyboard .tps-row").nth(2).locator(".tps-cap"),
  ).toHaveCount(10);

  // Enable standalone keys: disclosure button appears collapsed; 7 sub-toggles stay hidden until clicked.
  await swapSwitch.check();
  await expect(swapDisclosure).toBeVisible();
  await expect(swapDisclosure).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("[data-tps-swap-rule]:not([hidden])")).toHaveCount(
    0,
  );
  await expect(cap(page, "ㆠ")).toBeVisible();
  await expect(cap(page, "ㆡ")).toBeVisible();
  await expect(cap(page, "ㆣ")).toBeVisible();
  await expect(cap(page, "ㆢ")).toBeVisible();
  await expect(cap(page, "ㆰ")).toBeVisible();
  await expect(cap(page, "ㆱ")).toBeVisible();
  await expect(cap(page, "ㄫ")).toHaveAttribute("data-shift-glyph", "ㆭ");
  await expect(cap(page, "ㄫ").locator(".tps-cap-hint")).toHaveText("ㄥ");
  await expect(cap(page, "ㄎ")).not.toHaveAttribute("data-shift-glyph");
  await expect(cap(page, "ㄅ")).toHaveAttribute("data-shift-glyph", "ㆴ");
  await expect(cap(page, "ㄉ")).toHaveAttribute("data-shift-glyph", "ㆵ");
  await expect(cap(page, "ㄍ")).toHaveAttribute("data-shift-glyph", "ㆻ");
  await expect(cap(page, "ㄏ")).toHaveAttribute("data-shift-glyph", "ㆷ");
  await expect(cap(page, "ㄇ")).toHaveAttribute("data-shift-glyph", "ㆬ");
  await expect(cap(page, "ㄋ")).toHaveAttribute("data-shift-glyph", "ㄣ");
  await expect(
    page.locator("#tps-keyboard .tps-row").nth(2).locator(".tps-cap"),
  ).toHaveCount(11);

  // Clicking the disclosure button unfolds the 7 nested sub-toggles.
  await swapDisclosure.click();
  await expect(swapDisclosure).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("[data-tps-swap-rule]:not([hidden])")).toHaveCount(
    7,
  );

  // Unchecking the `'` sub-toggle drops the 11th cap while keeping the other swaps active.
  const omSubToggle = page.locator('input[name="tpsSwapBopomofoOmEnabled"]');
  await omSubToggle.uncheck();
  await expect(
    page.locator("#tps-keyboard .tps-row").nth(2).locator(".tps-cap"),
  ).toHaveCount(10);
  await expect(cap(page, "ㆠ")).toBeVisible();
  await omSubToggle.check();
  await expect(
    page.locator("#tps-keyboard .tps-row").nth(2).locator(".tps-cap"),
  ).toHaveCount(11);

  // Clicking the disclosure button again collapses the 7 nested sub-toggles.
  await swapDisclosure.click();
  await expect(swapDisclosure).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("[data-tps-swap-rule]:not([hidden])")).toHaveCount(
    0,
  );

  // Typing `t g b z` types `ㆢ ㆣ ㆡ ㆠ`, clicking the new `'` cap types `ㆱ`.
  await editor.focus();
  await editor.press("t");
  await expect(preedit(page)).toContainText("ㆢ");
  await editor.press("Escape");
  await editor.press("g");
  await expect(preedit(page)).toContainText("ㆣ");
  await editor.press("Escape");
  await editor.press("b");
  await expect(preedit(page)).toContainText("ㆡ");
  await editor.press("Escape");
  await editor.press("z");
  await expect(preedit(page)).toContainText("ㆠ");
  await editor.press("Escape");
  await cap(page, "ㆱ").click(bareLayer);
  await expect(preedit(page)).toContainText("ㆱ");
  await editor.press("Escape");

  // Platform punctuation chord (`Alt+'` on macOS, `Control+'` elsewhere) types `、`.
  const punctMod = process.platform === "darwin" ? "Alt" : "Control";
  await editor.press(`${punctMod}+Quote`);
  await expectText(editor, "、");

  // Turn OFF: disclosure and nested rows hide and mini keyboard reverts live.
  await swapSwitch.uncheck();
  await expect(swapDisclosure).toBeHidden();
  await expect(page.locator("[data-tps-swap-rule]:not([hidden])")).toHaveCount(
    0,
  );
  await expect(cap(page, "ㆴ")).toBeVisible();
  await expect(page.locator("#tps-keyboard .tps-cap-hint")).toHaveCount(0);
  await expect(cap(page, "ㄅ")).toHaveAttribute("data-shift-glyph", "ㆠ");
  await expect(
    page.locator("#tps-keyboard .tps-row").nth(2).locator(".tps-cap"),
  ).toHaveCount(10);
});

// A phone-wide cap stops at 1 / 12.5 of the window while the reader's font
// size grows the text: every glyph keeps a pixel clear of its cap's edges.
test("a phone's caps hold their glyphs at a large text size", async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await open(page, { settings: typingTps, docked: false });
  for (const size of ["100%", "125%", "200%"]) {
    // The root size a browser's default font setting would give.
    await setRootTextSize(page, size);
    const tight = await keyPanel(page).evaluate((root) =>
      [...root.querySelectorAll(".tps-cap span")]
        .filter((part) => part.textContent !== "")
        .filter((part) => {
          const range = document.createRange();
          range.selectNodeContents(part);
          const text = range.getBoundingClientRect();
          const box = /** @type {Element} */ (
            part.parentElement
          ).getBoundingClientRect();
          return (
            text.left < box.left + 1 ||
            text.right > box.right - 1 ||
            text.top < box.top ||
            text.bottom > box.bottom
          );
        })
        .map((part) => part.textContent),
    );
    expect(tight, size).toEqual([]);
  }
});

test("the caps are out of the tab order", async ({ page, browserName }) => {
  test.skip(browserName === "webkit", "Tab skips buttons in WebKit on a Mac");
  const editor = await open(page, { settings: typingTps });
  await editor.press("Tab");
  const isOnCap = await page.evaluate(
    () => document.activeElement?.closest("#tps-keyboard") !== null,
  );
  expect(isOnCap).toBe(false);
});

test("a slot key writes a symbol, and it leads the next picker", async ({
  page,
}) => {
  const editor = await open(page);
  await editor.press(`${TIER}+,`);
  await editor.press("ArrowDown");
  const second = (await candidates(page).nth(1).textContent()) ?? "";
  await editor.press("Enter");
  await expect(panel(page)).toBeHidden();
  const symbol = await textOf(editor);
  expect(second).toContain(symbol);
  await page.reload();
  await expect(editor).toHaveAttribute("contenteditable", "true");
  await editor.press(`${TIER}+,`);
  await expect(candidates(page).first()).toContainText(symbol);
});

test("a click on a symbol selects it and Enter writes it", async ({ page }) => {
  const editor = await open(page);
  await editor.press(`${TIER}+,`);
  const cell = candidates(page).nth(2);
  await cell.click();
  await expect(cell).toHaveAttribute("aria-current", "true");
  await expectText(editor, "");
  await editor.press("Enter");
  await expect(panel(page)).toBeHidden();
  await expectNotText(editor, "");
});

/**
 * What a cell says aloud: its drawn parts, apart.
 * @param {Locator} cell
 * @returns {Promise<string>}
 */
const readCell = (cell) =>
  cell.evaluate((element) =>
    Array.from(element.children, ({ textContent }) => textContent)
      .filter(Boolean)
      .join(" "),
  );

test("the live region says one cell and goes quiet with the list", async ({
  page,
}) => {
  const editor = await open(page);
  const spoken = page.locator("#spoken");
  await expect(spoken).toHaveAttribute("aria-live", "polite");
  await editor.pressSequentially("taiuan");
  await expect(spoken).toHaveText(await readCell(candidates(page).first()));
  await editor.press("ArrowDown");
  await expect(spoken).toHaveText(
    await readCell(page.locator('#candidates [aria-current="true"]')),
  );
  await editor.press("Enter");
  await editor.press("Enter");
  await expect(spoken).toHaveText("");
});

test("reduced motion stops the sidebar sliding", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page);
  const duration = await page.evaluate(() => {
    const sidebar = document.getElementById("sidebar");
    return sidebar ? getComputedStyle(sidebar).transitionDuration : null;
  });
  expect(duration).toBe("0s");
});
