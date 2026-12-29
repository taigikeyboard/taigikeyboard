// Unit tests for the typing practice state machine, masked settings store,
// answer checker, and real-WASM reachability + keystroke verification.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  activeTargetScript,
  checkPracticeAnswer,
  createPracticeSettingsStore,
  formatRomanWithSeparator,
  PRACTICE_DEFAULT_DICTIONARY_SETTINGS,
  PRACTICE_DISABLED_SETTINGS,
  PRACTICE_LOCKED_SETTINGS,
  PracticeSession,
} from "../src/practice_session.js";
import { PRACTICE_WORDS } from "../src/practice_words.js";
import { initSync, Session } from "../target/pkg/taigi_web.js";
import { cancel, lastOf, press, type } from "./keys.mjs";

/** @typedef {import("../types/shared.d.ts").SettingsDocument} SettingsDocument */
/** @typedef {import("../types/shared.d.ts").SettingsStore} SettingsStore */
/** @typedef {import("../types/shared.d.ts").PracticeWord} PracticeWord */

const dictionaries = new URL("../../assets/dictionaries/", import.meta.url);

initSync({
  module: readFileSync(
    new URL("../target/pkg/taigi_web_bg.wasm", import.meta.url),
  ),
});

/** @param {Record<string, string | boolean>} [initial] */
function memoryStore(initial = {}) {
  /** @type {SettingsDocument} */
  let stored = { revision: 1, values: { ...initial } };
  /** @type {SettingsStore} */
  const raw = {
    read: () => ({ ...stored, values: { ...stored.values } }),
    write: (json) => {
      stored = /** @type {SettingsDocument} */ (JSON.parse(json));
    },
  };
  return {
    raw,
    peek: () => stored,
    setExternal: (/** @type {SettingsDocument} */ doc) => {
      stored = doc;
    },
  };
}

/**
 * Finds the practice word matching `hanji`.
 * @param {string} hanji
 * @returns {PracticeWord}
 */
function wordOf(hanji) {
  const found = PRACTICE_WORDS.find((word) => word.hanji === hanji);
  assert.ok(found, `missing word ${hanji}`);
  return found;
}

/**
 * Converts a display TL or POJ reading into numeric ASCII keystrokes for the
 * engine.
 * @param {string} roman
 * @returns {string}
 */
function tlToKeys(roman) {
  const parts = [];
  for (const rawSyl of roman.split(/[- ]+/).filter(Boolean)) {
    const nfc = rawSyl.normalize("NFC");
    let tone = "";
    let letters = "";
    for (const ch of nfc.normalize("NFD")) {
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
 * Installs production dictionaries into a fresh WASM session.
 * @param {string} [settingsJson]
 * @returns {Session}
 */
function createLoadedSession(settingsJson = "{}") {
  const session = new Session(settingsJson, "linux", "en");
  for (const name of session.dictionaryFiles()) {
    session.addDictionary(name, readFileSync(new URL(name, dictionaries)));
  }
  assert.ok(session.install() > 0n);
  return session;
}

test("createPracticeSettingsStore locks masked and dictionary keys without clobbering stored values", () => {
  const mem = memoryStore({
    inputMode: "tl",
    khinsiannInHanjiEnabled: true,
    hanLoInWordHyphenEnabled: true,
    outputBothScripts: true,
    lkkDictEnabled: true,
    customDictEnabled: true,
    moeDictEnabled: false,
    iTaigiDictEnabled: true,
    variantEnabled: true,
    devDictEnabled: false,
    autoSpaceEnabled: true,
    hanLoAutoSpaceEnabled: true,
  });
  const practiceStore = createPracticeSettingsStore(mem.raw);

  const read = practiceStore.read();
  for (const key of PRACTICE_DISABLED_SETTINGS) {
    assert.equal(read.values[key], false);
  }
  for (const key of PRACTICE_DEFAULT_DICTIONARY_SETTINGS) {
    assert.equal(Object.hasOwn(read.values, key), false);
  }
  assert.equal(read.values.autoSpaceEnabled, true);
  assert.equal(read.values.hanLoAutoSpaceEnabled, true);

  // Writing a chord update (reply.settings) preserves every saved value.
  practiceStore.write(
    JSON.stringify({
      revision: 2,
      values: {
        ...read.values,
        inputMode: "poj",
      },
    }),
  );
  assert.equal(mem.peek().values.inputMode, "poj");
  assert.equal(mem.peek().values.khinsiannInHanjiEnabled, true);
  assert.equal(mem.peek().values.hanLoInWordHyphenEnabled, true);
  assert.equal(mem.peek().values.outputBothScripts, true);
  assert.equal(mem.peek().values.lkkDictEnabled, true);
  assert.equal(mem.peek().values.customDictEnabled, true);
  assert.equal(mem.peek().values.moeDictEnabled, false);
  assert.equal(mem.peek().values.iTaigiDictEnabled, true);
  assert.equal(mem.peek().values.variantEnabled, true);
  assert.equal(mem.peek().values.devDictEnabled, false);

  // Concurrent edit in another tab turning one masked key off is preserved.
  mem.setExternal({
    revision: 3,
    values: {
      inputMode: "poj",
      khinsiannInHanjiEnabled: false,
      outputBothScripts: true,
      lkkDictEnabled: true,
      moeDictEnabled: true,
    },
  });
  practiceStore.write(JSON.stringify({ revision: 4, values: {} }));
  assert.equal(mem.peek().values.khinsiannInHanjiEnabled, false);
  assert.equal(mem.peek().values.outputBothScripts, true);
  assert.equal(mem.peek().values.lkkDictEnabled, true);
  assert.equal(mem.peek().values.moeDictEnabled, true);
  assert.equal(
    Object.hasOwn(mem.peek().values, "hanLoInWordHyphenEnabled"),
    false,
  );
  assert.equal(Object.hasOwn(mem.peek().values, "customDictEnabled"), false);
  assert.equal(Object.hasOwn(mem.peek().values, "variantEnabled"), false);
});

test("activeTargetScript mirrors engine script precedence across modes", () => {
  assert.equal(activeTargetScript({}), "hanji");
  assert.equal(
    activeTargetScript({ inputMode: "tps", candidateDisplayMode: "romanOnly" }),
    "hanji",
  );
  assert.equal(
    activeTargetScript({ inputMode: "tps", candidateWindowEnabled: false }),
    "tps",
  );
  assert.equal(
    activeTargetScript({ inputMode: "poj", candidateDisplayMode: "romanOnly" }),
    "poj",
  );
  assert.equal(
    activeTargetScript({
      inputMode: "tl",
      candidateDisplayMode: "sideBySide",
      isTranslateSwapped: false,
    }),
    "tl",
  );
  assert.equal(
    activeTargetScript({
      inputMode: "poj",
      candidateDisplayMode: "combined",
      isTranslateSwapped: false,
    }),
    "hanji",
  );
  assert.equal(
    activeTargetScript({ inputMode: "tl", candidateWindowEnabled: false }),
    "tl",
  );
});

test("formatRomanWithSeparator handles hyphen, space, none, and khinsiann runs", () => {
  assert.equal(formatRomanWithSeparator("tâi-uân", "hyphen"), "tâi-uân");
  assert.equal(formatRomanWithSeparator("tâi-uân", "space"), "tâi uân");
  assert.equal(formatRomanWithSeparator("tâi-uân", "none"), "tâiuân");
  assert.equal(formatRomanWithSeparator("tńg--lâi", "hyphen"), "tńg--lâi");
  assert.equal(formatRomanWithSeparator("tńg--lâi", "space"), "tńg ·lâi");
  assert.equal(formatRomanWithSeparator("tńg--lâi", "none"), "tńg·lâi");
});

test("checkPracticeAnswer handles Hanji, Romanization, POJ nasal case, and TPS", () => {
  const taiuan = wordOf("台灣");
  const tnglai = wordOf("轉來");
  const huannhi = wordOf("歡喜");

  assert.equal(checkPracticeAnswer("", taiuan, {}), "empty");
  assert.equal(checkPracticeAnswer("   ", taiuan, {}), "empty");
  assert.equal(checkPracticeAnswer("台", taiuan, {}), "prefix");
  assert.equal(checkPracticeAnswer("台灣", taiuan, {}), "match");
  assert.equal(checkPracticeAnswer("台灣 ", taiuan, {}), "match");
  assert.equal(checkPracticeAnswer("臺", taiuan, {}), "mismatch");

  // Romanization ignores separator and case / POJ uppercase nasal, keeps tones strict
  const romanValues = { inputMode: "tl", isTranslateSwapped: false };
  assert.equal(checkPracticeAnswer("tâi ", taiuan, romanValues), "prefix");
  assert.equal(checkPracticeAnswer("tâi-uân", taiuan, romanValues), "match");
  assert.equal(checkPracticeAnswer("tâi uân ", taiuan, romanValues), "match");
  assert.equal(checkPracticeAnswer("tâiuân", taiuan, romanValues), "match");
  assert.equal(checkPracticeAnswer("tài-uân", taiuan, romanValues), "mismatch");
  assert.equal(checkPracticeAnswer("tńg ·lâi", tnglai, romanValues), "match");
  assert.equal(
    checkPracticeAnswer("HOA\u1d3a HÍ", huannhi, {
      inputMode: "poj",
      isTranslateSwapped: false,
    }),
    "match",
  );

  // Multi-reading word accepts only its primary reading in romanization/TPS modes
  const sinkhu = wordOf("身軀");
  assert.equal(checkPracticeAnswer("sin-khu", sinkhu, romanValues), "match");
  assert.equal(checkPracticeAnswer("hun-su", sinkhu, romanValues), "mismatch");
  assert.equal(
    checkPracticeAnswer("sin-khu", sinkhu, {
      inputMode: "poj",
      isTranslateSwapped: false,
    }),
    "match",
  );
  assert.equal(
    checkPracticeAnswer("hun-su", sinkhu, {
      inputMode: "poj",
      isTranslateSwapped: false,
    }),
    "mismatch",
  );
  const anne = wordOf("按呢");
  assert.equal(checkPracticeAnswer("án-ne", anne, romanValues), "match");
  assert.equal(checkPracticeAnswer("án-ni", anne, romanValues), "mismatch");

  // TPS raw Bopomofo accepts primary reading with or without neutral dot, folds
  // ㆳ -> ㆪ, and folds entering-tone spacing dot after ㆴㆵㆻㆷ before stripping spaces
  const tpsRaw = { inputMode: "tps", candidateWindowEnabled: false };
  const thinnting = wordOf("天頂");
  const takke = wordOf("逐家");
  assert.equal(checkPracticeAnswer("ㄒㄧㄣ ㄎㄨ", sinkhu, tpsRaw), "match");
  assert.equal(checkPracticeAnswer("ㄏㄨㄣ ㄙㄨ", sinkhu, tpsRaw), "mismatch");
  assert.equal(checkPracticeAnswer("ㄉㆭˋ ˙ㄌㄞˊ", tnglai, tpsRaw), "match");
  assert.equal(checkPracticeAnswer("ㄉㆭˋㄌㄞˊ", tnglai, tpsRaw), "match");
  assert.equal(checkPracticeAnswer("ㄉㄞˊ", taiuan, tpsRaw), "prefix");
  assert.equal(checkPracticeAnswer("ㄉㄞˊ ㄨㄢˊ", taiuan, tpsRaw), "match");
  assert.equal(checkPracticeAnswer("ㄊㆳ ㄉㄧㄥˋ", thinnting, tpsRaw), "match");
  assert.equal(checkPracticeAnswer("ㄉㄚㆻ˙ ㄍㆤ", takke, tpsRaw), "match");
  assert.equal(checkPracticeAnswer("ㄉㄚㆻ ˙ㄍㆤ", takke, tpsRaw), "mismatch");
});

test("PRACTICE_LOCKED_SETTINGS covers every Manage Dictionaries control in practice.html", () => {
  const html = readFileSync(
    new URL("../src/practice.html", import.meta.url),
    "utf8",
  );
  const summaryMarker = 'data-i18n="desktop.dictionarySourcesLink"';
  const summaryAt = html.indexOf(summaryMarker);
  assert.ok(summaryAt >= 0, "missing Manage Dictionaries summary");
  const sectionEnd = html.indexOf("</details>", summaryAt);
  assert.ok(sectionEnd > summaryAt, "missing </details>");
  const section = html.slice(summaryAt, sectionEnd);
  const names = Array.from(
    section.matchAll(/<input[^>]*\bname="([^"]+)"/g),
    (match) => match[1],
  );
  assert.ok(
    names.length >= 25,
    `expected >=25 dictionary inputs, got ${names.length}`,
  );
  const locked = new Set(PRACTICE_LOCKED_SETTINGS);
  const missing = names.filter((name) => !locked.has(name));
  assert.deepEqual(missing, []);
});

test("PracticeSession handles timer expiry, word target completion, draw-bag repeats, skip, and reset", () => {
  const sample = PRACTICE_WORDS.slice(0, 3);
  const timed = new PracticeSession(sample, {
    mode: "time",
    target: 60,
    random: () => 0.1,
  });
  assert.equal(timed.status, "ready");
  assert.equal(timed.snapshot(5000).remainingMs, 60000);
  assert.equal(timed.snapshot(5000).upcoming.length, 2);
  timed.startIfReady(1000);
  assert.equal(timed.status, "running");
  assert.equal(timed.completeCurrent(31000, "台灣"), false);
  const mid = timed.snapshot(31000);
  assert.equal(mid.completed, 1);
  assert.equal(mid.completedChars, 2);
  assert.equal(mid.wpm, 2);
  assert.equal(mid.cpm, 4);
  assert.equal(mid.remainingMs, 30000);
  assert.equal(timed.tick(61000), true);
  assert.equal(timed.status, "finished");

  const words = new PracticeSession(sample, {
    mode: "words",
    target: 2,
    random: () => 0.5,
  });
  words.skipCurrent(100, "台灣");
  assert.equal(words.status, "ready");
  assert.equal(words.snapshot(100).skipped, 1);
  assert.equal(words.completeCurrent(1000, "按呢"), false);
  assert.equal(words.completeCurrent(3000, "台灣"), true);
  const done = words.snapshot(3000);
  assert.equal(done.status, "finished");
  assert.equal(done.completed, 2);
  assert.equal(done.skipped, 1);
  assert.equal(done.history.length, 3);
  words.reset();
  assert.equal(words.status, "ready");
  assert.equal(words.snapshot(5000).completed, 0);

  // Draw-bag never repeats the same word back-to-back across reshuffles
  const bag = new PracticeSession(sample, {
    mode: "words",
    target: 30,
    random: () => 0,
  });
  let prev = bag.current.hanji;
  for (let i = 0; i < 20; i += 1) {
    bag.completeCurrent(1000 + i * 500, prev);
    assert.notEqual(bag.current.hanji, prev);
    prev = bag.current.hanji;
  }
});

test("WASM: every word in PRACTICE_WORDS is reachable with locked default dicts and lkk/custom off", () => {
  assert.equal(PRACTICE_WORDS.length, 158);
  const mem = memoryStore({
    lkkDictEnabled: true,
    customDictEnabled: true,
    moeDictEnabled: false,
    devDictEnabled: false,
    iTaigiDictEnabled: true,
    variantEnabled: true,
  });
  const practiceStore = createPracticeSettingsStore(mem.raw);
  const session = createLoadedSession(JSON.stringify(practiceStore.read()));
  /** @type {string[]} */
  const unreachable = [];
  for (const word of PRACTICE_WORDS) {
    const reading = word.readings[0];
    const keys = tlToKeys(reading.tl);
    const replies = type(session, keys);
    const last = replies.at(-1);
    const table = last && lastOf(last, "lookupTable");
    const found = Boolean(
      table?.cells.some((cell) => cell.text === word.hanji),
    );
    if (!found) {
      unreachable.push(`${word.hanji} (${reading.tl} -> ${keys})`);
    }
    cancel(session);
  }
  assert.deepEqual(unreachable, []);

  // lkkDictEnabled is forced off: 啥mih / 啥 mih must not appear.
  const siannReplies = type(session, "siann2mih4");
  const siannTable = lastOf(
    siannReplies.at(-1) ?? { handled: false, emits: [] },
    "lookupTable",
  );
  assert.equal(
    siannTable?.cells.some((cell) => /mih/i.test(cell.text)),
    false,
    `expected no lkk Han-Lo candidate in ${JSON.stringify(siannTable?.cells)}`,
  );
  cancel(session);

  /** @param {import("../types/shared.d.ts").Reply} reply */
  const committedText = (reply) =>
    reply.emits
      .filter((emit) => emit.type === "commit")
      .map((emit) => emit.text)
      .join("");

  /** @param {Record<string, string | boolean>} tpsValues */
  const checkTpsPool = (tpsValues) => {
    const tpsSession = createLoadedSession(
      JSON.stringify({ values: tpsValues }),
    );
    /** @type {string[]} */
    const mismatched = [];
    for (const word of PRACTICE_WORDS) {
      const sequence = word.readings[0].tps
        .normalize("NFD")
        .trim()
        .replace(/\s+/g, " ")
        .replaceAll("\u02d9", "")
        .replaceAll("\u0307", "\u02d9");
      tpsSession.disarmAutoSpace();
      let committed = "";
      for (const glyph of Array.from(sequence)) {
        if (glyph === " ") {
          committed += committedText(press(tpsSession, " ", "Space"));
        } else {
          committed += committedText(JSON.parse(tpsSession.tpsKeyPress(glyph)));
        }
      }
      committed += committedText(press(tpsSession, "Enter", "Enter"));
      if (checkPracticeAnswer(committed, word, tpsValues) !== "match") {
        mismatched.push(
          `${word.hanji} (${word.readings[0].tps} -> ${JSON.stringify(committed)})`,
        );
      }
      cancel(tpsSession);
    }
    return mismatched;
  };

  assert.deepEqual(
    checkTpsPool({ inputMode: "tps", candidateWindowEnabled: false }),
    [],
  );
  assert.deepEqual(
    checkTpsPool({
      inputMode: "tps",
      candidateWindowEnabled: false,
      tpsAutoCorrectToneEightDotEnabled: false,
    }),
    [],
  );
});

test("WASM: masked settings and dictionary locks stay active while underlying storage stays untouched", () => {
  const mem = memoryStore({
    khinsiannInHanjiEnabled: true,
    hanLoAutoSpaceEnabled: true,
    hanLoInWordHyphenEnabled: true,
    autoSpaceEnabled: true,
    outputBothScripts: true,
    lkkDictEnabled: true,
    customDictEnabled: true,
    moeDictEnabled: false,
    devDictEnabled: false,
    iTaigiDictEnabled: true,
    variantEnabled: true,
  });
  const practiceStore = createPracticeSettingsStore(mem.raw);
  const initialValues = practiceStore.read().values;
  const session = createLoadedSession(JSON.stringify(practiceStore.read()));

  /** @param {import("../types/shared.d.ts").Reply} reply */
  const committedText = (reply) =>
    reply.emits
      .filter((emit) => emit.type === "commit")
      .map((emit) => emit.text)
      .join("");

  // 轉來: khinsiannInHanjiEnabled is masked off, so engine commits plain 轉來.
  type(session, "tng2lai5");
  const tngCommit = committedText(press(session, "Enter", "Enter"));
  assert.equal(tngCommit, "轉來");
  assert.equal(
    checkPracticeAnswer(tngCommit, wordOf("轉來"), initialValues),
    "match",
  );

  // 台灣: outputBothScripts is masked off -> "台灣" (no brackets), reachable because devDictEnabled uses default true.
  session.disarmAutoSpace();
  type(session, "taiuan");
  const taiCommit = committedText(press(session, "Enter", "Enter"));
  assert.equal(taiCommit, "台灣");
  assert.equal(
    checkPracticeAnswer(taiCommit, wordOf("台灣"), initialValues),
    "match",
  );

  // Ctrl+Alt+C chord flips TL -> POJ; writing reply.settings keeps every saved value intact.
  const chordReply = press(session, "c", "KeyC", { ctrl: true, alt: true });
  assert.ok(chordReply.settings);
  practiceStore.write(chordReply.settings);
  assert.equal(mem.peek().values.inputMode, "poj");
  assert.equal(mem.peek().values.khinsiannInHanjiEnabled, true);
  assert.equal(mem.peek().values.hanLoInWordHyphenEnabled, true);
  assert.equal(mem.peek().values.outputBothScripts, true);
  assert.equal(mem.peek().values.lkkDictEnabled, true);
  assert.equal(mem.peek().values.customDictEnabled, true);
  assert.equal(mem.peek().values.moeDictEnabled, false);
  assert.equal(mem.peek().values.devDictEnabled, false);
  assert.equal(mem.peek().values.iTaigiDictEnabled, true);
  assert.equal(mem.peek().values.variantEnabled, true);

  // Romanization output with Space separator.
  practiceStore.write(
    JSON.stringify({
      ...practiceStore.read(),
      values: {
        ...practiceStore.read().values,
        inputMode: "tl",
        isTranslateSwapped: false,
        syllableSeparator: "space",
      },
    }),
  );
  session.setSettings(JSON.stringify(practiceStore.read()));
  session.disarmAutoSpace();
  type(session, "taiuan");
  const romanCommit = committedText(press(session, "Enter", "Enter"));
  assert.equal(romanCommit, "tâi uân ");
  assert.equal(
    checkPracticeAnswer(
      romanCommit,
      wordOf("台灣"),
      practiceStore.read().values,
    ),
    "match",
  );

  // TPS raw Bopomofo mode (candidateWindowEnabled = false).
  const tpsValues = {
    ...practiceStore.read().values,
    inputMode: "tps",
    candidateWindowEnabled: false,
  };
  session.setSettings(JSON.stringify({ values: tpsValues }));
  session.disarmAutoSpace();
  type(session, "296j06");
  const tpsCommit = committedText(press(session, "Enter", "Enter"));
  assert.equal(
    checkPracticeAnswer(tpsCommit, wordOf("台灣"), tpsValues),
    "match",
    `TPS commit ${JSON.stringify(tpsCommit)} did not match 台灣`,
  );
});

test('practice.html keeps <form id="settings"> byte-identical to index.html', () => {
  /** @param {string} html */
  const extractForm = (html) => {
    const start = html.indexOf('<form id="settings">');
    assert.ok(start >= 0, 'missing <form id="settings">');
    const end = html.indexOf("</form>", start);
    assert.ok(end > start, "missing </form>");
    return html.slice(start, end + "</form>".length);
  };
  const indexHtml = readFileSync(
    new URL("../src/index.html", import.meta.url),
    "utf8",
  );
  const practiceHtml = readFileSync(
    new URL("../src/practice.html", import.meta.url),
    "utf8",
  );
  assert.equal(extractForm(practiceHtml), extractForm(indexHtml));
});
