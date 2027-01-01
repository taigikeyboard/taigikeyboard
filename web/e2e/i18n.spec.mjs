// The display language over the generated strings, and the Font setting.

import { expect, test } from "@playwright/test";

import { CAPTIONS, STRINGS } from "../src/generated/strings.js";
import {
  commitWord,
  expectText,
  firstSection,
  open,
  seedSettings,
  TIER,
  toggle,
} from "./helpers.mjs";

/** @typedef {import("@playwright/test").Page} Page */

/** @param {Page} page */
const rootLang = (page) => page.evaluate(() => document.documentElement.lang);
/** @param {Page} page */
const stored = (page) =>
  page.evaluate(
    () => JSON.parse(localStorage.getItem("taigi.settings") ?? "{}").values,
  );

/**
 * The control of the setting `name`, whatever the language of its label.
 * @param {Page} page
 * @param {string} name
 */
const setting = (page, name) => page.locator(`select[name="${name}"]`);

/**
 * How many faces of `family` the browser takes for `text`: none when its
 * `unicode-range` leaves the text out.
 * @param {Page} page
 * @param {string} family
 * @param {string} text
 * @returns {Promise<number>}
 */
const facesFor = (page, family, text) =>
  page.evaluate(
    async ([name, sample]) =>
      (await document.fonts.load(`16px "${name}"`, sample)).length,
    /** @type {const} */ ([family, text]),
  );

for (const [locale, title, lang] of [
  ["en-US", "General", "en"],
  ["ja-JP", "一般", "ja"],
  ["zh-TW", "一般", "nan-Hant-TW"],
  ["fr-FR", "一般", "nan-Hant-TW"],
]) {
  test.describe(locale, () => {
    test.use({ locale });

    test(`Automatic follows the browser: ${title}`, async ({ page }) => {
      await page.goto("/index.html");
      await expect(firstSection(page)).toHaveText(title);
      expect(await rootLang(page)).toBe(lang);
    });
  });
}

test("Display Language redraws the page and survives a reload", async ({
  page,
}) => {
  await open(page);
  await setting(page, "displayLanguage").selectOption("tailo");
  const plainText = page.locator('[data-format="text"]');
  // trace: web.plainText / web.ready / desktop.menuSettings tailo values.
  await expect(plainText).toHaveText("Sûn bûn-jī");
  await expect(page.locator("#message")).toHaveText("Ē-sái phah-jī");
  await expect(toggle(page)).toHaveAttribute(
    "aria-label",
    "Tâi-gí Khí-puânn Siat-tīng",
  );
  expect(await rootLang(page)).toBe("nan-Latn-tailo");
  await page.reload();
  await expect(plainText).toHaveText("Sûn bûn-jī");
  await expect(setting(page, "displayLanguage")).toHaveValue("tailo");
});

test("the title stays put in every language", async ({ page }) => {
  await open(page, { settings: { displayLanguage: "ja" } });
  await expect(page).toHaveTitle("台語齒盤簿仔紙");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "台語齒盤簿仔紙",
  );
});

test("the session speaks the page's language", async ({ page }) => {
  // trace: Ctrl+Alt+C → `switched_label`, settings.pojMode in the Hanji map.
  const editor = await open(page, { settings: { displayLanguage: "hanji" } });
  await editor.press(`${TIER}+c`);
  await expect(page.locator("#message")).toHaveText("白話字");
});

test("an unknown language tag reads as Hanji, as the session reads it", async ({
  page,
}) => {
  const editor = await open(page, { settings: { displayLanguage: "xx" } });
  await expect(firstSection(page)).toHaveText("一般");
  await editor.press(`${TIER}+c`);
  await expect(page.locator("#message")).toContainText("白話字");
});

test("a language change drops the session's text", async ({ page }) => {
  const editor = await open(page);
  await editor.press(`${TIER}+c`);
  await expect(page.locator("#message")).toContainText("Pe̍h-ōe-jī");
  await setting(page, "displayLanguage").selectOption("ja");
  await expect(page.locator("#message")).toHaveText("");
});

test("kana and Extension G reach the selected font", async ({ page }) => {
  await open(page, { settings: { fontType: "iansui" } });
  expect(await facesFor(page, "Iansui", "レ")).toBe(1);
  expect(await facesFor(page, "Iansui", "\u{308FB}")).toBe(1);
});

test("the markup's English stays unseen until it is translated", async ({
  page,
}) => {
  await seedSettings(page, { displayLanguage: "ja" });
  await page.route("**/ime.js", (route) => route.abort());
  await page.goto("/index.html");
  await expect(firstSection(page)).toBeHidden();
});

test("the default font is the only one fetched, once for both names", async ({
  page,
}) => {
  /** @type {string[]} */
  const fonts = [];
  page.on("request", (request) => {
    if (request.url().includes("/fonts/")) {
      fonts.push(new URL(request.url()).pathname);
    }
  });
  const editor = await open(page);
  await commitWord(editor);
  await expectText(editor, "台灣");
  // None at all where the machine has Iansui installed (`local()`).
  const others = fonts.filter((path) => !path.endsWith("iansui_regular.woff2"));
  expect(others).toEqual([]);
  expect(fonts.length).toBeLessThanOrEqual(1);
});

for (const [value, family] of [
  ["openHuninn", "jf-openhuninn"],
  ["iansui", "Iansui"],
  ["genYoMin", "GenYoMin2 TW"],
  ["genYoGothic", "GenYoGothic2 TW"],
]) {
  test(`${value} sets the text's Hanji and romanization, the labels' Hanji`, async ({
    page,
  }) => {
    await open(page);
    await setting(page, "fontType").selectOption(value);
    expect(await facesFor(page, family, "台")).toBe(1);
    expect(await facesFor(page, family, "tsi̍t")).toBe(1);
    expect(await facesFor(page, `${family} Hanji`, "台")).toBe(1);
    expect(await facesFor(page, `${family} Hanji`, "tsi̍t")).toBe(0);
    for (const selector of [
      "#text",
      "#title",
      "#preedit",
      "#panel",
      "#ruler",
    ]) {
      await expect(page.locator(selector)).toHaveCSS(
        "font-family",
        new RegExp(`^"?${family}"?,`),
      );
    }
    await expect(page.locator("body")).toHaveCSS(
      "font-family",
      new RegExp(`^"?${family} Hanji"?,`),
    );
  });
}

test("the font is restored before the page's module runs", async ({ page }) => {
  await open(page, { settings: { fontType: "iansui" } });
  await page.route("**/ime.js", (route) => route.abort());
  await page.reload();
  expect(await page.evaluate(() => document.documentElement.dataset.font)).toBe(
    "iansui",
  );
});

test("a chord's write keeps the font and the language", async ({ page }) => {
  const editor = await open(page, {
    settings: { fontType: "iansui", displayLanguage: "ja" },
  });
  await editor.press(`${TIER}+c`);
  await expect.poll(() => stored(page)).toMatchObject({ fontType: "iansui" });
  await expect(firstSection(page)).toHaveText("一般");
  // trace: desktop.menuSettings ja.
  await expect(toggle(page)).toHaveAttribute("title", "TaigiKeyboardの設定");
});

/** @type {ReadonlyArray<readonly [string, string]>} */
const CAPTIONED_GENERAL_ROWS = [
  ["toneInputScheme", "settings.toneSchemeStandardInfo"],
  ["tpsManualConversionEnabled", "settings.tpsManualConversionInfo"],
  ["tpsDirectCandidateWindowEnabled", "settings.tpsDirectCandidateWindowInfo"],
  ["hanLoMixedEnabled", "settings.hanLoMixedInfo"],
  ["literalRomanCandidateEnabled", "desktop.literalRomanCandidateInfo"],
  ["outputBothScripts", "settings.outputBothScriptsInfo"],
  ["khinsiannInHanjiEnabled", "settings.khinsiannInHanjiInfo"],
  ["syllableSeparator", "settings.syllableSeparatorInfo"],
  ["nasalMarkerCaseMode", "settings.nasalMarkerUppercaseInfo"],
  ["autoSpaceEnabled", "settings.autoSpaceInfo"],
  ["hanLoAutoSpaceEnabled", "settings.hanLoAutoSpaceInfo"],
  ["hanLoInWordHyphenEnabled", "settings.hanLoInWordHyphenInfo"],
];

/**
 * @param {Page} page
 * @param {string} name
 */
const settingRow = (page, name) =>
  page.locator("#settings .setting", {
    has: page.locator(`[name="${name}"]`),
  });

/**
 * @param {keyof typeof STRINGS} lang
 * @param {string} key
 * @returns {string}
 */
function stringFor(lang, key) {
  return /** @type {Record<string, string>} */ (STRINGS[lang])[key];
}

test("General settings show inline captions and swap Tone Keys live", async ({
  page,
}) => {
  expect(Object.keys(CAPTIONS)).toHaveLength(13);
  await open(page, { settings: { displayLanguage: "en" } });

  for (const [name, captionKey] of CAPTIONED_GENERAL_ROWS) {
    const note = settingRow(page, name).locator("span[data-i18n] > small");
    await expect(note).toHaveCount(1);
    await expect(note).toHaveText(stringFor("en", captionKey));
  }
  for (const name of [
    "inputMethod",
    "romanization",
    "cAffricateEnabled",
    "displayLanguage",
    "candidateLayout",
  ]) {
    await expect(
      settingRow(page, name).locator("span[data-i18n] > small"),
    ).toHaveCount(0);
  }

  const toneNote = settingRow(page, "toneInputScheme").locator(
    "span[data-i18n] > small",
  );
  await setting(page, "toneInputScheme").selectOption("telex");
  await expect(toneNote).toHaveCount(1);
  await expect(toneNote).toHaveText(
    stringFor("en", "settings.toneSchemeTelexInfo"),
  );

  await setting(page, "toneInputScheme").selectOption("standard");
  await expect(toneNote).toHaveText(
    stringFor("en", "settings.toneSchemeStandardInfo"),
  );

  await setting(page, "toneInputScheme").selectOption("telex");
  await expect(toneNote).toHaveText(
    stringFor("en", "settings.toneSchemeTelexInfo"),
  );
  await page
    .locator(".sidebar-section", { has: setting(page, "toneInputScheme") })
    .getByRole("button", { name: "Reset to Defaults" })
    .click();
  await expect(toneNote).toHaveText(
    stringFor("en", "settings.toneSchemeStandardInfo"),
  );
  await expect(setting(page, "displayLanguage")).toHaveValue("en");
});

test("inline captions update across all five display languages", async ({
  page,
}) => {
  await open(page, { settings: { displayLanguage: "en" } });
  for (const lang of /** @type {const} */ ([
    "hanji",
    "tailo",
    "poj",
    "ja",
    "en",
  ])) {
    await setting(page, "displayLanguage").selectOption(lang);
    for (const [name, captionKey] of CAPTIONED_GENERAL_ROWS) {
      await expect(
        settingRow(page, name).locator("span[data-i18n] > small"),
      ).toHaveText(stringFor(lang, captionKey));
    }
    await setting(page, "toneInputScheme").selectOption("telex");
    await expect(
      settingRow(page, "toneInputScheme").locator("span[data-i18n] > small"),
    ).toHaveText(stringFor(lang, "settings.toneSchemeTelexInfo"));
    await setting(page, "toneInputScheme").selectOption("standard");
  }
  // General section headings translate alongside the rows.
  const generalHeadings = page.locator(
    "#settings .sidebar-section:first-of-type > h3.setting-group:not(.setting-group-nested)",
  );
  await expect(generalHeadings).toHaveText([
    stringFor("en", "settings.outputScriptRoman"),
    stringFor("en", "settings.tpsMode"),
    stringFor("en", "desktop.shortcutSectionOutput"),
    stringFor("en", "settings.autoSpaceSectionTitle"),
    stringFor("en", "settings.candidateWindowSectionTitle"),
  ]);
  await setting(page, "displayLanguage").selectOption("ja");
  await expect(generalHeadings).toHaveText([
    stringFor("ja", "settings.outputScriptRoman"),
    stringFor("ja", "settings.tpsMode"),
    stringFor("ja", "desktop.shortcutSectionOutput"),
    stringFor("ja", "settings.autoSpaceSectionTitle"),
    stringFor("ja", "settings.candidateWindowSectionTitle"),
  ]);
});

test("disabled captioned rows dim both label and caption", async ({ page }) => {
  await open(page, {
    settings: { displayLanguage: "en", candidateDisplayMode: "romanOnly" },
  });
  for (const name of [
    "hanLoMixedEnabled",
    "outputBothScripts",
    "khinsiannInHanjiEnabled",
    "hanLoAutoSpaceEnabled",
    "hanLoInWordHyphenEnabled",
  ]) {
    const row = settingRow(page, name);
    await expect(row.locator("input")).toBeDisabled();
    const opacity = await row
      .locator("span[data-i18n]")
      .evaluate((el) => Number.parseFloat(getComputedStyle(el).opacity));
    expect(opacity).toBeLessThan(1);
  }
  const enabledOpacity = await settingRow(page, "autoSpaceEnabled")
    .locator("span[data-i18n]")
    .evaluate((el) => Number.parseFloat(getComputedStyle(el).opacity));
  expect(enabledOpacity).toBe(1);
});
