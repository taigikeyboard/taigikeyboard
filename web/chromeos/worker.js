// The ChromeOS input method's service worker: chrome.input.ime events in, the
// taigi-web session's replies out (docs/architecture/chromeos-roadmap.md).

import {
  imeCalls,
  isResetStorm,
  keyJson,
  modeMenuItem,
  SurroundingTracker,
  splitPostKeyCalls,
} from "./calls.js";
import { Learning } from "./learning.js";
import init, { Session } from "./pkg/taigi_web.js";
import { emptyDocument, STORAGE_KEY as SETTINGS_KEY } from "./settings.js";

/** @typedef {import("../types/shared.d.ts").Reply} Reply */
/** @typedef {import("../types/shared.d.ts").WireModeLine} WireModeLine */
/** @typedef {import("./calls.js").ImeCall} ImeCall */

// The expandable layouts and Horizontal measure through the page's DOM, which
// a worker has none of; the session's `catch` import then keeps the list paged
// every `pageSize`, which is how `calls.js` pages it.
globalThis.taigiMeasureCells = () => {
  throw new Error("no DOM to measure candidate cells");
};

// `input_components[0].id` in manifest.json: known before any event names it,
// so a worker started by onFocus can still address the candidate window.
const ENGINE_ID = "taigi";

const DEFAULT_SETTINGS = JSON.stringify(emptyDocument());

// One notification for every mode switch: the next replaces it.
const MODE_NOTICE_ID = "mode";
/** Long enough to read, then out of the notification centre too. */
const MODE_NOTICE_HOLD = 2000;

/** @type {Session | null} */
let session = null;
/** @type {chrome.input.ime.InputContext | null} */
let context = null;
// A trapped session is never kept: this worker waits to be stopped.
let trapped = false;
// The settings document the session holds.
let settingsJson = DEFAULT_SETTINGS;
// Whether this input method is the active one: the tray menu is its own.
let active = false;
/** @type {ReturnType<typeof setTimeout> | undefined} */
let modeNoticeTimer;
const surrounding = new SurroundingTracker();

/**
 * Formats an unknown caught value for warning logs.
 * @param {unknown} error
 * @returns {string}
 */
function errorMessage(error) {
  return error instanceof Error ? error.message : String(error);
}

/**
 * A document's revision, which only grows: -1 for one that cannot say.
 * @param {string} json
 * @returns {number}
 */
function revisionOf(json) {
  try {
    const parsed = /** @type {{ revision?: unknown }} */ (JSON.parse(json));
    return typeof parsed.revision === "number" ? parsed.revision : -1;
  } catch {
    return -1;
  }
}

/**
 * Saves the serialized settings document to `chrome.storage.sync`.
 * @param {string} json
 * @returns {void}
 */
function saveSettings(json) {
  settingsJson = json;
  chrome.storage.sync
    .set({ [SETTINGS_KEY]: json })
    .catch((/** @type {unknown} */ error) =>
      console.warn("settings.save.failed", errorMessage(error)),
    );
}

// ChromeOS keyboards are PC keyboards: "linux" and "windows" read keys the
// same, and "linux" also matches the framework (the field confirms the
// preedit on blur, as IBus does).
const PLATFORM = "linux";

/**
 * A stored document the session refuses gives way to the defaults for good,
 * as on the page (`ime.js` `restoreSettings`), so the options page does not
 * show it either.
 * @param {unknown} stored
 * @returns {Session}
 */
function newSession(stored) {
  if (typeof stored === "string") {
    try {
      const restored = new Session(stored, PLATFORM, navigator.language);
      settingsJson = stored;
      return restored;
    } catch (error) {
      console.warn("settings.refused", errorMessage(error));
      saveSettings(DEFAULT_SETTINGS);
    }
  }
  return new Session(DEFAULT_SETTINGS, PLATFORM, navigator.language);
}

/**
 * Initializes the WASM engine, loads bundled dictionaries, and attaches learning.
 * @returns {Promise<void>}
 */
async function start() {
  const reading = chrome.storage.sync.get(SETTINGS_KEY);
  const module = await WebAssembly.compileStreaming(
    fetch(chrome.runtime.getURL("pkg/taigi_web_bg.wasm")),
  );
  await init({ module_or_path: module });
  const { [SETTINGS_KEY]: stored } = await reading;
  const starting = newSession(stored);
  for (const name of starting.dictionaryFiles()) {
    const response = await fetch(chrome.runtime.getURL(`dictionaries/${name}`));
    starting.addDictionary(name, new Uint8Array(await response.arrayBuffer()));
  }
  starting.install();
  session = starting;
  // Off the first key: opening the stores takes tens of milliseconds.
  learning.attach(starting);
  showModeInTray();
}

/**
 * The tray's input method menu names the mode, as the page's chip does.
 * Only the active input method has a menu to set.
 * @returns {void}
 */
function showModeInTray() {
  if (!active) {
    return;
  }
  const line = run((current) => current.modeLine());
  if (line === undefined) {
    return;
  }
  chrome.input.ime
    .setMenuItems({
      engineID: ENGINE_ID,
      items: [modeMenuItem(/** @type {WireModeLine} */ (JSON.parse(line)))],
    })
    .catch((/** @type {unknown} */ error) =>
      console.warn("tray.menu.failed", errorMessage(error)),
    );
}

/**
 * The page's mode flash (`ime.js` `flashMode`) as a notification at the
 * screen's bottom right, as McBopomofo's ChromeOS input method announces its
 * mode (`src/chromeos_ime.ts` `toggleAlphabetMode`). A switch replaces the
 * one still up.
 * @param {string} label
 * @returns {void}
 */
function announceMode(label) {
  clearTimeout(modeNoticeTimer);
  chrome.notifications
    .clear(MODE_NOTICE_ID)
    .then(() =>
      chrome.notifications.create(MODE_NOTICE_ID, {
        type: "basic",
        iconUrl: "icons/48.png",
        title: label,
        message: "",
      }),
    )
    .catch((/** @type {unknown} */ error) =>
      console.warn("modeNotice.failed", errorMessage(error)),
    );
  modeNoticeTimer = setTimeout(() => {
    chrome.notifications
      .clear(MODE_NOTICE_ID)
      .catch((/** @type {unknown} */ error) =>
        console.warn("modeNotice.clear.failed", errorMessage(error)),
      );
  }, MODE_NOTICE_HOLD);
}

/**
 * One engine call, its answer as given; `undefined` with no session. A trap
 * ends the session for this worker: the glue keeps the instance it has and a
 * service worker cannot import a fresh copy, so the worker is let go and the
 * next focus starts a new one with a new session.
 * @template T
 * @param {(current: Session) => T} action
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
    console.error("session.trapped", error);
    session = null;
    trapped = true;
    letGo();
    return undefined;
  }
}

// What the engine learns from picks, kept in IndexedDB (`learning.js`, web
// Phase 8a). This worker is the extension's only learner.
const learning = new Learning(() => session, run);

const started = start().catch((error) =>
  console.error("session.start.failed", error),
);
// Serializes key events and candidate clicks so post-`keyEventHandled`
// `deleteSurroundingText` + `commitText` calls complete before the next key.
/** @type {Promise<void>} */
let imeQueue = started;

/**
 * Dispatches one translated call against `chrome.input.ime`.
 * @param {ImeCall} imeCall
 * @returns {Promise<unknown>}
 */
function invokeImeCall(imeCall) {
  switch (imeCall[0]) {
    case "setComposition":
      return chrome.input.ime.setComposition(imeCall[1]);
    case "clearComposition":
      return chrome.input.ime.clearComposition(imeCall[1]);
    case "commitText":
      return chrome.input.ime.commitText(imeCall[1]);
    case "deleteSurroundingText":
      return chrome.input.ime.deleteSurroundingText(imeCall[1]);
    case "setCandidates":
      return chrome.input.ime.setCandidates(imeCall[1]);
    case "setCandidateWindowProperties":
      return chrome.input.ime.setCandidateWindowProperties(imeCall[1]);
    case "setCursorPosition":
      return chrome.input.ime.setCursorPosition(imeCall[1]);
  }
}

/**
 * One engine call that answers a reply, applied; whether it took the key.
 * @param {(current: Session) => string} action
 * @returns {boolean}
 */
function call(action) {
  const reply = run(action);
  return reply === undefined ? false : apply(reply);
}

/**
 * Applies a serialized session reply to ChromeOS IME APIs and storage.
 * @param {string} replyJson
 * @param {boolean} [splitForKey]
 * @returns {{ handled: boolean, afterCalls: ImeCall[] }}
 */
function applyReply(replyJson, splitForKey = false) {
  const reply = /** @type {Reply} */ (JSON.parse(replyJson));
  surrounding.noteReply(reply);
  const allCalls = imeCalls(reply, {
    engineID: ENGINE_ID,
    contextID: context?.contextID ?? 0,
  });
  const { before, after } = splitForKey
    ? splitPostKeyCalls(allCalls, reply.handled)
    : { before: allCalls, after: [] };
  for (const imeCall of before) {
    invokeImeCall(imeCall).catch((/** @type {unknown} */ error) =>
      console.warn("ime.call.failed", imeCall[0], errorMessage(error)),
    );
  }
  for (const emit of reply.emits) {
    if (emit.type === "announceMode") {
      announceMode(emit.label);
    }
  }
  if (reply.emits.some((emit) => emit.type === "openSettings")) {
    chrome.runtime
      .openOptionsPage()
      .catch((/** @type {unknown} */ error) =>
        console.warn("settings.open.failed", errorMessage(error)),
      );
  }
  // A chord wrote the document: the options page and the next worker read it.
  if (reply.settings) {
    saveSettings(reply.settings);
  }
  if (
    reply.settings ||
    reply.emits.some((emit) => emit.type === "modeChanged")
  ) {
    showModeInTray();
  }
  // A commit is what the engine learns from.
  if (reply.emits.some((emit) => emit.type === "commit")) {
    learning.scheduleSave();
  }
  return { handled: reply.handled, afterCalls: after };
}

/**
 * Applies a serialized session reply synchronously without splitting calls.
 * @param {string} replyJson
 * @returns {boolean}
 */
function apply(replyJson) {
  return applyReply(replyJson, false).handled;
}

/**
 * The field lost the keyboard: the composition it confirmed ends with it.
 * @returns {void}
 */
function leaveField() {
  surrounding.reset();
  call((current) => current.endSession());
  run((current) => current.focusLost());
  context = null;
}

/**
 * This input method is the active one (onActivate, or onFocus for a worker
 * started since): the tray menu shows its mode.
 * @returns {void}
 */
function activate() {
  keepAlive();
  if (!active) {
    active = true;
    started.then(showModeInTray);
  }
}

chrome.input.ime.onActivate.addListener(activate);

// Another input method took over: let the worker, the engine and its
// dictionaries go. onActivate wakes a stopped worker, which keeps it again.
chrome.input.ime.onDeactivated.addListener(() => {
  active = false;
  leaveField();
  // A trap already let it go.
  if (!trapped) {
    letGo();
  }
});

chrome.input.ime.onFocus.addListener((focused) => {
  surrounding.reset();
  context = focused;
  activate();
  started.then(() => call((current) => current.beginSession()));
});

// A blur can arrive after the next field's focus; it ends only its own field.
chrome.input.ime.onBlur.addListener((contextID) => {
  if (context?.contextID === contextID) {
    leaveField();
  }
});

chrome.input.ime.onSurroundingTextChanged.addListener((_engineID, info) => {
  if (surrounding.update(info).disarm) {
    run((current) => current.disarmAutoSpace());
  }
});

chrome.input.ime.onReset.addListener(() => {
  if (isResetStorm(context)) {
    surrounding.clear();
    run((current) => current.disarmAutoSpace());
    return;
  }
  surrounding.reset();
  call((current) => current.endSession());
  call((current) => current.beginSession());
});

// A key with no focused field (a worker restarted since the last onFocus) or
// before the session starts stays the field's. Every request is answered
// exactly once, a failing engine call included, or ChromeOS holds the key.
chrome.input.ime.onKeyEvent.addListener((_id, keyData, requestId) => {
  const arrivedContextID = context?.contextID ?? null;
  imeQueue = imeQueue
    .then(async () => {
      let handled = false;
      /** @type {ImeCall[]} */
      let afterCalls = [];
      try {
        if (context && context.contextID === arrivedContextID) {
          const cursor = surrounding.hostCursor();
          run((current) =>
            current.setHostCursor(
              cursor.available,
              cursor.charBefore,
              cursor.charAfter,
              cursor.canDeleteSurrounding,
            ),
          );
          const json = keyJson(keyData);
          const reply = run((current) =>
            keyData.type === "keydown"
              ? current.keyDown(json)
              : current.keyUp(json),
          );
          if (reply !== undefined) {
            const result = applyReply(reply, true);
            handled = result.handled;
            afterCalls = result.afterCalls;
          }
        }
      } catch (error) {
        console.error("key.failed", error);
      } finally {
        chrome.input.ime.keyEventHandled(requestId, handled);
      }
      if (afterCalls.length > 0 && context?.contextID === arrivedContextID) {
        await Promise.allSettled(
          afterCalls.map((imeCall) =>
            invokeImeCall(imeCall).catch((/** @type {unknown} */ error) =>
              console.warn("ime.call.failed", imeCall[0], errorMessage(error)),
            ),
          ),
        );
      }
    })
    .catch((/** @type {unknown} */ error) =>
      console.error("ime.queue.failed", error),
    );
  return undefined;
});

chrome.input.ime.onCandidateClicked.addListener((_id, candidateID) => {
  const clickedContextID = context?.contextID ?? null;
  imeQueue = imeQueue
    .then(() => {
      try {
        if (context && context.contextID === clickedContextID) {
          call((current) => current.clickCandidate(candidateID));
        }
      } catch (error) {
        console.error("candidate.failed", error);
      }
    })
    .catch((/** @type {unknown} */ error) =>
      console.error("ime.queue.failed", error),
    );
});

// The options page changed the document. The composition is written first, as
// on the page (`ime.js` `changeSettings`): a TPS buffer cannot carry over.
chrome.storage.onChanged.addListener((changes, area) => {
  const json = changes[SETTINGS_KEY]?.newValue;
  if (area !== "sync" || typeof json !== "string") {
    return;
  }
  started.then(() => {
    // Equal or older: this worker's own write coming back, or one already
    // passed by a newer chord, which must not roll the session back.
    if (!session || revisionOf(json) <= revisionOf(settingsJson)) {
      return;
    }
    // A document the session then refuses still ends the composition, as on
    // the page.
    try {
      call((current) => current.commitComposition());
      run((current) => current.setSettings(json));
      if (!trapped) {
        settingsJson = json;
        showModeInTray();
      }
    } catch (error) {
      console.warn("settings.refused", errorMessage(error));
    }
  });
});

// The offscreen document's messages are what keep this worker running; a key
// alone never wakes a stopped one (chromeos-roadmap.md § Spike result).
chrome.runtime.onMessage.addListener(() => {});

// onActivate and onFocus arrive together; one creation at a time.
/** @type {Promise<void> | null} */
let keeping = null;

/**
 * Ensures the keep-alive offscreen document is open while the IME is active.
 * @returns {void}
 */
function keepAlive() {
  if (trapped) {
    return;
  }
  keeping ??= openKeepAlive().finally(() => {
    keeping = null;
  });
}

/**
 * Stops keeping the worker: about 30 s later ChromeOS stops it, and the next
 * event starts a new one.
 * @returns {void}
 */
function letGo() {
  chrome.offscreen
    .closeDocument()
    .catch((/** @type {unknown} */ error) =>
      console.warn("keepAlive.close.failed", errorMessage(error)),
    );
}

/**
 * Creates the keep-alive offscreen document if it is not already present.
 * @returns {Promise<void>}
 */
async function openKeepAlive() {
  try {
    if (await chrome.offscreen.hasDocument()) {
      return;
    }
    await chrome.offscreen.createDocument({
      url: "offscreen.html",
      reasons: ["WORKERS"],
      justification: "Keeps the input method running between keystrokes.",
    });
  } catch (error) {
    console.warn("keepAlive.create.failed", errorMessage(error));
  }
}
