// Pure state machine, settings masking store, prompt formatter, and answer
// checker for `/practice.html`. Touches no DOM at load so Node unit and WASM
// integration tests import it directly.

/** @typedef {import("../types/shared.d.ts").PracticeCheckStatus} PracticeCheckStatus */
/** @typedef {import("../types/shared.d.ts").PracticeConfig} PracticeConfig */
/** @typedef {import("../types/shared.d.ts").PracticeHistoryItem} PracticeHistoryItem */
/** @typedef {import("../types/shared.d.ts").PracticeMode} PracticeMode */
/** @typedef {import("../types/shared.d.ts").PracticePrompt} PracticePrompt */
/** @typedef {import("../types/shared.d.ts").PracticeScriptMode} PracticeScriptMode */
/** @typedef {import("../types/shared.d.ts").PracticeSnapshot} PracticeSnapshot */
/** @typedef {import("../types/shared.d.ts").PracticeStatus} PracticeStatus */
/** @typedef {import("../types/shared.d.ts").PracticeWord} PracticeWord */
/** @typedef {import("../types/shared.d.ts").SettingsDocument} SettingsDocument */
/** @typedef {import("../types/shared.d.ts").SettingsStore} SettingsStore */
/** @typedef {import("../types/shared.d.ts").SettingsValue} SettingsValue */

/**
 * Settings forced off during typing practice so commits and word pools stay
 * predictable without changing what the writing page keeps in
 * `taigi.settings`.
 *
 * @type {readonly string[]}
 */
export const PRACTICE_DISABLED_SETTINGS = Object.freeze([
  "outputBothScripts",
  "khinsiannInHanjiEnabled",
  "hanLoInWordHyphenEnabled",
  "lkkDictEnabled",
  "customDictEnabled",
]);

/**
 * Dictionary toggles locked to their compiled defaults during typing practice
 * (deleted from the effective document on read without altering what
 * `taigi.settings` keeps for the writing page).
 *
 * @type {readonly string[]}
 */
export const PRACTICE_DEFAULT_DICTIONARY_SETTINGS = Object.freeze([
  "moeDictEnabled",
  "kautianAltReadingEnabled",
  "kautianAccentLukangEnabled",
  "kautianAccentSansiaEnabled",
  "kautianAccentTaipakEnabled",
  "kautianAccentGilanEnabled",
  "kautianAccentTainanEnabled",
  "kautianAccentKaohsiungEnabled",
  "kautianAccentKinmenEnabled",
  "kautianAccentMakungEnabled",
  "kautianAccentSintikEnabled",
  "kautianAccentTaichungEnabled",
  "kautianNameAppendixEnabled",
  "newwordDictEnabled",
  "kunggeDictEnabled",
  "sttiDictEnabled",
  "iTaigiDictEnabled",
  "taiwanJapanDictEnabled",
  "taiHuaDictEnabled",
  "taiwanPlantDictEnabled",
  "variantEnabled",
  "khiin",
  "khpooDictEnabled",
  "devDictEnabled",
]);

/**
 * Every setting key whose stored value is preserved untouched across practice
 * writes.
 *
 * @type {readonly string[]}
 */
export const PRACTICE_LOCKED_SETTINGS = Object.freeze([
  ...PRACTICE_DISABLED_SETTINGS,
  ...PRACTICE_DEFAULT_DICTIONARY_SETTINGS,
]);

/** @type {readonly number[]} */
export const TIME_PRESETS = Object.freeze([30, 60, 120]);
/** @type {readonly number[]} */
export const WORD_PRESETS = Object.freeze([15, 30, 50]);

export const DEFAULT_TIME_TARGET = 60;
export const DEFAULT_WORD_TARGET = 30;
const PREVIEW_COUNT = 2;
const KHINSIANN_DOT = "\u00b7";
const TPS_NEUTRAL_MARK = "\u02d9";
const POJ_NASAL_UPPER = "\u1d3a";
const POJ_NASAL_LOWER = "\u207f";

/**
 * Returns a copy of `document` with forced-off keys set to `false` and
 * default-locked dictionary keys omitted so controls and the engine use
 * compiled defaults.
 *
 * @param {SettingsDocument} document
 * @returns {SettingsDocument}
 */
export function maskPracticeDocument(document) {
  /** @type {Record<string, SettingsValue>} */
  const values = { ...document.values };
  for (const key of PRACTICE_DISABLED_SETTINGS) {
    values[key] = false;
  }
  for (const key of PRACTICE_DEFAULT_DICTIONARY_SETTINGS) {
    delete values[key];
  }
  return { ...document, values };
}

/**
 * Restores the original stored value (or key absence) of every locked key
 * from `stored` into a copy of `next`.
 *
 * @param {SettingsDocument} next
 * @param {SettingsDocument} stored
 * @returns {SettingsDocument}
 */
export function restoreMaskedKeys(next, stored) {
  /** @type {Record<string, SettingsValue>} */
  const values = { ...next.values };
  for (const key of PRACTICE_LOCKED_SETTINGS) {
    if (Object.hasOwn(stored.values, key)) {
      values[key] = stored.values[key];
    } else {
      delete values[key];
    }
  }
  return { ...next, values };
}

/**
 * Wraps `rawStore` so `Settings` and `Session` always see the three masked
 * keys as `false`, while every write re-reads `rawStore` and preserves their
 * saved values (including across shortcut-chord `adopt()` and section resets).
 *
 * @param {SettingsStore} rawStore
 * @returns {SettingsStore}
 */
export function createPracticeSettingsStore(rawStore) {
  return {
    read() {
      return maskPracticeDocument(rawStore.read());
    },
    write(json) {
      const next = /** @type {SettingsDocument} */ (JSON.parse(json));
      const stored = rawStore.read();
      rawStore.write(JSON.stringify(restoreMaskedKeys(next, stored)));
    },
  };
}

/**
 * Whether Sok-phah shorthand typing is currently active under `values`
 * (orthogonal to TL/POJ and masked off while TPS is selected).
 *
 * @param {Record<string, SettingsValue>} values
 * @returns {boolean}
 */
export function isTypingSokphah(values) {
  return values.sokphahEnabled === true && values.inputMode !== "tps";
}

/**
 * Derives the active target output script from settings values, mirroring
 * `SettingsDocument` and `engine/composing/src/commit_text.rs`.
 *
 * @param {Record<string, SettingsValue>} values
 * @returns {PracticeScriptMode}
 */
export function activeTargetScript(values) {
  const inputMode =
    values.inputMode === "poj" || values.inputMode === "tps"
      ? values.inputMode
      : "tl";
  const candidateWindowEnabled = values.candidateWindowEnabled !== false;
  if (inputMode === "tps") {
    return candidateWindowEnabled ? "hanji" : "tps";
  }
  const displayMode =
    values.candidateDisplayMode === "combined" ||
    values.candidateDisplayMode === "romanOnly"
      ? values.candidateDisplayMode
      : "sideBySide";
  const isHanjiFirst = values.isTranslateSwapped !== false;
  if (
    !candidateWindowEnabled ||
    displayMode === "romanOnly" ||
    (displayMode === "sideBySide" && !isHanjiFirst)
  ) {
    return inputMode;
  }
  return "hanji";
}

/**
 * Formats a canonical hyphenated romanization string with the chosen
 * `syllableSeparator` (`hyphen` / `space` / `none`), matching
 * `engine/phonetics/src/separators.rs` `syllable_joiner_display`.
 *
 * @param {string} roman
 * @param {SettingsValue | undefined} separator
 * @returns {string}
 */
export function formatRomanWithSeparator(roman, separator) {
  const joiner = separator === "space" ? " " : separator === "none" ? "" : null;
  if (joiner === null) {
    return roman;
  }
  let out = "";
  let index = 0;
  while (index < roman.length) {
    if (roman[index] !== "-") {
      out += roman[index];
      index += 1;
      continue;
    }
    let runLen = 0;
    while (roman[index + runLen] === "-") {
      runLen += 1;
    }
    const opensWord = out.length === 0 || out.endsWith(" ");
    const next = roman[index + runLen];
    const closesWord = next === undefined || next === " ";
    if (!opensWord && !closesWord) {
      out += joiner;
    }
    out += KHINSIANN_DOT.repeat(Math.floor(runLen / 2));
    index += runLen;
  }
  return out;
}

/**
 * Builds the prompt target, optional reading hint, and optional Sok-phah key
 * hint for `word` under the active settings document values.
 *
 * @param {PracticeWord} word
 * @param {Record<string, SettingsValue>} values
 * @param {(tl: string) => string} [resolveSokphahHint]
 * @returns {PracticePrompt}
 */
export function renderPracticePrompt(word, values, resolveSokphahHint) {
  const scriptMode = activeTargetScript(values);
  const primary = word.readings[0];
  const hanji = word.hanji;
  const sokphahHint =
    isTypingSokphah(values) && resolveSokphahHint
      ? resolveSokphahHint(primary.tl)
      : "";
  if (scriptMode === "hanji") {
    const inputMode =
      values.inputMode === "poj" || values.inputMode === "tps"
        ? values.inputMode
        : "tl";
    const hint =
      inputMode === "tps"
        ? primary.tps
        : formatRomanWithSeparator(
            primary[inputMode],
            values.syllableSeparator,
          );
    return { scriptMode, target: hanji, hint, sokphahHint };
  }
  if (scriptMode === "tps") {
    return { scriptMode, target: primary.tps, hint: hanji, sokphahHint };
  }
  return {
    scriptMode,
    target: formatRomanWithSeparator(
      primary[scriptMode],
      values.syllableSeparator,
    ),
    hint: hanji,
    sokphahHint,
  };
}

/**
 * Normalizes a romanization string for comparison: NFC, fold POJ uppercase
 * nasal `ᴺ` to `ⁿ`, lowercase, and drop hyphens, middle dots, and whitespace.
 * Tone diacritics and letters stay strict.
 *
 * @param {string} text
 * @returns {string}
 */
function normalizeRoman(text) {
  return text
    .normalize("NFC")
    .replaceAll(POJ_NASAL_UPPER, POJ_NASAL_LOWER)
    .toLowerCase()
    .replace(/[-\u00b7\s]+/g, "");
}

/**
 * Normalizes a TPS Bopomofo string for comparison: NFC, fold `ㆳ` to `ㆪ`,
 * fold entering-tone spacing dot `˙` (`U+02D9`) after `ㆴㆵㆻㆷ` to combining
 * dot above (`U+0307`) before dropping whitespace.
 *
 * @param {string} text
 * @returns {string}
 */
function normalizeTps(text) {
  return text
    .normalize("NFC")
    .replaceAll("ㆳ", "ㆪ")
    .replace(/([ㆴㆵㆻㆷ])\u02d9/g, "$1\u0307")
    .replace(/\s+/g, "");
}

/**
 * Checks the text currently in the input box against `word` under `values`.
 *
 * @param {string} committed
 * @param {PracticeWord} word
 * @param {Record<string, SettingsValue>} values
 * @returns {PracticeCheckStatus}
 */
export function checkPracticeAnswer(committed, word, values) {
  if (committed.trim().length === 0) {
    return "empty";
  }
  const scriptMode = activeTargetScript(values);
  if (scriptMode === "hanji") {
    const actual = committed.normalize("NFC").replace(/\s+/g, "");
    const expected = word.hanji.normalize("NFC");
    if (actual === expected) {
      return "match";
    }
    return expected.startsWith(actual) ? "prefix" : "mismatch";
  }
  const primary = word.readings[0];
  if (scriptMode === "tps") {
    const actual = normalizeTps(committed);
    const normalized = normalizeTps(primary.tps);
    /** @type {string[]} */
    const accepted = [normalized];
    if (primary.tl.includes("--")) {
      accepted.push(normalized.replaceAll(TPS_NEUTRAL_MARK, ""));
    }
    if (accepted.includes(actual)) {
      return "match";
    }
    return accepted.some((candidate) => candidate.startsWith(actual))
      ? "prefix"
      : "mismatch";
  }
  const actual = normalizeRoman(committed);
  const expected = normalizeRoman(primary[scriptMode]);
  if (actual === expected) {
    return "match";
  }
  return expected.startsWith(actual) ? "prefix" : "mismatch";
}

/**
 * Fisher-Yates shuffle returning a new array.
 *
 * @template T
 * @param {readonly T[]} items
 * @param {() => number} random
 * @returns {T[]}
 */
function shuffle(items, random) {
  const copy = [...items];
  for (let index = copy.length - 1; index > 0; index -= 1) {
    const swap = Math.floor(random() * (index + 1));
    [copy[index], copy[swap]] = [copy[swap], copy[index]];
  }
  return copy;
}

/**
 * Pure typing practice state machine supporting Time and Words modes.
 */
export class PracticeSession {
  /** @type {readonly PracticeWord[]} */
  #words;
  /** @type {() => number} */
  #random;
  /** @type {PracticeMode} */
  #mode;
  /** @type {number} */
  #target;
  /** @type {PracticeStatus} */
  #status = "ready";
  /** @type {number | null} */
  #startedAtMs = null;
  /** @type {number | null} */
  #finishedAtMs = null;
  /** @type {number} */
  #completed = 0;
  /** @type {number} */
  #skipped = 0;
  /** @type {number} */
  #completedChars = 0;
  /** @type {PracticeWord[]} */
  #queue = [];
  /** @type {string | null} */
  #lastQueuedHanji = null;
  /** @type {PracticeHistoryItem[]} */
  #history = [];

  /**
   * @param {readonly PracticeWord[]} words
   * @param {{ mode?: PracticeMode, target?: number, random?: () => number }} [options]
   */
  constructor(
    words,
    { mode = "time", target = DEFAULT_TIME_TARGET, random = Math.random } = {},
  ) {
    if (words.length === 0) {
      throw new Error("practice word pool must not be empty");
    }
    this.#words = words;
    this.#random = random;
    this.#mode = mode;
    this.#target = target;
    this.#ensureQueue(1 + PREVIEW_COUNT);
  }

  /** @returns {PracticeMode} */
  get mode() {
    return this.#mode;
  }

  /** @returns {number} */
  get target() {
    return this.#target;
  }

  /** @returns {PracticeStatus} */
  get status() {
    return this.#status;
  }

  /** @returns {PracticeWord} */
  get current() {
    this.#ensureQueue(1 + PREVIEW_COUNT);
    return this.#queue[0];
  }

  /**
   * Updates mode and target and resets the run.
   *
   * @param {PracticeConfig} config
   * @returns {void}
   */
  setConfig({ mode, target }) {
    this.#mode = mode;
    this.#target = target;
    this.reset();
  }

  /** @returns {void} */
  reset() {
    this.#status = "ready";
    this.#startedAtMs = null;
    this.#finishedAtMs = null;
    this.#completed = 0;
    this.#skipped = 0;
    this.#completedChars = 0;
    this.#queue = [];
    this.#lastQueuedHanji = null;
    this.#history = [];
    this.#ensureQueue(1 + PREVIEW_COUNT);
  }

  /**
   * Starts the clock on the first typing keystroke if the session is ready.
   *
   * @param {number} nowMs
   * @returns {boolean} whether the status transitioned to `"running"`
   */
  startIfReady(nowMs) {
    if (this.#status !== "ready") {
      return false;
    }
    this.#status = "running";
    this.#startedAtMs = nowMs;
    return true;
  }

  /**
   * Advances time-mode expiry. Returns `true` when the run just finished.
   *
   * @param {number} nowMs
   * @returns {boolean}
   */
  tick(nowMs) {
    if (this.#status !== "running" || this.#mode !== "time") {
      return false;
    }
    const limitMs = this.#target * 1000;
    const started = this.#startedAtMs ?? nowMs;
    if (nowMs - started >= limitMs) {
      this.#finishedAtMs = started + limitMs;
      this.#status = "finished";
      return true;
    }
    return false;
  }

  /**
   * Records a matched word and advances, finishing when Words mode reaches
   * its target (or when Time mode has already expired).
   *
   * @param {number} nowMs
   * @param {string} targetText
   * @returns {boolean} whether the run finished on this completion
   */
  completeCurrent(nowMs, targetText) {
    if (this.#status === "finished") {
      return false;
    }
    this.startIfReady(nowMs);
    if (this.tick(nowMs)) {
      return true;
    }
    const word = this.#takeCurrent();
    this.#history.push({ word, target: targetText, skipped: false });
    this.#completed += 1;
    this.#completedChars += Array.from(targetText.replace(/\s+/g, "")).length;
    if (this.#mode === "words" && this.#completed >= this.#target) {
      this.#finishedAtMs = nowMs;
      this.#status = "finished";
      return true;
    }
    return false;
  }

  /**
   * Records the current word as skipped and advances to the next word.
   *
   * @param {number} nowMs
   * @param {string} targetText
   * @returns {boolean} whether the run finished (if Time mode expired)
   */
  skipCurrent(nowMs, targetText) {
    if (this.#status === "finished") {
      return false;
    }
    if (this.tick(nowMs)) {
      return true;
    }
    const word = this.#takeCurrent();
    this.#history.push({ word, target: targetText, skipped: true });
    this.#skipped += 1;
    return false;
  }

  /**
   * Computes a render-ready snapshot as of `nowMs`.
   *
   * @param {number} nowMs
   * @returns {PracticeSnapshot}
   */
  snapshot(nowMs) {
    this.#ensureQueue(1 + PREVIEW_COUNT);
    const elapsedMs =
      this.#startedAtMs === null
        ? 0
        : Math.max(0, (this.#finishedAtMs ?? nowMs) - this.#startedAtMs);
    const remainingMs =
      this.#mode === "time"
        ? Math.max(0, this.#target * 1000 - elapsedMs)
        : null;
    const rateReady =
      elapsedMs >= 500 || (this.#status === "finished" && elapsedMs > 0);
    const minutes = rateReady ? elapsedMs / 60000 : 0;
    return {
      status: this.#status,
      mode: this.#mode,
      target: this.#target,
      elapsedMs,
      remainingMs,
      completed: this.#completed,
      skipped: this.#skipped,
      completedChars: this.#completedChars,
      wpm: minutes > 0 ? Math.round(this.#completed / minutes) : 0,
      cpm: minutes > 0 ? Math.round(this.#completedChars / minutes) : 0,
      current: this.#queue[0],
      upcoming: this.#queue.slice(1, 1 + PREVIEW_COUNT),
      history: [...this.#history],
    };
  }

  /** @returns {PracticeWord} */
  #takeCurrent() {
    this.#ensureQueue(1 + PREVIEW_COUNT);
    const word = /** @type {PracticeWord} */ (this.#queue.shift());
    this.#ensureQueue(1 + PREVIEW_COUNT);
    return word;
  }

  /**
   * @param {number} needed
   * @returns {void}
   */
  #ensureQueue(needed) {
    while (this.#queue.length < needed) {
      const batch = shuffle(this.#words, this.#random);
      if (batch.length > 1 && batch[0].hanji === this.#lastQueuedHanji) {
        const swap = 1 + Math.floor(this.#random() * (batch.length - 1));
        [batch[0], batch[swap]] = [batch[swap], batch[0]];
      }
      this.#queue.push(...batch);
      this.#lastQueuedHanji = batch[batch.length - 1].hanji;
    }
  }
}
