// Typing practice page (`/practice.html`): wires the shared engine session,
// full settings sidebar (with the three interfering keys masked off without
// altering saved values), floating candidate panel, mini keyboard, Telex
// guide, and `PracticeSession` state machine.

import { TitleField } from "./header.js";
import { translate } from "./i18n.js";
import { createSession, dictionaries, keepForOffline } from "./loader.js";
import { Panel } from "./panel.js";
import { hostPlatform } from "./platform.js";
import {
  checkPracticeAnswer,
  createPracticeSettingsStore,
  DEFAULT_TIME_TARGET,
  DEFAULT_WORD_TARGET,
  isTypingSokphah,
  maskPracticeDocument,
  PRACTICE_DEFAULT_DICTIONARY_SETTINGS,
  PRACTICE_DISABLED_SETTINGS,
  PracticeSession,
  renderPracticePrompt,
  TIME_PRESETS,
  WORD_PRESETS,
} from "./practice_session.js";
import { PRACTICE_WORDS } from "./practice_words.js";
import {
  emptyDocument,
  parseStored,
  Settings,
  STORAGE_KEY,
} from "./settings.js";
import { drawShortcuts } from "./shortcuts.js";
import { drawBuild, Sidebar } from "./sidebar.js";
import { SokphahKeyboard } from "./sokphah_keyboard.js";
import { Surface } from "./surface.js";
import { TelexGuide } from "./telex_guide.js";
import { TpsKeyboard } from "./tps_keyboard.js";

/** @typedef {import("./pkg/taigi_web.js").Session} Session */
/** @typedef {import("../types/shared.d.ts").PracticeMode} PracticeMode */
/** @typedef {import("../types/shared.d.ts").Reply} Reply */
/** @typedef {import("../types/shared.d.ts").SettingsDocument} SettingsDocument */
/** @typedef {import("../types/shared.d.ts").SettingsStore} SettingsStore */
/** @typedef {import("../types/shared.d.ts").WireEmit} WireEmit */
/** @typedef {import("../types/shared.d.ts").WireModeLine} WireModeLine */
/** @typedef {import("../types/shared.d.ts").WireShortcuts} WireShortcuts */
/** @typedef {import("../types/shared.d.ts").WireSokphahRow} WireSokphahRow */
/** @typedef {import("../types/shared.d.ts").WireTelexGuide} WireTelexGuide */
/** @typedef {import("../types/shared.d.ts").WireTpsRow} WireTpsRow */

const PRACTICE_PREFS_KEY = "taigi.practice";
const MATCH_FLASH_MS = 220;
const MODE_FLASH_HOLD = 800;
const SLIDE_DURATION_MS = 200;
const SLIDE_EASING = "cubic-bezier(0.22, 1, 0.36, 1)";
const REDUCED_MOTION = window.matchMedia("(prefers-reduced-motion: reduce)");

/**
 * @template {HTMLElement} [T=HTMLElement]
 * @param {string} id
 * @returns {T}
 */
function requireElement(id) {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`missing #${id}`);
  }
  return /** @type {T} */ (element);
}

/** @type {Reply} */
const NOTHING = { handled: true, emits: [] };

/** @type {SettingsStore} */
const RAW_LOCAL_STORE = {
  read() {
    try {
      return parseStored(localStorage.getItem(STORAGE_KEY));
    } catch {
      return emptyDocument();
    }
  },
  write(json) {
    try {
      localStorage.setItem(STORAGE_KEY, json);
    } catch {
      // Blocked storage: the session keeps it for this tab.
    }
  },
};

/**
 * @returns {{ mode: PracticeMode, target: number, showReading: boolean, showSokphahHint: boolean }}
 */
function readPrefs() {
  try {
    const parsed = JSON.parse(
      localStorage.getItem(PRACTICE_PREFS_KEY) ?? "null",
    );
    if (parsed && typeof parsed === "object") {
      const mode = parsed.mode === "words" ? "words" : "time";
      const presets = mode === "words" ? WORD_PRESETS : TIME_PRESETS;
      const fallback =
        mode === "words" ? DEFAULT_WORD_TARGET : DEFAULT_TIME_TARGET;
      const target = presets.includes(parsed.target) ? parsed.target : fallback;
      const showReading = parsed.showReading !== false;
      const showSokphahHint = parsed.showSokphahHint !== false;
      return { mode, target, showReading, showSokphahHint };
    }
  } catch {
    // Damaged or blocked storage.
  }
  return {
    mode: "time",
    target: DEFAULT_TIME_TARGET,
    showReading: true,
    showSokphahHint: true,
  };
}

/**
 * @param {{ mode: PracticeMode, target: number, showReading: boolean, showSokphahHint: boolean }} prefs
 * @returns {void}
 */
function savePrefs(prefs) {
  try {
    localStorage.setItem(PRACTICE_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Blocked storage.
  }
}

const prefs = readPrefs();
const practice = new PracticeSession(PRACTICE_WORDS, {
  mode: prefs.mode,
  target: prefs.target,
});

const editorBox = requireElement("editor");
const inputElement = requireElement("input");
const inputField = new TitleField(inputElement);
const surface = new Surface(inputField, editorBox);
const form = /** @type {HTMLFormElement} */ (requireElement("settings"));
const presetsBox = requireElement("presets");
const modeInputs = /** @type {NodeListOf<HTMLInputElement>} */ (
  document.querySelectorAll('input[name="practiceMode"]')
);
const showReadingInput = /** @type {HTMLInputElement} */ (
  requireElement("show-reading")
);
const sokphahHintToggle = requireElement("sokphah-hint-toggle");
const showSokphahHintInput = /** @type {HTMLInputElement} */ (
  requireElement("show-sokphah-hint")
);
const skipButton = /** @type {HTMLButtonElement} */ (requireElement("skip"));
const restartButton = /** @type {HTMLButtonElement} */ (
  requireElement("restart")
);
const tryAgainButton = /** @type {HTMLButtonElement} */ (
  requireElement("try-again")
);
const statTime = requireElement("stat-time");
const statProgress = requireElement("stat-progress");
const statSpeed = requireElement("stat-speed");
const practiceCard = requireElement("practice-card");
const resultsCard = requireElement("results-card");
const promptOutgoing = requireElement("prompt-outgoing");
const promptWord = requireElement("prompt-word");
const promptHint = requireElement("prompt-hint");
const promptSokphahHint = requireElement("prompt-sokphah-hint");
const promptUpcoming = requireElement("prompt-upcoming");
const startHint = requireElement("start-hint");
const resultPrimary = requireElement("result-primary");
const resultCompleted = requireElement("result-completed");
const resultSkipped = requireElement("result-skipped");
const resultWpm = requireElement("result-wpm");
const resultCpm = requireElement("result-cpm");
const resultMode = requireElement("result-mode");
const historyList = requireElement("history-list");
const notice = requireElement("notice");
const messageSlot = requireElement("message");
const modeFlash = requireElement("mode-flash");
const modeLine = requireElement("mode-line");
const modeName = requireElement("mode-name");
const modeDetail = requireElement("mode-detail");
const progress = /** @type {HTMLProgressElement} */ (
  requireElement("progress")
);
const retryButton = requireElement("retry");
const loadSlot = requireElement("load-slot");

const practiceStore = createPracticeSettingsStore(RAW_LOCAL_STORE);
const panel = new Panel(
  requireElement("panel"),
  requireElement("ruler"),
  requireElement("spoken"),
  (position) => {
    syncHostCursor();
    apply(call((current) => current.clickCandidate(position)));
  },
  (isForward) => {
    apply(call((current) => current.turnPage(isForward)));
  },
  (offset) => {
    run((current) => current.viewportScrolled(offset));
  },
);
globalThis.taigiMeasureCells = (runs) => panel.measure(runs);

const tpsKeyboard = new TpsKeyboard(
  requireElement("tps-keyboard"),
  (glyph) => {
    if (practice.status === "finished" || session === null) {
      return;
    }
    focusInput();
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    startClockOnTyping();
    syncHostCursor();
    apply(call((current) => current.tpsKeyPress(glyph)));
  },
  () => {
    if (practice.status === "finished" || session === null) {
      return;
    }
    focusInput();
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    syncHostCursor();
    apply(call((current) => current.tpsShiftPress()));
  },
);

const sokphahKeyboard = new SokphahKeyboard(
  requireElement("sokphah-keyboard"),
  (key) => {
    if (practice.status === "finished" || session === null) {
      return;
    }
    focusInput();
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    startClockOnTyping();
    syncHostCursor();
    apply(call((current) => current.sokphahKeyPress(key)));
  },
);

const telexGuide = new TelexGuide(requireElement("telex-guide"));
const sidebar = new Sidebar(
  requireElement("sidebar-toggle"),
  requireElement("sidebar"),
);
drawBuild(requireElement("build-commit"), requireElement("build-time"));

const settings = new Settings(form, changeSettings, practiceStore);
disableMaskedControls();

/** @type {Session | null} */
let session = null;
/** @type {boolean} */
let isReady = false;
/** @type {boolean} */
let isComposingForeign = false;
/** @type {[string, Record<string, string> | undefined] | null} */
let said = null;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let modeFlashTimer;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let matchFlashTimer;
/** @type {ReturnType<typeof setInterval> | undefined} */
let tickTimer;
/** @type {Animation[]} */
let promptAnimations = [];

/** @returns {void} */
function cancelPromptAnimations() {
  for (const animation of promptAnimations) {
    animation.cancel();
  }
  promptAnimations = [];
  promptOutgoing.textContent = "";
}

showReadingInput.checked = prefs.showReading;
showSokphahHintInput.checked = prefs.showSokphahHint;
syncModeControls();
renderPractice();

/**
 * Forces the masked settings unchecked/disabled and locks Manage Dictionaries
 * toggles to their compiled defaults after every `Settings.#show()` pass,
 * adding explanatory notes beneath each forced-off label and at the top of
 * the dictionary section.
 *
 * @returns {void}
 */
function disableMaskedControls() {
  const noteText = translate("web.practiceSettingOff");
  for (const name of PRACTICE_DISABLED_SETTINGS) {
    const control = form.elements.namedItem(name);
    if (!(control instanceof HTMLInputElement)) {
      continue;
    }
    control.checked = false;
    control.disabled = true;
    const captionHost = control.parentElement?.querySelector(":scope > span");
    if (!(captionHost instanceof HTMLElement)) {
      continue;
    }
    let note = captionHost.querySelector(":scope > [data-practice-note]");
    if (!(note instanceof HTMLElement)) {
      const created = document.createElement("small");
      created.className = "practice-disabled-note";
      created.dataset.practiceNote = "";
      captionHost.append(created);
      note = created;
    }
    note.textContent = noteText;
  }
  for (const name of PRACTICE_DEFAULT_DICTIONARY_SETTINGS) {
    const control = form.elements.namedItem(name);
    if (!(control instanceof HTMLInputElement)) {
      continue;
    }
    control.checked = control.defaultChecked;
    control.disabled = true;
  }
  const dictSummary = form.querySelector(
    'summary[data-i18n="desktop.dictionarySourcesLink"]',
  );
  const dictSection = dictSummary?.closest("details");
  if (
    dictSummary instanceof HTMLElement &&
    dictSection instanceof HTMLElement
  ) {
    let sectionNote = dictSection.querySelector(
      ":scope > [data-practice-dict-note]",
    );
    if (!(sectionNote instanceof HTMLElement)) {
      const created = document.createElement("p");
      created.className = "practice-disabled-note practice-section-note";
      created.dataset.practiceDictNote = "";
      dictSummary.after(created);
      sectionNote = created;
    }
    sectionNote.textContent = translate("web.practiceDictionariesLocked");
    const resetButton = dictSection.querySelector(".setting-reset");
    if (resetButton instanceof HTMLButtonElement) {
      resetButton.disabled = true;
    }
  }
}

/** @returns {Record<string, import("../types/shared.d.ts").SettingsValue>} */
function currentSettingsValues() {
  return /** @type {SettingsDocument} */ (JSON.parse(settings.json)).values;
}

/** @returns {void} */
function syncModeControls() {
  for (const input of modeInputs) {
    input.checked = input.value === practice.mode;
  }
  const presets = practice.mode === "words" ? WORD_PRESETS : TIME_PRESETS;
  presetsBox.replaceChildren(
    ...presets.map((value) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "preset-button";
      button.dataset.preset = String(value);
      button.setAttribute("aria-pressed", String(practice.target === value));
      button.textContent =
        practice.mode === "words"
          ? translate("web.practiceWords", { count: String(value) })
          : translate("web.practiceSeconds", { count: String(value) });
      button.addEventListener("mousedown", (event) => event.preventDefault());
      button.addEventListener("click", () => {
        if (practice.target === value) {
          return;
        }
        prefs.target = value;
        savePrefs(prefs);
        practice.setConfig({ mode: practice.mode, target: value });
        stopTick();
        clearInputAndSession(true);
        syncModeControls();
        renderPractice();
        focusInput();
      });
      return button;
    }),
  );
}

/** @returns {string} */
function currentModeSummary() {
  const values = currentSettingsValues();
  const inputMode =
    values.inputMode === "poj"
      ? translate("settings.pojMode")
      : values.inputMode === "tps"
        ? translate("settings.tpsMode")
        : translate("settings.tlMode");
  const prompt = renderPracticePrompt(practice.current, values);
  const outputLabel =
    prompt.scriptMode === "hanji"
      ? translate("settings.outputScriptHanji")
      : prompt.scriptMode === "tps"
        ? translate("settings.tpsMode")
        : translate("settings.outputScriptRoman");
  const inputLabel =
    values.sokphahEnabled === true && values.inputMode !== "tps"
      ? `${inputMode} · ${translate("settings.sokPhahMode")}`
      : inputMode;
  return `${inputLabel} → ${outputLabel}`;
}

/**
 * @param {number} ms
 * @returns {string}
 */
function formatSeconds(ms) {
  return `${(ms / 1000).toFixed(1)}s`;
}

/** @returns {void} */
function renderStats() {
  const snapshot = practice.snapshot(performance.now());
  if (snapshot.mode === "time") {
    statTime.textContent = formatSeconds(snapshot.remainingMs ?? 0);
    statProgress.textContent = String(snapshot.completed);
  } else {
    statTime.textContent = formatSeconds(snapshot.elapsedMs);
    statProgress.textContent = `${snapshot.completed} / ${snapshot.target}`;
  }
  statSpeed.textContent = `${snapshot.wpm} ${translate("web.practiceWpmUnit")}`;
}

/**
 * Renders a space-separated Sok-phah key hint (`"tj wzn/wud"`) as
 * per-syllable `<kbd>` keycap chips while keeping plain space-separated
 * `textContent` for copy-paste, screen readers, and tests.
 *
 * @param {HTMLElement} host
 * @param {string} hint
 * @returns {void}
 */
function renderSokphahHint(host, hint) {
  const syllables = hint.split(" ").filter(Boolean);
  if (syllables.length === 0) {
    host.replaceChildren();
    return;
  }
  /** @type {(Node | string)[]} */
  const nodes = [];
  for (const [i, syllable] of syllables.entries()) {
    if (i > 0) {
      nodes.push(" ");
    }
    const group = document.createElement("span");
    group.className = "sokphah-syllable";
    for (const [j, alt] of syllable.split("/").entries()) {
      if (j > 0) {
        const sep = document.createElement("span");
        sep.className = "sokphah-alt-sep";
        sep.textContent = "/";
        group.append(sep);
      }
      const kbd = document.createElement("kbd");
      kbd.textContent = alt;
      group.append(kbd);
    }
    nodes.push(group);
  }
  host.replaceChildren(...nodes);
}

/**
 * @param {boolean} [animateAdvance]
 * @returns {void}
 */
function renderPractice(animateAdvance = false) {
  cancelPromptAnimations();
  const snapshot = practice.snapshot(performance.now());
  const values = currentSettingsValues();
  const isFinished = snapshot.status === "finished";

  practiceCard.hidden = isFinished;
  resultsCard.hidden = !isFinished;
  editorBox.hidden = isFinished;
  skipButton.disabled = isFinished;
  startHint.dataset.hidden = String(snapshot.status !== "ready");

  renderStats();

  if (isFinished) {
    inputElement.contentEditable = "false";
    inputElement.blur();
    resultPrimary.textContent =
      snapshot.mode === "time"
        ? translate("web.practiceWords", { count: String(snapshot.completed) })
        : formatSeconds(snapshot.elapsedMs);
    resultCompleted.textContent = String(snapshot.completed);
    resultSkipped.textContent = String(snapshot.skipped);
    resultWpm.textContent = String(snapshot.wpm);
    resultCpm.textContent = String(snapshot.cpm);
    resultMode.textContent = currentModeSummary();
    historyList.replaceChildren(
      ...snapshot.history.map(({ target, skipped }) => {
        const item = document.createElement("li");
        item.textContent = target;
        if (skipped) {
          item.dataset.skipped = "true";
        }
        return item;
      }),
    );
    return;
  }

  if (session !== null) {
    inputElement.contentEditable = "plaintext-only";
  }

  const shouldAnimate =
    animateAdvance &&
    !REDUCED_MOTION.matches &&
    typeof promptWord.animate === "function";
  const previousTarget = shouldAnimate ? (promptWord.textContent ?? "") : "";
  const prevWordRect = shouldAnimate
    ? promptWord.getBoundingClientRect()
    : null;
  const prevFirstRect = shouldAnimate
    ? (promptUpcoming.children[0]?.getBoundingClientRect() ?? null)
    : null;
  const prevSecondRect = shouldAnimate
    ? (promptUpcoming.children[1]?.getBoundingClientRect() ?? null)
    : null;

  const sokphahActive = isTypingSokphah(values);
  sokphahHintToggle.hidden = !sokphahActive;
  promptSokphahHint.hidden = !sokphahActive;

  const prompt = renderPracticePrompt(
    snapshot.current,
    values,
    (tl) => run((current) => current.sokphahKeyHint(tl)) ?? "",
  );
  promptWord.textContent = prompt.target;
  promptHint.textContent = prompt.hint;
  promptHint.dataset.hidden = String(!prefs.showReading);
  renderSokphahHint(promptSokphahHint, prompt.sokphahHint);
  promptSokphahHint.dataset.hidden = String(!prefs.showSokphahHint);
  promptUpcoming.replaceChildren(
    ...snapshot.upcoming.map((word) => {
      const span = document.createElement("span");
      span.textContent = renderPracticePrompt(word, values).target;
      return span;
    }),
  );

  if (shouldAnimate && prevWordRect !== null) {
    const nextWordRect = promptWord.getBoundingClientRect();
    const stepPx = prevFirstRect
      ? Math.max(24, prevFirstRect.left - nextWordRect.left)
      : Math.max(48, prevWordRect.width + 20);
    promptAnimations.push(
      promptWord.animate(
        [
          { transform: `translateX(${stepPx}px)`, opacity: 0.52 },
          { transform: "translateX(0)", opacity: 1 },
        ],
        { duration: SLIDE_DURATION_MS, easing: SLIDE_EASING },
      ),
    );
    if (previousTarget) {
      promptOutgoing.textContent = previousTarget;
      const outgoingAnimation = promptOutgoing.animate(
        [
          { transform: "translateX(0)", opacity: 0.85 },
          { transform: `translateX(${-stepPx}px)`, opacity: 0 },
        ],
        { duration: 180, easing: SLIDE_EASING },
      );
      outgoingAnimation.onfinish = () => {
        promptOutgoing.textContent = "";
      };
      promptAnimations.push(outgoingAnimation);
    }
    const nextFirst = promptUpcoming.children[0];
    if (nextFirst instanceof HTMLElement) {
      const dx1 = prevSecondRect
        ? Math.max(
            24,
            prevSecondRect.left - nextFirst.getBoundingClientRect().left,
          )
        : stepPx;
      promptAnimations.push(
        nextFirst.animate(
          [
            { transform: `translateX(${dx1}px)`, opacity: 0.3 },
            { transform: "translateX(0)", opacity: 0.52 },
          ],
          { duration: SLIDE_DURATION_MS, easing: SLIDE_EASING },
        ),
      );
    }
    const nextSecond = promptUpcoming.children[1];
    if (nextSecond instanceof HTMLElement) {
      promptAnimations.push(
        nextSecond.animate(
          [
            { transform: `translateX(${stepPx}px)`, opacity: 0 },
            { transform: "translateX(0)", opacity: 0.3 },
          ],
          { duration: SLIDE_DURATION_MS, easing: SLIDE_EASING },
        ),
      );
    }
    if (prefs.showReading) {
      promptAnimations.push(
        promptHint.animate(
          [
            { transform: "translateX(12px)", opacity: 0 },
            { transform: "translateX(0)", opacity: 1 },
          ],
          { duration: 180, easing: SLIDE_EASING },
        ),
      );
    }
    if (sokphahActive && prefs.showSokphahHint) {
      promptAnimations.push(
        promptSokphahHint.animate(
          [
            { transform: "translateX(12px)", opacity: 0 },
            { transform: "translateX(0)", opacity: 1 },
          ],
          { duration: 180, easing: SLIDE_EASING },
        ),
      );
    }
  }
}

/** @returns {void} */
function startTick() {
  if (tickTimer !== undefined) {
    return;
  }
  tickTimer = setInterval(() => {
    const expired = practice.tick(performance.now());
    if (expired) {
      stopTick();
      clearInputAndSession(true);
      renderPractice();
      return;
    }
    renderStats();
  }, 100);
}

/** @returns {void} */
function stopTick() {
  clearInterval(tickTimer);
  tickTimer = undefined;
}

/** @returns {void} */
function startClockOnTyping() {
  if (!isReady) {
    return;
  }
  if (practice.startIfReady(performance.now())) {
    startHint.dataset.hidden = "true";
    startTick();
  }
}

/** @returns {void} */
function focusInput() {
  if (practice.status === "finished" || session === null) {
    return;
  }
  inputElement.focus();
  const selection = window.getSelection();
  if (selection === null) {
    return;
  }
  if (!inputElement.contains(selection.anchorNode)) {
    const range = document.createRange();
    range.selectNodeContents(inputElement);
    range.collapse(false);
    selection.removeAllRanges();
    selection.addRange(range);
  }
}

/**
 * Clears `#input`, resets caret and auto-space arm, and optionally cancels any
 * live composition.
 *
 * @param {boolean} endComposition
 * @returns {void}
 */
function clearInputAndSession(endComposition) {
  if (endComposition) {
    run((current) => current.endSession());
    panel.clear();
  }
  inputElement.textContent = "";
  if (document.activeElement === inputElement) {
    const selection = window.getSelection();
    if (selection !== null) {
      const range = document.createRange();
      range.setStart(inputElement, 0);
      range.collapse(true);
      selection.removeAllRanges();
      selection.addRange(range);
    }
  }
  surface.takeForeignChange();
  run((current) => current.disarmAutoSpace());
  run((current) => current.caretMoved());
  if (inputElement.dataset.state !== "matched") {
    delete inputElement.dataset.state;
  }
}

/** @returns {void} */
function flashMatched() {
  clearTimeout(matchFlashTimer);
  inputElement.dataset.state = "matched";
  matchFlashTimer = setTimeout(() => {
    if (inputElement.dataset.state === "matched") {
      delete inputElement.dataset.state;
    }
  }, MATCH_FLASH_MS);
}

/** @returns {void} */
function evaluateInput() {
  if (practice.status === "finished" || panel.isShown || isComposingForeign) {
    return;
  }
  const text = inputElement.textContent ?? "";
  const values = currentSettingsValues();
  const prompt = renderPracticePrompt(practice.current, values);
  const status = checkPracticeAnswer(text, practice.current, values);
  if (status === "match") {
    const finished = practice.completeCurrent(performance.now(), prompt.target);
    flashMatched();
    clearInputAndSession(finished);
    if (finished) {
      stopTick();
    } else if (practice.status === "running") {
      startTick();
    }
    renderPractice(!finished);
    return;
  }
  if (status === "mismatch") {
    inputElement.dataset.state = "mismatch";
  } else if (inputElement.dataset.state !== "matched") {
    delete inputElement.dataset.state;
  }
}

/** @returns {void} */
function skipWord() {
  if (practice.status === "finished") {
    return;
  }
  const prompt = renderPracticePrompt(
    practice.current,
    currentSettingsValues(),
  );
  const finished = practice.skipCurrent(performance.now(), prompt.target);
  clearTimeout(matchFlashTimer);
  delete inputElement.dataset.state;
  clearInputAndSession(true);
  if (finished) {
    stopTick();
  }
  renderPractice(!finished);
  focusInput();
}

/** @returns {void} */
function restartRun() {
  stopTick();
  clearTimeout(matchFlashTimer);
  delete inputElement.dataset.state;
  practice.reset();
  clearInputAndSession(true);
  renderPractice();
  focusInput();
}

/**
 * @param {string} key
 * @param {string} state
 * @param {Record<string, string>} [placeholders]
 * @returns {void}
 */
function say(key, state, placeholders) {
  said = [key, placeholders];
  messageSlot.textContent = translate(key, placeholders);
  messageSlot.dataset.state = state;
}

/**
 * @param {string} label
 * @returns {void}
 */
function announce(label) {
  said = null;
  messageSlot.textContent = label;
  messageSlot.dataset.state = "mode";
  flashMode(label);
}

/**
 * @param {string} label
 * @returns {void}
 */
function flashMode(label) {
  clearTimeout(modeFlashTimer);
  modeFlash.textContent = label;
  modeFlash.hidden = false;
  modeFlashTimer = setTimeout(() => {
    modeFlash.hidden = true;
  }, MODE_FLASH_HOLD);
}

/** @returns {void} */
function redrawMessage() {
  messageSlot.textContent = said === null ? "" : translate(...said);
}

/** @returns {void} */
function showLoading() {
  say("web.loading", "loading");
  loadSlot.dataset.show = "";
}

/**
 * @param {number} fraction
 * @returns {void}
 */
function showProgress(fraction) {
  progress.value = fraction;
  loadSlot.dataset.show = "progress";
}

/**
 * @param {unknown} error
 * @param {Session | null} starting
 * @returns {void}
 */
function failLoading(error, starting) {
  console.error(error);
  if (session !== starting) {
    return;
  }
  if (error instanceof WebAssembly.RuntimeError) {
    session = null;
    isReady = false;
    panel.clear();
  }
  say("web.loadFailed", "failed");
  loadSlot.dataset.show = "retry";
  inputElement.contentEditable = session !== null ? "plaintext-only" : "false";
}

/**
 * @param {Session} target
 * @returns {void}
 */
function restoreSettings(target) {
  try {
    target.setSettings(settings.json);
  } catch (error) {
    if (error instanceof WebAssembly.RuntimeError) {
      throw error;
    }
    console.error(error);
    settings.reset();
    disableMaskedControls();
  }
}

/**
 * @param {Session} starting
 * @returns {Promise<void>}
 */
async function loadDictionaries(starting) {
  try {
    const files = dictionaries(starting.dictionaryFiles(), (fraction) => {
      if (session === starting) {
        showProgress(fraction);
      }
    });
    for await (const [name, bytes] of files) {
      if (session !== starting) {
        return;
      }
      starting.addDictionary(name, bytes);
    }
    if (session !== starting) {
      return;
    }
    starting.install();
  } catch (error) {
    failLoading(error, starting);
    return;
  }
  isReady = true;
  loadSlot.dataset.show = "";
  say("web.ready", "ready");
  keepForOffline();
}

/** @returns {Promise<void>} */
async function start() {
  /** @type {Session | null} */
  let starting = null;
  isReady = false;
  showLoading();
  try {
    starting = await createSession(hostPlatform(), navigator.language);
    session = starting;
    restoreSettings(starting);
    redrawShortcuts();
    tpsKeyboard.draw(
      /** @type {WireTpsRow[]} */ (JSON.parse(starting.tpsKeyboardRows())),
    );
    sokphahKeyboard.draw(
      /** @type {WireSokphahRow[]} */ (
        JSON.parse(starting.sokphahKeyboardRows())
      ),
    );
    redrawTelexGuide();
    redrawModeLine();
    renderPractice();
    if (practice.status !== "finished") {
      inputElement.contentEditable = "plaintext-only";
      focusInput();
    }
  } catch (error) {
    failLoading(error, starting);
    return;
  }
  await loadDictionaries(starting);
}

/**
 * @template T
 * @param {(session: Session) => T} action
 * @returns {T | undefined}
 */
function run(action) {
  if (session === null) {
    return undefined;
  }
  try {
    return action(session);
  } catch (error) {
    if (!(error instanceof WebAssembly.RuntimeError)) {
      throw error;
    }
    console.error(error);
    session = null;
    isReady = false;
    panel.clear();
    start();
    return undefined;
  }
}

/**
 * @param {(session: Session) => string} action
 * @returns {Reply}
 */
function call(action) {
  const reply = run(action);
  return reply === undefined
    ? NOTHING
    : /** @type {Reply} */ (JSON.parse(reply));
}

/**
 * @param {WireEmit} emit
 * @returns {void}
 */
function applyEmit(emit) {
  switch (emit.type) {
    case "preedit":
      panel.showPreedit(emit.text, emit.caret, emit.boundaries);
      break;
    case "clearPreedit":
      panel.clearPreedit();
      break;
    case "commit":
      if (!surface.insert(emit.text)) {
        console.error("web.commit.refused", emit.text);
        say("web.writeFailed", "failed", { text: emit.text });
      }
      break;
    case "deleteSurrounding":
      surface.deleteBefore(emit.count);
      break;
    case "lookupTable":
      panel.showTable(emit);
      break;
    case "hideLookupTable":
      panel.hideTable();
      break;
    case "modeChanged":
      redrawModeLine();
      break;
    case "announceMode":
      announce(emit.label);
      break;
    case "openSettings":
      sidebar.toggle();
      break;
    case "toggleTpsKeyboard":
      settings.toggleTpsKeyboard();
      disableMaskedControls();
      run((current) => current.setSettings(settings.json));
      break;
    case "tpsKeyboardCapTyped":
      tpsKeyboard.flash(emit.row, emit.cap);
      break;
    case "sokphahKeyboardCapTyped":
      sokphahKeyboard.flash(emit.row, emit.cap);
      break;
  }
}

/**
 * @param {string} json
 * @returns {void}
 */
function changeSettings(json) {
  disableMaskedControls();
  apply(call((current) => current.commitComposition()));
  run((current) => current.setSettings(json));
  redrawMessage();
  redrawShortcuts();
  redrawTelexGuide();
  redrawModeLine();
  syncModeControls();
  renderPractice();
  evaluateInput();
}

/** @returns {void} */
function redrawShortcuts() {
  const raw = run((current) => current.shortcuts(/* hasPageWindows */ true));
  if (raw === undefined) {
    return;
  }
  const { groups } = /** @type {WireShortcuts} */ (JSON.parse(raw));
  if (groups) {
    drawShortcuts(requireElement("shortcuts"), groups);
  }
}

/** @returns {void} */
function redrawTelexGuide() {
  const guide = run((current) => current.telexGuide());
  if (guide !== undefined) {
    telexGuide.draw(/** @type {WireTelexGuide} */ (JSON.parse(guide)));
  }
}

/** @returns {void} */
function redrawModeLine() {
  const line = run((current) => current.modeLine());
  if (line === undefined) {
    return;
  }
  const { isEnglish, mode, script, other } = /** @type {WireModeLine} */ (
    JSON.parse(line)
  );
  modeName.textContent = mode;
  if (isEnglish) {
    const shift = document.createElement("kbd");
    shift.textContent = "⇧";
    modeDetail.replaceChildren(shift, other);
  } else {
    modeDetail.textContent = script;
  }
  modeLine.toggleAttribute("data-english", isEnglish);
  modeLine.toggleAttribute("data-drawn", true);
}

/** @returns {void} */
function placePanel() {
  if (panel.isShown) {
    panel.place(surface.caretPoint());
  }
}

/**
 * @param {Reply} reply
 * @returns {void}
 */
function apply(reply) {
  if (reply.settings) {
    const rawReply = /** @type {SettingsDocument} */ (
      JSON.parse(reply.settings)
    );
    const hasLeakedMask =
      PRACTICE_DISABLED_SETTINGS.some(
        (key) => rawReply.values[key] !== false,
      ) ||
      PRACTICE_DEFAULT_DICTIONARY_SETTINGS.some((key) =>
        Object.hasOwn(rawReply.values, key),
      );
    settings.adopt(JSON.stringify(maskPracticeDocument(rawReply)));
    disableMaskedControls();
    if (hasLeakedMask) {
      run((current) => current.setSettings(settings.json));
    }
    redrawShortcuts();
    redrawTelexGuide();
    redrawModeLine();
    syncModeControls();
    renderPractice();
  }
  if (reply.emits.length > 0) {
    const failed = surface.batch(() => reply.emits.forEach(applyEmit));
    if (failed !== null) {
      console.error("web.commit.refused", failed);
      say("web.writeFailed", "failed", { text: failed });
    }
    placePanel();
    evaluateInput();
  }
}

/**
 * @param {KeyboardEvent} event
 * @returns {string}
 */
function keyJson(event) {
  return JSON.stringify({
    key: event.key,
    code: event.code,
    shift: event.shiftKey,
    ctrl: event.ctrlKey,
    alt: event.altKey,
    meta: event.metaKey,
    repeat: event.repeat,
  });
}

/**
 * @param {KeyboardEvent} event
 * @returns {boolean}
 */
function isForeignComposition(event) {
  return event.isComposing || event.keyCode === 229;
}

/**
 * @param {KeyboardEvent} event
 * @returns {boolean}
 */
function isTypingKey(event) {
  return (
    !event.ctrlKey &&
    !event.metaKey &&
    !event.altKey &&
    event.key.length === 1 &&
    event.key !== " "
  );
}

/** @returns {void} */
function syncHostCursor() {
  const { available, hasSelection, charBefore, charAfter } =
    surface.cursorContext();
  run((current) =>
    current.setHostCursor(
      available,
      Boolean(hasSelection),
      charBefore,
      charAfter,
      true,
    ),
  );
}

inputElement.addEventListener(
  "keydown",
  (event) => {
    if (
      session === null ||
      practice.status === "finished" ||
      isForeignComposition(event)
    ) {
      return;
    }
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    syncHostCursor();
    const reply = call((current) => current.keyDown(keyJson(event)));
    if (reply.handled) {
      event.preventDefault();
      if (isTypingKey(event)) {
        startClockOnTyping();
      }
    } else if (event.key === "Enter") {
      event.preventDefault();
    } else if (
      event.key === "Escape" &&
      !panel.isShown &&
      (inputElement.textContent ?? "").length > 0
    ) {
      event.preventDefault();
      clearInputAndSession(false);
    } else if (isTypingKey(event)) {
      startClockOnTyping();
    }
    apply(reply);
  },
  { capture: true },
);

inputElement.addEventListener("keyup", (event) => {
  if (!isForeignComposition(event)) {
    syncHostCursor();
    apply(call((current) => current.keyUp(keyJson(event))));
  }
});

inputElement.addEventListener("input", (event) => {
  if (
    isComposingForeign ||
    (event instanceof InputEvent && event.isComposing)
  ) {
    return;
  }
  // Strip pasted line breaks and evaluate manual Backspace / English-mode edits.
  const value = inputElement.textContent ?? "";
  if (value.includes("\n")) {
    inputElement.textContent = value.replace(/\n/g, " ");
  }
  evaluateInput();
});

inputElement.addEventListener("compositionstart", () => {
  isComposingForeign = true;
  notice.toggleAttribute("data-active", true);
});

inputElement.addEventListener("compositionend", () => {
  isComposingForeign = false;
  notice.toggleAttribute("data-active", false);
  const value = inputElement.textContent ?? "";
  if (value.includes("\n")) {
    inputElement.textContent = value.replace(/\n/g, " ");
  }
  evaluateInput();
});

new ResizeObserver(placePanel).observe(editorBox);
window.addEventListener("resize", placePanel);

document.addEventListener(
  "pointerdown",
  (event) => {
    const target = /** @type {Node | null} */ (event.target);
    const modeLabel =
      target instanceof Element ? target.closest(".mode-switch label") : null;
    const switchesMode =
      modeLabel !== null && modeLabel.querySelector("input:checked") === null;
    const presetButton =
      target instanceof Element ? target.closest(".preset-button") : null;
    const switchesPreset =
      presetButton !== null &&
      presetButton.getAttribute("aria-pressed") !== "true";
    const skipsCommit =
      target instanceof Element &&
      (Boolean(target.closest("#skip, #restart")) ||
        switchesMode ||
        switchesPreset);
    if (skipsCommit) {
      return;
    }
    if (
      !panel.contains(target) &&
      !tpsKeyboard.contains(target) &&
      !sokphahKeyboard.contains(target)
    ) {
      run((current) => current.caretMoved());
      apply(call((current) => current.commitComposition()));
    } else {
      run((current) => current.cancelShiftTap());
    }
  },
  { capture: true },
);

window.addEventListener("blur", () => {
  run((current) => current.focusLost());
});

for (const button of document.querySelectorAll("button")) {
  button.addEventListener("mousedown", (event) => event.preventDefault());
}

for (const radio of modeInputs) {
  radio.addEventListener("change", () => {
    if (!radio.checked) {
      return;
    }
    const mode = radio.value === "words" ? "words" : "time";
    const target = mode === "words" ? DEFAULT_WORD_TARGET : DEFAULT_TIME_TARGET;
    prefs.mode = mode;
    prefs.target = target;
    savePrefs(prefs);
    practice.setConfig({ mode, target });
    stopTick();
    clearInputAndSession(true);
    syncModeControls();
    renderPractice();
    focusInput();
  });
}

for (const label of document.querySelectorAll(".mode-switch label")) {
  label.addEventListener("click", () => {
    if (label.querySelector("input:checked") !== null) {
      focusInput();
    }
  });
}

showReadingInput.addEventListener("change", () => {
  prefs.showReading = showReadingInput.checked;
  savePrefs(prefs);
  renderPractice();
  focusInput();
});

showSokphahHintInput.addEventListener("change", () => {
  prefs.showSokphahHint = showSokphahHintInput.checked;
  savePrefs(prefs);
  renderPractice();
  focusInput();
});

skipButton.addEventListener("click", skipWord);
restartButton.addEventListener("click", restartRun);
tryAgainButton.addEventListener("click", restartRun);

retryButton.addEventListener("click", () => {
  if (session === null) {
    start();
    return;
  }
  showLoading();
  loadDictionaries(session);
});

start();
