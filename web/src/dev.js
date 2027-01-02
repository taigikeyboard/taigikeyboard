// The segmentation and ranking page. Same session as the writing page, and the
// same docked sidebar. `explain` is drawn on every key (`inspector.js`).

import { Editor } from "./editor.js";
import { setDisplayLanguage, translate } from "./i18n.js";
import {
  defaultSortFields,
  Inspector,
  setSortFieldOrder,
} from "./inspector.js";
import { Learning } from "./learning.js";
import { createSession, dictionaries, keepForOffline } from "./loader.js";
import { renderPreedit } from "./panel.js";
import { hostPlatform } from "./platform.js";
import { emptyDocument, parseStored, STORAGE_KEY } from "./settings.js";
import { Sidebar } from "./sidebar.js";
import { Surface } from "./surface.js";
import { TpsKeyboard } from "./tps_keyboard.js";

/** @typedef {import("./pkg/taigi_web.js").Session} Session */
/** @typedef {import("./i18n.js").StringKey} StringKey */
/** @typedef {import("../types/shared.d.ts").CustomEntriesReply} CustomEntriesReply */
/** @typedef {import("../types/shared.d.ts").ExplainView} ExplainView */
/** @typedef {import("../types/shared.d.ts").Reply} Reply */
/** @typedef {import("../types/shared.d.ts").SettingsDocument} SettingsDocument */
/** @typedef {import("../types/shared.d.ts").SettingsValue} SettingsValue */
/** @typedef {import("../types/shared.d.ts").WireCell} WireCell */
/** @typedef {import("../types/shared.d.ts").WireEmit} WireEmit */
/** @typedef {import("../types/shared.d.ts").WireTpsRow} WireTpsRow */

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

const editorBox = requireElement("editor");
const editor = new Editor(requireElement("text"));
const text = editor.root;
const preedit = requireElement("preedit");
const candidates = requireElement("candidates");
const pageUp = /** @type {HTMLButtonElement} */ (requireElement("page-up"));
const pageDown = /** @type {HTMLButtonElement} */ (requireElement("page-down"));
const notice = requireElement("notice");
const messageSlot = requireElement("message");
const progress = /** @type {HTMLProgressElement} */ (
  requireElement("progress")
);
const retryButton = requireElement("retry");
const loadSlot = requireElement("load-slot");
const form = /** @type {HTMLFormElement} */ (requireElement("settings"));

const surface = new Surface(editor, editorBox);
const SORT_KEY = "taigi.devSortOrder";
const PRESET_KEY = "taigi.devSortPreset";
const presetInputs = /** @type {NodeListOf<HTMLInputElement>} */ (
  document.querySelectorAll("[name=sortPreset]")
);
let applyingPreset = false;

const inspector = new Inspector(
  requireElement("inspector-body"),
  requireElement("mechanism"),
  () => {
    const raw = run((current) => current.explain());
    return raw === undefined
      ? null
      : /** @type {ExplainView | null} */ (JSON.parse(raw));
  },
  (fields) => installSort(fields),
);

new Sidebar(requireElement("sidebar-toggle"), requireElement("sidebar"));

/** @type {SettingsDocument} */
let state = readDocument();
/** @type {Session | null} */
let session = null;
/** @type {[StringKey, Record<string, string> | undefined] | null} */
let said = null;

let customOpen = false;
const learning = new Learning(
  () => session,
  run,
  () => {
    customOpen = true;
    setCustomFormEnabled(true);
    refreshCustomWords();
  },
);
const customForm = /** @type {HTMLFormElement} */ (
  requireElement("custom-form")
);
const customRoman = /** @type {HTMLInputElement} */ (
  requireElement("custom-roman")
);
const customHanji = /** @type {HTMLInputElement} */ (
  requireElement("custom-hanji")
);
const customSave = /** @type {HTMLButtonElement} */ (
  requireElement("custom-save")
);
const customStatus = requireElement("custom-status");
const customList = requireElement("custom-list");
const tpsKeyboard = new TpsKeyboard(
  requireElement("tps-keyboard"),
  (glyph) => {
    editor.focus();
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    syncHostCursor();
    apply(call((current) => current.tpsKeyPress(glyph)));
  },
  () => {
    editor.focus();
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    syncHostCursor();
    apply(call((current) => current.tpsShiftPress()));
  },
);

showControls();
rememberedPreset();
inspector.sync();

/** @returns {string[] | null} */
function rememberedSort() {
  try {
    const parsed = JSON.parse(sessionStorage.getItem(SORT_KEY) ?? "null");
    const canonical = defaultSortFields();
    if (
      Array.isArray(parsed) &&
      parsed.length === canonical.length &&
      canonical.every((field) => parsed.includes(field))
    ) {
      return /** @type {string[]} */ (parsed);
    }
  } catch {
    // A damaged note is the default order.
  }
  return null;
}

/**
 * @param {string[]} left
 * @param {string[]} right
 * @returns {boolean}
 */
function sameOrder(left, right) {
  return (
    left.length === right.length &&
    left.every((field, index) => field === right[index])
  );
}

/**
 * @param {string} name
 * @returns {void}
 */
function showPreset(name) {
  for (const input of presetInputs) {
    input.checked = input.value === name;
  }
  try {
    sessionStorage.setItem(PRESET_KEY, name);
  } catch {
    // A private window may refuse. The engine still keeps it for this tab.
  }
}

/**
 * A saved Test order, or one inferred from an older note that only stored
 * the order. Anything else is the engine's own order.
 *
 * @returns {void}
 */
function rememberedPreset() {
  const order =
    sessionStorage.getItem(PRESET_KEY) === "original" ? null : rememberedSort();
  if (order && !sameOrder(order, defaultSortFields())) {
    setSortFieldOrder(order);
    showPreset("test");
  } else {
    applyPreset("original");
  }
}

/**
 * @param {string} name
 * @returns {void}
 */
function applyPreset(name) {
  applyingPreset = true;
  if (name === "original") {
    installSort(defaultSortFields());
  }
  applyingPreset = false;
  showPreset(name);
}

/**
 * @param {string[]} fields
 * @returns {void}
 */
function installSort(fields) {
  setSortFieldOrder(fields);
  try {
    sessionStorage.setItem(SORT_KEY, JSON.stringify(fields));
  } catch {
    // A private window may refuse. The engine still keeps it for this tab.
  }
  if (!applyingPreset) {
    showPreset("test");
  }
  if (session === null) {
    inspector.sync();
    return;
  }
  apply(call((current) => current.setSortOrder(JSON.stringify(fields))));
}

/** @returns {SettingsDocument} */
function readDocument() {
  try {
    return parseStored(localStorage.getItem(STORAGE_KEY));
  } catch {
    return emptyDocument();
  }
}

/**
 * @param {HTMLInputElement | HTMLSelectElement} control
 * @returns {SettingsValue}
 */
function controlValue(control) {
  if (control instanceof HTMLInputElement && control.type === "checkbox") {
    return control.checked;
  }
  return "boolean" in control.dataset
    ? control.value === "true"
    : control.value;
}

/**
 * The lab keeps Automatic, Hanji, English and Japanese. A Tâi-lô or
 * Pe̍h-ōe-jī tag from the writing page stays in the shared document and
 * draws here as Hanji.
 *
 * @param {SettingsValue | undefined} tag
 * @returns {string}
 */
function pageLanguage(tag) {
  return tag === "tailo" || tag === "poj" ? "hanji" : String(tag ?? "system");
}

/** @returns {void} */
function showControls() {
  const { values } = state;
  for (const control of form.querySelectorAll("[name]")) {
    if (
      !(
        control instanceof HTMLInputElement ||
        control instanceof HTMLSelectElement
      )
    ) {
      continue;
    }
    const value = values[control.name];
    if (control instanceof HTMLInputElement && control.type === "checkbox") {
      control.checked =
        typeof value === "boolean" ? value : control.defaultChecked;
      continue;
    }
    if (!(control instanceof HTMLSelectElement)) {
      continue;
    }
    const shownValue =
      control.name === "displayLanguage"
        ? pageLanguage(value)
        : control.name === "inputMode"
          ? value === "tps"
            ? "tps"
            : values.sokphahEnabled === true
              ? "sh"
              : value
          : value;
    const options = Array.from(control.options);
    const shown =
      (shownValue == null
        ? undefined
        : options.find((option) => option.value === String(shownValue))) ??
      options.find((option) => option.defaultSelected);
    if (shown) {
      shown.selected = true;
    }
  }
  const inputModeControl = /** @type {HTMLSelectElement | null} */ (
    form.elements.namedItem("inputMode")
  );
  const tpsShownControl = /** @type {HTMLInputElement | null} */ (
    form.elements.namedItem("tpsKeyboardShown")
  );
  const mode = inputModeControl?.value;
  if (tpsShownControl) {
    tpsShownControl.disabled = mode !== "tps";
  }
  const toneSchemeControl = /** @type {HTMLSelectElement | null} */ (
    form.elements.namedItem("toneInputScheme")
  );
  if (toneSchemeControl) {
    toneSchemeControl.disabled = mode === "tps" || mode === "sh";
  }
  // The writing page's rule (`settings.js`, `allows_output_both_scripts`).
  const bracketsControl = /** @type {HTMLInputElement | null} */ (
    form.elements.namedItem("outputBothScripts")
  );
  if (bracketsControl) {
    bracketsControl.disabled =
      mode === "tps" || values.candidateDisplayMode === "romanOnly";
  }
  document.documentElement.toggleAttribute(
    "data-tps-keyboard",
    mode === "tps" && Boolean(tpsShownControl?.checked),
  );
  setDisplayLanguage(pageLanguage(values.displayLanguage));
  customRoman.placeholder = translate("dictionary.romanPlaceholder");
  customHanji.placeholder = translate("dictionary.hanziPlaceholder");
  redrawMessage();
  refreshCustomWords();
}

/**
 * @param {string} name
 * @param {SettingsValue} value
 * @returns {void}
 */
function writeSetting(name, value) {
  if (name === "inputMode") {
    const storedMode =
      state.values.inputMode === "poj" || state.values.inputMode === "tps"
        ? state.values.inputMode
        : "tl";
    const lastRoman =
      state.values.lastRomanizationMode === "poj" ? "poj" : "tl";
    if (value === "sh") {
      if (storedMode === "tps") {
        state.values.inputMode = lastRoman;
      }
      state.values.sokphahEnabled = true;
    } else if (value === "tps") {
      if (storedMode !== "tps") {
        state.values.lastRomanizationMode = storedMode;
      }
      state.values.inputMode = "tps";
    } else {
      state.values.inputMode = value === "poj" ? "poj" : "tl";
      state.values.sokphahEnabled = false;
    }
  } else {
    state.values[name] = value;
  }
  state.revision = (state.revision ?? 0) + 1;
  const json = JSON.stringify(state);
  try {
    localStorage.setItem(STORAGE_KEY, json);
  } catch {
    // A private window may refuse. The session keeps it for this tab.
  }
  showControls();
  apply(call((current) => current.commitComposition()));
  run((current) => current.setSettings(json));
  inspector.sync();
}

form.addEventListener("change", ({ target }) => {
  if (
    (target instanceof HTMLInputElement ||
      target instanceof HTMLSelectElement) &&
    target.name
  ) {
    writeSetting(target.name, controlValue(target));
  }
});

/**
 * @param {StringKey} key
 * @param {string} status
 * @param {Record<string, string>} [placeholders]
 * @returns {void}
 */
function say(key, status, placeholders) {
  said = [key, placeholders];
  messageSlot.textContent = translate(key, placeholders);
  messageSlot.dataset.state = status;
}

/**
 * A mode announcement arrives already translated, so `said` stays empty and
 * the line is left as the session wrote it.
 *
 * @returns {void}
 */
function redrawMessage() {
  if (said !== null) {
    messageSlot.textContent = translate(...said);
  }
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
    clearComposition();
  }
  say("web.loadFailed", "failed");
  loadSlot.dataset.show = "retry";
  editor.setEditable(session !== null);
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
  loadSlot.dataset.show = "";
  say("web.ready", "ready");
  keepForOffline();
  inspector.sync();
}

/**
 * @param {Session} target
 * @returns {void}
 */
function restoreSettings(target) {
  try {
    target.setSettings(JSON.stringify(state));
  } catch (error) {
    if (error instanceof WebAssembly.RuntimeError) {
      throw error;
    }
    console.error(error);
    state = emptyDocument();
    showControls();
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // Blocked storage.
    }
  }
}

/** @returns {Promise<void>} */
async function start() {
  /** @type {Session | null} */
  let starting = null;
  showLoading();
  try {
    starting = await createSession(hostPlatform(), navigator.language);
    session = starting;
    if (sessionStorage.getItem(PRESET_KEY) === "test") {
      const order = rememberedSort();
      if (order) {
        call((current) => current.setSortOrder(JSON.stringify(order)));
      }
    }
    restoreSettings(starting);
    learning.attach(starting);
    tpsKeyboard.draw(
      /** @type {WireTpsRow[]} */ (JSON.parse(starting.tpsKeyboardRows())),
    );
    editor.setEditable(true);
    editor.focus();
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
    clearComposition();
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
 * @param {string} text
 * @param {number} caret
 * @param {readonly number[]} [boundaries]
 * @returns {void}
 */
function showPreedit(text, caret, boundaries = []) {
  renderPreedit(preedit, text, caret, boundaries);
  preedit.hidden = text.length === 0;
}

/** @returns {void} */
function clearPreedit() {
  preedit.replaceChildren();
  preedit.hidden = true;
}

/**
 * @param {{ cells: WireCell[], labels: string[], cursor: number, cursorVisible: boolean, pageSize: number }} table
 * @returns {void}
 */
function showTable(table) {
  const { cells, labels, cursor, cursorVisible, pageSize } = table;
  const start = Math.floor(cursor / pageSize) * pageSize;
  const shown = cells.slice(start, start + pageSize);
  candidates.replaceChildren(
    ...shown.map((cell, index) => {
      const item = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.className = "choice";
      if (cursorVisible && start + index === cursor) {
        button.setAttribute("aria-current", "true");
      }
      if (labels[index]) {
        button.append(span(labels[index], "index"));
      }
      button.append(span(cell.text, "choice-text"));
      if (cell.annotation) {
        button.append(span(cell.annotation, "annotation"));
      }
      button.addEventListener("click", () => {
        if (surface.takeForeignChange()) {
          run((current) => current.caretMoved());
        }
        syncHostCursor();
        apply(call((current) => current.clickCandidate(index)));
      });
      item.append(button);
      return item;
    }),
  );
  pageUp.hidden = start === 0;
  pageDown.hidden = start + pageSize >= cells.length;
}

/**
 * @param {string} text
 * @param {string} className
 * @returns {HTMLSpanElement}
 */
function span(text, className) {
  const node = document.createElement("span");
  node.className = className;
  node.textContent = text;
  return node;
}

/** @returns {void} */
function clearComposition() {
  clearPreedit();
  candidates.replaceChildren();
  pageUp.hidden = true;
  pageDown.hidden = true;
}

/**
 * @param {WireEmit} emit
 * @returns {void}
 */
function applyEmit(emit) {
  switch (emit.type) {
    case "preedit":
      showPreedit(emit.text, emit.caret, emit.boundaries);
      break;
    case "clearPreedit":
      clearPreedit();
      break;
    case "commit":
      if (!surface.insert(emit.text)) {
        console.error("web.commit.refused", emit.text);
        say("web.writeFailed", "failed", { text: emit.text });
      }
      learning.scheduleSave();
      break;
    case "deleteSurrounding":
      surface.deleteBefore(emit.count);
      break;
    case "lookupTable":
      showTable(emit);
      break;
    case "hideLookupTable":
      candidates.replaceChildren();
      pageUp.hidden = true;
      pageDown.hidden = true;
      break;
    case "announceMode":
      said = null;
      messageSlot.textContent = emit.label;
      messageSlot.dataset.state = "mode";
      break;
    default:
      break;
  }
}

/**
 * @param {Reply} reply
 * @returns {void}
 */
function apply(reply) {
  if (typeof reply.settings === "string") {
    state = /** @type {SettingsDocument} */ (JSON.parse(reply.settings));
    try {
      localStorage.setItem(STORAGE_KEY, reply.settings);
    } catch {
      // Blocked storage.
    }
    showControls();
  }
  if (reply.emits.length > 0) {
    for (const emit of reply.emits) {
      applyEmit(emit);
    }
  }
  inspector.sync();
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

// Capture on `#editor`: the engine has the key before Lexical, whose handlers
// on the root skip a key the engine took (`Editor`, KEY_DOWN_COMMAND).
editorBox.addEventListener(
  "keydown",
  (event) => {
    const target = /** @type {Node | null} */ (event.target);
    if (!text.contains(target) || isForeignComposition(event)) {
      return;
    }
    if (surface.takeForeignChange()) {
      run((current) => current.caretMoved());
    }
    syncHostCursor();
    const reply = call((current) => current.keyDown(keyJson(event)));
    if (reply.handled) {
      event.preventDefault();
    }
    apply(reply);
  },
  { capture: true },
);

text.addEventListener("keyup", (event) => {
  if (!isForeignComposition(event)) {
    syncHostCursor();
    apply(call((current) => current.keyUp(keyJson(event))));
  }
});

text.addEventListener("compositionstart", () => {
  notice.toggleAttribute("data-active", true);
});

text.addEventListener("compositionend", () => {
  notice.toggleAttribute("data-active", false);
});

pageUp.addEventListener("click", () => {
  apply(call((current) => current.turnPage(false)));
});

pageDown.addEventListener("click", () => {
  apply(call((current) => current.turnPage(true)));
});

document.addEventListener(
  "pointerdown",
  (event) => {
    const target = /** @type {Element | null} */ (event.target);
    const keeps = target?.closest(
      "#text, #candidates, #tps-keyboard, #inspector-body, #page-up, #page-down, #sidebar, #sidebar-toggle, #rank-one-word, #clear-learning, #custom-words",
    );
    if (target?.closest("#text")) {
      run((current) => current.caretMoved());
    }
    if (!keeps) {
      apply(call((current) => current.commitComposition()));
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

retryButton.addEventListener("click", () => {
  if (session === null) {
    start();
    return;
  }
  showLoading();
  loadDictionaries(session);
});

requireElement("clear-learning").addEventListener("click", () => {
  try {
    apply(call((current) => current.clearLearningRecords()));
    learning.scheduleSave();
  } catch (error) {
    console.error(error);
  }
  editor.focus();
});

/**
 * @param {boolean} enabled
 * @returns {void}
 */
function setCustomFormEnabled(enabled) {
  customRoman.disabled = !enabled;
  customHanji.disabled = !enabled;
  customSave.disabled = !enabled;
}

/** @returns {void} */
function refreshCustomWords() {
  if (!customOpen || session === null) {
    return;
  }
  /** @type {CustomEntriesReply} */
  let listing;
  try {
    const raw = run((current) => current.listCustomEntries());
    if (raw === undefined) {
      return;
    }
    listing = /** @type {CustomEntriesReply} */ (JSON.parse(raw));
  } catch (error) {
    customStatus.textContent = String(error);
    return;
  }
  customList.replaceChildren(
    ...listing.entries.map((entry) => {
      const item = document.createElement("li");
      const roman = document.createElement("span");
      roman.textContent = entry.displayRoman;
      const hanji = document.createElement("span");
      hanji.textContent = entry.hanji;
      const remove = document.createElement("button");
      remove.type = "button";
      remove.dataset.id = entry.id;
      remove.textContent = translate("common.delete");
      item.append(roman, hanji, remove);
      return item;
    }),
  );
}

customForm.addEventListener("submit", (event) => {
  event.preventDefault();
  customStatus.textContent = "";
  try {
    apply(
      call((current) =>
        current.saveCustomEntry(customRoman.value, customHanji.value),
      ),
    );
    customRoman.value = "";
    customHanji.value = "";
    learning.scheduleSave();
    refreshCustomWords();
  } catch (error) {
    customStatus.textContent = String(error);
  }
  customRoman.focus();
});

customList.addEventListener("click", (event) => {
  const target = /** @type {Element | null} */ (event.target);
  const button = /** @type {HTMLButtonElement | null} */ (
    target?.closest("button") ?? null
  );
  if (!button) {
    return;
  }
  customStatus.textContent = "";
  try {
    apply(
      call((current) => current.deleteCustomEntry(button.dataset.id ?? "")),
    );
    learning.scheduleSave();
    refreshCustomWords();
  } catch (error) {
    customStatus.textContent = String(error);
  }
});

requireElement("custom-words").addEventListener("mousedown", (event) => {
  const target = /** @type {Element | null} */ (event.target);
  if (target?.closest("button")) {
    event.preventDefault();
  }
});

for (const input of presetInputs) {
  input.addEventListener("change", () => {
    if (!input.checked) {
      return;
    }
    if (input.value === "test") {
      showPreset("test");
    } else {
      applyPreset(input.value);
    }
    editor.focus();
  });
}

start();
