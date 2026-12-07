// Light/dark appearance of the extension overlay (`overlay.css`): follows
// `prefers-color-scheme` under Automatic, pins via `data-theme` from
// Appearance, updates live from the options page, and stays insulated from
// universal `color-scheme` rules on the host page.

import {
  A,
  chip,
  expect,
  openTyping,
  overlay,
  preedit,
  storeSettings,
  test,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Page} Page */
/** @typedef {{ panelBg: string, surfaceBg: string, text: string }} Palette */

const FIELDS = `${A}/fields.html`;

/** @type {Palette} */
const LIGHT = {
  panelBg: "rgba(246, 246, 248, 0.72)",
  surfaceBg: "rgb(253, 253, 253)",
  text: "rgb(17, 17, 17)",
};

/** @type {Palette} */
const DARK = {
  panelBg: "rgba(44, 44, 46, 0.72)",
  surfaceBg: "rgb(17, 17, 17)",
  text: "rgb(250, 250, 250)",
};

/**
 * Polls computed palette colours of `#panel`, `#preedit`, and `#chip`.
 * @param {Page} page
 * @param {Palette} palette
 * @returns {Promise<void>}
 */
async function expectOverlayPalette(page, palette) {
  const panel = overlay(page).locator("#panel");
  await expect(panel).toBeVisible();
  await expect(preedit(page)).toBeVisible();
  await expect(chip(page)).toBeVisible();
  await expect
    .poll(() =>
      panel.evaluate((element) => getComputedStyle(element).backgroundColor),
    )
    .toBe(palette.panelBg);
  await expect
    .poll(() =>
      preedit(page).evaluate((element) => {
        const style = getComputedStyle(element);
        return {
          backgroundColor: style.backgroundColor,
          color: style.color,
        };
      }),
    )
    .toEqual({ backgroundColor: palette.surfaceBg, color: palette.text });
  await expect
    .poll(() =>
      chip(page).evaluate(
        (element) => getComputedStyle(element).backgroundColor,
      ),
    )
    .toBe(palette.surfaceBg);
}

test("Automatic appearance follows prefers-color-scheme", async ({
  context,
  worker,
  page,
}) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await openTyping(context, worker, page, FIELDS, "#text");
  await page.keyboard.type("taiuan");
  await expectOverlayPalette(page, DARK);

  await page.emulateMedia({ colorScheme: "light" });
  await expectOverlayPalette(page, LIGHT);
});

test("Appearance pins light or dark and updates live from the options page", async ({
  context,
  worker,
  page,
}) => {
  await page.emulateMedia({ colorScheme: "light" });
  await storeSettings(worker, { candidateAppearanceMode: "dark" });
  const field = await openTyping(context, worker, page, FIELDS, "#text");
  await page.keyboard.type("taiuan");
  await expect(overlay(page)).toHaveAttribute("data-theme", "dark");
  await expectOverlayPalette(page, DARK);

  await page.emulateMedia({ colorScheme: "dark" });
  const id = new URL(worker.url()).host;

  const optionsLight = await context.newPage();
  await optionsLight.goto(`chrome-extension://${id}/options.html`);
  await optionsLight
    .locator('select[name="candidateAppearanceMode"]')
    .selectOption("light");
  await expect(overlay(page)).toHaveAttribute("data-theme", "light");
  await optionsLight.close();

  await page.bringToFront();
  await field.click();
  await page.keyboard.type("taiuan");
  await expectOverlayPalette(page, LIGHT);

  const optionsAuto = await context.newPage();
  await optionsAuto.goto(`chrome-extension://${id}/options.html`);
  await optionsAuto
    .locator('select[name="candidateAppearanceMode"]')
    .selectOption("auto");
  await expect(overlay(page)).not.toHaveAttribute("data-theme");
  await optionsAuto.close();

  await page.bringToFront();
  await field.click();
  await page.keyboard.type("taiuan");
  await expectOverlayPalette(page, DARK);
});

test("a site's universal color-scheme rule cannot force the overlay light", async ({
  context,
  worker,
  page,
}) => {
  await page.emulateMedia({ colorScheme: "dark" });
  const field = await openTyping(context, worker, page, FIELDS, "#text");
  await page.evaluate(() => {
    const style = document.createElement("style");
    style.textContent = "* { color-scheme: light !important; }";
    document.head.append(style);
  });

  await page.keyboard.type("taiuan");
  expect(
    await overlay(page).evaluate(
      (element) => getComputedStyle(element).colorScheme,
    ),
  ).toBe("light");
  await expectOverlayPalette(page, DARK);

  await page.emulateMedia({ colorScheme: "light" });
  await storeSettings(worker, { candidateAppearanceMode: "dark" });
  await expect(overlay(page)).toHaveAttribute("data-theme", "dark");
  await field.click();
  await page.keyboard.type("taiuan");
  expect(
    await overlay(page).evaluate(
      (element) => getComputedStyle(element).colorScheme,
    ),
  ).toBe("light");
  await expectOverlayPalette(page, DARK);
});
