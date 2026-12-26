// Translates between chrome.input.ime and the taigi-web session: a ChromeOS
// key as the session's browser key, a session reply as chrome.input.ime calls.
// Pure, so Node tests it (web/tests/chromeos-calls.test.mjs).

/** @typedef {import("../types/shared.d.ts").BrowserKey} BrowserKey */
/** @typedef {import("../types/shared.d.ts").Reply} Reply */
/** @typedef {import("../types/shared.d.ts").WireEmit} WireEmit */
/** @typedef {import("../types/shared.d.ts").WireModeLine} WireModeLine */
/** @typedef {Extract<WireEmit, { type: "lookupTable" }>} LookupTableEmit */
/**
 * @typedef {{
 *   engineID: string,
 *   contextID: number,
 * }} ImeTarget
 */
/**
 * @typedef {(
 *   | ["setComposition", { contextID: number, text: string, cursor: number }]
 *   | ["clearComposition", { contextID: number }]
 *   | ["commitText", { contextID: number, text: string }]
 *   | ["deleteSurroundingText", { engineID: string, contextID: number, offset: number, length: number }]
 *   | ["setCandidates", { contextID: number, candidates: Array<{ candidate: string, id: number, label: string, annotation: string | undefined }> }]
 *   | ["setCandidateWindowProperties", { engineID: string, properties: { visible: boolean, vertical?: boolean, pageSize?: number, cursorVisible?: boolean, currentCandidateIndex?: number, totalCandidates?: number } }]
 *   | ["setCursorPosition", { contextID: number, candidateID: number }]
 * )} ImeCall
 */

/**
 * ChromeOS names some keys its own way (`Down`, `Esc`, `Ctrl`, and `""` for
 * Delete; recorded in linux-chromeos r1738485), so these are read by
 * position and given the DOM name `key.rs` expects. Printable keys keep
 * `key`, which follows the layout.
 * @type {Record<string, string>}
 */
const DOM_KEY_BY_CODE = {
  ArrowDown: "ArrowDown",
  ArrowUp: "ArrowUp",
  ArrowLeft: "ArrowLeft",
  ArrowRight: "ArrowRight",
  Escape: "Escape",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Enter: "Enter",
  NumpadEnter: "Enter",
  Backspace: "Backspace",
  Tab: "Tab",
  ShiftLeft: "Shift",
  ShiftRight: "Shift",
  ControlLeft: "Control",
  ControlRight: "Control",
  AltLeft: "Alt",
  CapsLock: "CapsLock",
};

/**
 * `web/crates/taigi-web/src/key.rs` `BrowserKey`. A ChromeOS key event has
 * no Meta (Search) and no repeat flag. Caps Lock is ignored, as on the page.
 * @param {chrome.input.ime.KeyboardEvent} keyData
 * @returns {string}
 */
export function keyJson(keyData) {
  /** @type {BrowserKey} */
  const browserKey = {
    key: DOM_KEY_BY_CODE[keyData.code] ?? keyData.key,
    code: keyData.code,
    shift: Boolean(keyData.shiftKey),
    ctrl: Boolean(keyData.ctrlKey),
    alt: Boolean(keyData.altKey),
    meta: false,
    repeat: false,
  };
  return JSON.stringify(browserKey);
}

/**
 * The session counts the caret in characters, Chrome in UTF-16 units: a
 * supplementary-plane Hanji counts once there and twice here.
 * @param {string} text
 * @param {number} caret
 * @returns {number}
 */
export function utf16Caret(text, caret) {
  return Array.from(text).slice(0, caret).join("").length;
}

/**
 * `[method, details]` pairs for `chrome.input.ime[method](details)`, in
 * order. The reply carries the whole candidate list with an absolute cursor;
 * ChromeOS draws one page, and `onCandidateClicked` answers with an ID that
 * counts from that page, which is what `clickCandidate` takes.
 * @param {Reply} reply
 * @param {ImeTarget} target
 * @returns {ImeCall[]}
 */
export function imeCalls(reply, { engineID, contextID }) {
  /** @type {ImeCall[]} */
  const calls = [];
  /** @type {Extract<ImeCall, ["commitText", { contextID: number, text: string }]> | null} */
  let lastCommit = null;
  for (const emit of reply.emits) {
    switch (emit.type) {
      case "preedit":
        lastCommit = null;
        calls.push([
          "setComposition",
          {
            contextID,
            text: emit.text,
            cursor: utf16Caret(emit.text, emit.caret),
          },
        ]);
        break;
      case "clearPreedit":
        lastCommit = null;
        calls.push(["clearComposition", { contextID }]);
        break;
      case "commit":
        if (lastCommit) {
          lastCommit[1].text += emit.text;
        } else {
          lastCommit = ["commitText", { contextID, text: emit.text }];
          calls.push(lastCommit);
        }
        break;
      case "deleteSurrounding":
        lastCommit = null;
        calls.push([
          "deleteSurroundingText",
          { engineID, contextID, offset: emit.offset, length: emit.count },
        ]);
        break;
      case "lookupTable":
        lastCommit = null;
        calls.push(...candidateCalls(emit, { engineID, contextID }));
        break;
      case "hideLookupTable":
        lastCommit = null;
        calls.push([
          "setCandidateWindowProperties",
          { engineID, properties: { visible: false } },
        ]);
        break;
      default:
        // modeChanged (the tray menu row), announceMode (a notification) and
        // openSettings are the worker's; the TPS key panel has no ChromeOS
        // surface.
        break;
    }
  }
  return calls;
}

/**
 * Splits translated IME calls around `chrome.input.ime.keyEventHandled` when a
 * handled key clears an active composition and then deletes surrounding text.
 * In Chromium's `InputMethodAsh`, `clearComposition` is buffered until
 * `ProcessKeyEventDone()` (`keyEventHandled`), whereas `deleteSurroundingText`
 * executes immediately against the still-active composition; deferring the
 * delete and subsequent calls until after `keyEventHandled` lets Ash clear the
 * composition first.
 * Unhandled replies (`handled === false`) MUST NOT split: `ProcessKeyEventDone(kNotHandled)`
 * calls `ConfirmComposition(true)` (only suppressed when `pending_commit_` is set)
 * and delivers the unfiltered key to the page, so deferred delete+commit would
 * double-commit and overwrite whatever caret/selection the key left (e.g. Ctrl+A).
 * Keeping one leftover space is the fail-safe outcome.
 * @param {ImeCall[]} calls
 * @param {boolean} handled
 * @returns {{ before: ImeCall[], after: ImeCall[] }}
 */
export function splitPostKeyCalls(calls, handled) {
  if (!handled) {
    return { before: calls, after: [] };
  }
  const clearIdx = calls.findIndex(([method]) => method === "clearComposition");
  if (clearIdx < 0) {
    return { before: calls, after: [] };
  }
  const deleteIdx = calls.findIndex(
    ([method], idx) => idx > clearIdx && method === "deleteSurroundingText",
  );
  if (deleteIdx < 0) {
    return { before: calls, after: [] };
  }
  return {
    before: calls.slice(0, deleteIdx),
    after: calls.slice(deleteIdx),
  };
}

/**
 * Converts a `lookupTable` emit into paged candidate window calls.
 * @param {LookupTableEmit} table
 * @param {ImeTarget} target
 * @returns {ImeCall[]}
 */
function candidateCalls(table, { engineID, contextID }) {
  const pageSize = Math.max(1, table.pageSize);
  const start = Math.floor(table.cursor / pageSize) * pageSize;
  const page = table.cells.slice(start, start + pageSize);
  /** @type {ImeCall[]} */
  const calls = [
    [
      "setCandidates",
      {
        contextID,
        candidates: page.map((cell, id) => ({
          candidate: cell.text,
          id,
          label: table.labels[id],
          annotation: cell.annotation,
        })),
      },
    ],
    [
      "setCandidateWindowProperties",
      {
        engineID,
        properties: {
          visible: true,
          vertical: table.vertical,
          pageSize,
          cursorVisible: table.cursorVisible,
          currentCandidateIndex: table.cursor,
          totalCandidates: table.cells.length,
        },
      },
    ],
  ];
  if (table.cursorVisible) {
    calls.push([
      "setCursorPosition",
      { contextID, candidateID: table.cursor - start },
    ]);
  }
  return calls;
}

/**
 * The tray menu's one row: the page's mode chip (`ime.js` `redrawModeLine`)
 * as text, the mode and the input script, or English and the Shift tap back.
 * @param {WireModeLine} line
 * @returns {chrome.input.ime.MenuItem}
 */
export function modeMenuItem({ isEnglish, mode, script, other }) {
  return {
    id: "mode",
    label: isEnglish ? `${mode} · ⇧ ${other}` : `${mode} · ${script}`,
  };
}

/**
 * Google Docs and X send `onReset` while the user types (McBopomofoWeb
 * `src/chromeos_ime.ts`, which skips its reset in these fields; not verified
 * here, both need a signed-in account). Recognised by the field's flags.
 * @param {chrome.input.ime.InputContext | null | undefined} context
 * @returns {boolean}
 */
export function isResetStorm(context) {
  if (context?.type !== "text") {
    return false;
  }
  const isGoogleDocs =
    !["characters", "words", "sentences"].includes(
      context.autoCapitalize ?? "",
    ) && context.spellCheck === false;
  const isX =
    context.autoCapitalize === "sentences" &&
    context.autoComplete === true &&
    context.autoCorrect === true &&
    context.shouldDoLearning === true &&
    context.spellCheck === true;
  return isGoogleDocs || isX;
}

const COMBINING_MARK = /\p{M}/u;

/**
 * The base Unicode scalar plus any trailing combining marks immediately before
 * UTF-16 offset `end` in `text`, or `""` at offset 0. Preserves NBSP
 * (`\u00A0`) verbatim and validates UTF-16 surrogate pairs.
 * @param {string} text
 * @param {number} end
 * @returns {string}
 */
export function clusterBefore(text, end) {
  let pos = Math.min(end, text.length);
  let acc = "";
  while (pos > 0) {
    const unit = text.charCodeAt(pos - 1);
    const isSurrogate =
      unit >= 0xdc00 &&
      unit <= 0xdfff &&
      pos >= 2 &&
      text.charCodeAt(pos - 2) >= 0xd800 &&
      text.charCodeAt(pos - 2) <= 0xdbff;
    const step = isSurrogate ? 2 : 1;
    pos -= step;
    const scalar = text.slice(pos, pos + step);
    acc = scalar + acc;
    if (!COMBINING_MARK.test(scalar)) {
      break;
    }
  }
  return acc;
}

/**
 * The single Unicode scalar starting at UTF-16 offset `start` in `text`, or
 * `""` at or past the end. Preserves NBSP (`\u00A0`) verbatim.
 * @param {string} text
 * @param {number} start
 * @returns {string}
 */
export function scalarAfter(text, start) {
  if (start < 0 || start >= text.length) {
    return "";
  }
  const point = text.codePointAt(start);
  return point === undefined ? "" : String.fromCodePoint(point);
}

/**
 * @typedef {{
 *   kind: "delete" | "commit",
 *   expectedCaret: number | null,
 *   committedText: string | null,
 *   sentinelAbsIndex: number | null,
 * }} PendingWrite
 */
/**
 * @typedef {{
 *   caret: number | null,
 *   text: string,
 * }} StalePreeditEcho
 */

const MODIFIER_KEYS = new Set([
  "Shift",
  "Control",
  "Ctrl",
  "Alt",
  "Meta",
  "OS",
  "CapsLock",
  "NumLock",
  "ScrollLock",
  "ShiftLeft",
  "ShiftRight",
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

/**
 * Checks whether `textBeforeFocus` ends with `committedText`, handling
 * ChromeOS's sliding surrounding-text window when `offset > 0` and promoting
 * a trailing NBSP back to ASCII space when `committedText` ended with `" "`.
 * @param {string} textBeforeFocus
 * @param {number} offset
 * @param {string} committedText
 * @returns {boolean}
 */
function matchesCommittedSuffix(textBeforeFocus, offset, committedText) {
  if (committedText.length === 0) {
    return false;
  }
  const normalizedText =
    committedText.endsWith(" ") && textBeforeFocus.endsWith("\u00a0")
      ? `${textBeforeFocus.slice(0, -1)} `
      : textBeforeFocus;
  if (normalizedText.length >= committedText.length) {
    return normalizedText.endsWith(committedText);
  }
  return (
    offset > 0 &&
    normalizedText.length > 0 &&
    committedText.endsWith(normalizedText)
  );
}

/**
 * Returns true when `sentinelAbsIndex` falls inside `info.text` and the
 * UTF-16 code unit at that index is no longer `\uFEFF`.
 * @param {chrome.input.ime.SurroundingTextInfo} info
 * @param {number} sentinelAbsIndex
 * @returns {boolean}
 */
function isSentinelKnownGone(info, sentinelAbsIndex) {
  const localSentinel = sentinelAbsIndex - info.offset;
  return (
    localSentinel >= 0 &&
    localSentinel < info.text.length &&
    info.text.charCodeAt(localSentinel) !== 0xfeff
  );
}

/**
 * Verifies that `textBeforeFocus` ends with `committedText` (when present) and
 * that neither `sentinelAbsIndex` (when in window) nor the character
 * immediately before `committedText` is still `\uFEFF`, distinguishing Slate
 * sentinel removal from a non-Slate BOM that is still in place.
 * @param {chrome.input.ime.SurroundingTextInfo} info
 * @param {string} textBeforeFocus
 * @param {string | null} committedText
 * @param {number} sentinelAbsIndex
 * @returns {boolean}
 */
function isSentinelRemovedBeforeCommitted(
  info,
  textBeforeFocus,
  committedText,
  sentinelAbsIndex,
) {
  if (
    committedText !== null &&
    !matchesCommittedSuffix(textBeforeFocus, info.offset, committedText)
  ) {
    return false;
  }
  const localSentinel = sentinelAbsIndex - info.offset;
  if (localSentinel >= 0 && localSentinel < info.text.length) {
    if (info.text.charCodeAt(localSentinel) === 0xfeff) {
      return false;
    }
  } else if (
    committedText === null ||
    textBeforeFocus.length < committedText.length
  ) {
    return false;
  }
  if (
    committedText !== null &&
    textBeforeFocus.length >= committedText.length
  ) {
    const beforeIdx = textBeforeFocus.length - committedText.length - 1;
    if (beforeIdx >= 0 && textBeforeFocus.charCodeAt(beforeIdx) === 0xfeff) {
      return false;
    }
  }
  return true;
}

/**
 * Matches a surrounding-text caret and suffix against a pending write entry,
 * tolerating Slate's `-1` offset shift when a preceding `\uFEFF` sentinel is removed.
 * @param {number} absCaret
 * @param {chrome.input.ime.SurroundingTextInfo} info
 * @param {string} textBeforeFocus
 * @param {PendingWrite} entry
 * @returns {"exact" | "sentinelRemoved" | null}
 */
function matchesPendingEntry(absCaret, info, textBeforeFocus, entry) {
  if (entry.expectedCaret !== null) {
    if (
      absCaret === entry.expectedCaret &&
      (entry.sentinelAbsIndex === null ||
        !isSentinelKnownGone(info, entry.sentinelAbsIndex)) &&
      (entry.committedText === null ||
        matchesCommittedSuffix(
          textBeforeFocus,
          info.offset,
          entry.committedText,
        ))
    ) {
      return "exact";
    }
    if (
      entry.sentinelAbsIndex !== null &&
      entry.expectedCaret > 0 &&
      absCaret === entry.expectedCaret - 1 &&
      isSentinelRemovedBeforeCommitted(
        info,
        textBeforeFocus,
        entry.committedText,
        entry.sentinelAbsIndex,
      )
    ) {
      return "sentinelRemoved";
    }
    return null;
  }
  if (
    entry.committedText !== null &&
    matchesCommittedSuffix(textBeforeFocus, info.offset, entry.committedText)
  ) {
    return "exact";
  }
  return null;
}

/**
 * Strips the active composition string from `info` so document look-behind
 * and look-ahead never expose the preedit itself as committed text.
 * Checks `expectedBaseCaret` before substring matching so clients that omit
 * preedit from surrounding text do not match identical document text earlier.
 * @param {chrome.input.ime.SurroundingTextInfo} info
 * @param {string} preeditText
 * @param {number} preeditUtf16Caret
 * @param {number | null} expectedBaseCaret
 * @returns {{ found: true, cleanAbsCaret: number, textBefore: string, charBefore: string, charAfter: string } | { found: false }}
 */
function extractAroundPreedit(
  info,
  preeditText,
  preeditUtf16Caret,
  expectedBaseCaret,
) {
  if (
    expectedBaseCaret !== null &&
    info.offset + info.focus === expectedBaseCaret &&
    (preeditUtf16Caret > 0 ||
      preeditText.length === 0 ||
      !info.text.startsWith(preeditText, info.focus))
  ) {
    return {
      found: true,
      cleanAbsCaret: expectedBaseCaret,
      textBefore: info.text.slice(0, info.focus),
      charBefore: clusterBefore(info.text, info.focus),
      charAfter: scalarAfter(info.text, info.focus),
    };
  }
  const candidates = [
    info.focus - preeditUtf16Caret,
    info.focus - preeditText.length,
  ];
  for (const start of candidates) {
    if (
      preeditText.length > 0 &&
      start >= 0 &&
      info.text.startsWith(preeditText, start)
    ) {
      return {
        found: true,
        cleanAbsCaret: info.offset + start,
        textBefore: info.text.slice(0, start),
        charBefore: clusterBefore(info.text, start),
        charAfter: scalarAfter(info.text, start + preeditText.length),
      };
    }
  }
  return { found: false };
}

/**
 * Tracks ChromeOS `onSurroundingTextChanged` snapshots, distinguishing
 * confirmations of this worker's own writes and composition echoes from
 * unexpected caret jumps, foreign edits, and selections (roadmap D12).
 */
export class SurroundingTracker {
  hasSurrounding = false;
  available = false;
  hasSelection = false;
  charBefore = "";
  charAfter = "";
  /** @type {number | null} */
  absCaret = null;
  isComposing = false;
  preeditText = "";
  preeditUtf16Caret = 0;
  /** @type {number | null} */
  preCompAbsCaret = null;
  /** @type {PendingWrite[]} */
  pendingWrites = [];
  /** @type {number | null} */
  pendingClearCaret = null;
  /** @type {StalePreeditEcho[]} */
  stalePreeditEchoes = [];
  /**
   * Caret offset after our own commit ending in ASCII `" "`, so contenteditable
   * NBSP (`\u00a0`) normalization is promoted back to `" "` only there.
   * @type {number | null}
   */
  ownTrailingSpaceCaret = null;
  /**
   * UTF-16 offset of a Slate `\uFEFF` sentinel that was still present on
   * the last `"exact"` confirmation, so a subsequent asynchronous removal
   * snapshot shifts offsets left by 1 without disarming.
   * @type {number | null}
   */
  sentinelAbsIndex = null;

  /** Full reset for focus/blur/deactivated/non-storm reset transitions. */
  reset() {
    this.hasSurrounding = false;
    this.available = false;
    this.hasSelection = false;
    this.charBefore = "";
    this.charAfter = "";
    this.absCaret = null;
    this.isComposing = false;
    this.preeditText = "";
    this.preeditUtf16Caret = 0;
    this.preCompAbsCaret = null;
    this.pendingWrites = [];
    this.pendingClearCaret = null;
    this.stalePreeditEchoes = [];
    this.ownTrailingSpaceCaret = null;
    this.sentinelAbsIndex = null;
  }

  /**
   * Soft invalidation for reset storms (Google Docs / X): drops cached cursor
   * context and pending expectations while retaining `hasSurrounding` and any
   * live composition text so preedit echoes are never exposed as document text.
   */
  clear() {
    this.available = false;
    this.hasSelection = false;
    this.charBefore = "";
    this.charAfter = "";
    this.absCaret = null;
    this.preCompAbsCaret = null;
    this.pendingWrites = [];
    this.pendingClearCaret = null;
    this.stalePreeditEchoes = [];
    this.ownTrailingSpaceCaret = null;
    this.sentinelAbsIndex = null;
  }

  /**
   * Invalidates cached surrounding text when a non-modifier `keydown` passes
   * through unhandled, so stale `charBefore` never survives an unseen edit.
   * @param {chrome.input.ime.KeyboardEvent} keyData
   */
  noteUnhandledKey(keyData) {
    if (
      keyData.type !== "keydown" ||
      MODIFIER_KEYS.has(keyData.key) ||
      MODIFIER_KEYS.has(keyData.code)
    ) {
      return;
    }
    this.available = false;
    this.hasSelection = false;
    this.charBefore = "";
    this.charAfter = "";
    this.ownTrailingSpaceCaret = null;
    this.sentinelAbsIndex = null;
    this.stalePreeditEchoes = [];
  }

  /**
   * Treats NBSP and ASCII space as equal at our own trailing-space caret so
   * contenteditable turning `guá<NBSP>` into `guá -` on composition start
   * does not falsely disarm auto-space.
   * @param {string} cached
   * @param {string} incoming
   * @param {number} caret
   * @returns {boolean}
   */
  sameCharBefore(cached, incoming, caret) {
    if (cached === incoming) {
      return true;
    }
    return (
      this.ownTrailingSpaceCaret !== null &&
      caret === this.ownTrailingSpaceCaret &&
      ((cached === "\u00a0" && incoming === " ") ||
        (cached === " " && incoming === "\u00a0"))
    );
  }

  /**
   * Records writes and composition changes emitted by a session reply so the
   * resulting asynchronous `onSurroundingTextChanged` events do not falsely
   * disarm auto-space.
   * @param {Reply} reply
   */
  noteReply(reply) {
    let cursor =
      this.pendingWrites.length > 0
        ? this.pendingWrites[this.pendingWrites.length - 1].expectedCaret
        : this.isComposing
          ? this.preCompAbsCaret
          : this.absCaret;
    let wrote = false;
    const inheritedSentinel =
      this.pendingWrites.length > 0
        ? this.pendingWrites[this.pendingWrites.length - 1].sentinelAbsIndex
        : this.sentinelAbsIndex;
    let activeSentinelAbsIndex =
      inheritedSentinel !== null
        ? inheritedSentinel
        : this.pendingWrites.length === 0 &&
            this.charBefore === "\uFEFF" &&
            cursor !== null &&
            cursor > 0
          ? cursor - 1
          : null;
    /** @type {PendingWrite[]} */
    const addedWrites = [];
    /** @type {string | null} */
    let pendingCommit = null;

    const flushCommit = () => {
      if (pendingCommit === null) {
        return;
      }
      wrote = true;
      const committedText = pendingCommit;
      cursor = cursor !== null ? cursor + committedText.length : null;
      addedWrites.push({
        kind: "commit",
        expectedCaret: cursor,
        committedText,
        sentinelAbsIndex: activeSentinelAbsIndex,
      });
      pendingCommit = null;
    };

    /** @param {number | null} caret @param {string} text */
    const recordStaleEcho = (caret, text) => {
      if (text.length === 0) {
        return;
      }
      const prev = this.stalePreeditEchoes[this.stalePreeditEchoes.length - 1];
      if (prev && prev.caret === caret && prev.text === text) {
        return;
      }
      this.stalePreeditEchoes.push({ caret, text });
      if (this.stalePreeditEchoes.length > 16) {
        this.stalePreeditEchoes = this.stalePreeditEchoes.slice(-16);
      }
    };

    for (const emit of reply.emits) {
      switch (emit.type) {
        case "commit":
          pendingCommit = (pendingCommit ?? "") + emit.text;
          break;
        case "deleteSurrounding":
          flushCommit();
          wrote = true;
          cursor = cursor !== null ? Math.max(0, cursor - emit.count) : null;
          if (
            cursor !== null &&
            activeSentinelAbsIndex !== null &&
            cursor <= activeSentinelAbsIndex
          ) {
            activeSentinelAbsIndex = null;
          }
          addedWrites.push({
            kind: "delete",
            expectedCaret: cursor,
            committedText: null,
            sentinelAbsIndex: activeSentinelAbsIndex,
          });
          break;
        case "preedit": {
          flushCommit();
          if (!this.isComposing) {
            if (this.pendingWrites.length === 0 && addedWrites.length === 0) {
              this.stalePreeditEchoes = [];
            }
            this.preCompAbsCaret = cursor;
          }
          this.isComposing = true;
          this.preeditText = emit.text;
          this.preeditUtf16Caret = utf16Caret(emit.text, emit.caret);
          const base = this.preCompAbsCaret;
          recordStaleEcho(
            base !== null ? base + this.preeditUtf16Caret : null,
            this.preeditText.slice(0, this.preeditUtf16Caret),
          );
          if (this.preeditUtf16Caret !== this.preeditText.length) {
            recordStaleEcho(
              base !== null ? base + this.preeditText.length : null,
              this.preeditText,
            );
          }
          break;
        }
        case "clearPreedit":
          flushCommit();
          if (this.isComposing) {
            const base = this.preCompAbsCaret;
            recordStaleEcho(
              base !== null ? base + this.preeditUtf16Caret : null,
              this.preeditText.slice(0, this.preeditUtf16Caret),
            );
            if (this.preeditUtf16Caret !== this.preeditText.length) {
              recordStaleEcho(
                base !== null ? base + this.preeditText.length : null,
                this.preeditText,
              );
            }
            this.pendingClearCaret = cursor;
          }
          this.isComposing = false;
          this.preeditText = "";
          this.preeditUtf16Caret = 0;
          break;
        default:
          break;
      }
    }
    flushCommit();

    if (!this.isComposing) {
      this.preCompAbsCaret = null;
    }
    if (wrote) {
      if (activeSentinelAbsIndex === null) {
        this.sentinelAbsIndex = null;
      }
      this.available = false;
      this.hasSelection = false;
      this.pendingWrites.push(...addedWrites);
    } else if (
      this.pendingClearCaret !== null &&
      this.pendingWrites.length === 0
    ) {
      this.pendingClearCaret = null;
    }
  }

  /**
   * Processes one `chrome.input.ime.onSurroundingTextChanged` snapshot.
   * @param {chrome.input.ime.SurroundingTextInfo} info
   * @returns {{ disarm: boolean }}
   */
  update(info) {
    this.hasSurrounding = true;
    const isValid =
      typeof info?.text === "string" &&
      Number.isInteger(info.focus) &&
      Number.isInteger(info.anchor) &&
      Number.isInteger(info.offset) &&
      info.offset >= 0 &&
      info.focus >= 0 &&
      info.focus <= info.text.length &&
      info.anchor >= 0 &&
      info.anchor <= info.text.length;
    if (!isValid || info.focus !== info.anchor) {
      this.available = false;
      this.hasSelection = isValid && info.focus !== info.anchor;
      this.absCaret = null;
      this.pendingWrites = [];
      this.pendingClearCaret = null;
      this.stalePreeditEchoes = [];
      this.ownTrailingSpaceCaret = null;
      this.sentinelAbsIndex = null;
      if (this.isComposing) {
        this.preCompAbsCaret = null;
      }
      return { disarm: true };
    }

    this.hasSelection = false;
    const absCaret = info.offset + info.focus;
    const textBeforeFocus = info.text.slice(0, info.focus);

    if (this.pendingWrites.length > 0) {
      // Case A: a pending commit and the next composition arrived in one snapshot.
      if (this.isComposing) {
        let stripped = extractAroundPreedit(
          info,
          this.preeditText,
          this.preeditUtf16Caret,
          this.preCompAbsCaret,
        );
        const last = this.pendingWrites[this.pendingWrites.length - 1];
        let matchKind = stripped.found
          ? matchesPendingEntry(
              stripped.cleanAbsCaret,
              info,
              stripped.textBefore,
              last,
            )
          : null;
        if (
          matchKind === null &&
          last.sentinelAbsIndex !== null &&
          this.preCompAbsCaret !== null &&
          info.offset + info.focus === this.preCompAbsCaret
        ) {
          // A 1-UTF-16-unit preedit can cancel Slate's -1 sentinel shift so
          // `offset + focus` collides with the unshifted `preCompAbsCaret`.
          const fallback = extractAroundPreedit(
            info,
            this.preeditText,
            this.preeditUtf16Caret,
            null,
          );
          if (fallback.found) {
            const fallbackKind = matchesPendingEntry(
              fallback.cleanAbsCaret,
              info,
              fallback.textBefore,
              last,
            );
            if (fallbackKind === "sentinelRemoved") {
              stripped = fallback;
              matchKind = fallbackKind;
            }
          }
        }
        if (matchKind !== null && stripped.found) {
          this.pendingWrites = [];
          this.pendingClearCaret = null;
          this.sentinelAbsIndex =
            matchKind === "exact" ? last.sentinelAbsIndex : null;
          this.ownTrailingSpaceCaret = last.committedText?.endsWith(" ")
            ? stripped.cleanAbsCaret
            : null;
          this.available = true;
          this.absCaret = stripped.cleanAbsCaret;
          this.preCompAbsCaret = stripped.cleanAbsCaret;
          this.charBefore = stripped.charBefore;
          this.charAfter = stripped.charAfter;
          return { disarm: false };
        }
      }

      // Case B: normal intermediate or final confirmation of pending writes.
      let match = -1;
      /** @type {"exact" | "sentinelRemoved" | null} */
      let matchKind = null;
      for (let i = 0; i < this.pendingWrites.length; i += 1) {
        const kind = matchesPendingEntry(
          absCaret,
          info,
          textBeforeFocus,
          this.pendingWrites[i],
        );
        if (kind !== null) {
          match = i;
          matchKind = kind;
          break;
        }
      }
      if (match >= 0) {
        const matched = this.pendingWrites[match];
        this.pendingWrites = this.pendingWrites.slice(match + 1);
        if (matchKind === "sentinelRemoved") {
          this.pendingWrites = this.pendingWrites.map((entry) => ({
            ...entry,
            expectedCaret:
              entry.expectedCaret !== null && entry.expectedCaret > 0
                ? entry.expectedCaret - 1
                : entry.expectedCaret,
            sentinelAbsIndex: null,
          }));
          if (this.pendingClearCaret !== null && this.pendingClearCaret > 0) {
            this.pendingClearCaret -= 1;
          }
          if (this.preCompAbsCaret !== null && this.preCompAbsCaret > 0) {
            this.preCompAbsCaret -= 1;
          }
          this.sentinelAbsIndex = null;
        }
        if (this.pendingWrites.length === 0) {
          this.pendingClearCaret = null;
          if (matchKind === "exact") {
            this.sentinelAbsIndex = matched.sentinelAbsIndex;
          }
          if (!this.isComposing) {
            this.stalePreeditEchoes = [];
          }
          this.ownTrailingSpaceCaret = matched.committedText?.endsWith(" ")
            ? absCaret
            : null;
          this.available = true;
          this.absCaret = absCaret;
          this.charBefore = clusterBefore(info.text, info.focus);
          this.charAfter = scalarAfter(info.text, info.focus);
          if (this.isComposing) {
            this.preCompAbsCaret = absCaret;
          }
        } else {
          this.available = false;
          this.absCaret = absCaret;
        }
        return { disarm: false };
      }

      // Case C: intermediate snapshot emitted by `clearComposition` before `commitText`.
      if (
        this.pendingClearCaret !== null &&
        absCaret === this.pendingClearCaret
      ) {
        this.pendingClearCaret = null;
        this.available = false;
        return { disarm: false };
      }

      // Case D: late stale `setComposition` echo arriving after commit was noted.
      if (
        this.stalePreeditEchoes.some(
          (echo) =>
            (echo.caret === null || echo.caret === absCaret) &&
            matchesCommittedSuffix(textBeforeFocus, info.offset, echo.text),
        )
      ) {
        this.available = false;
        return { disarm: false };
      }

      // Case E: foreign caret jump or mismatch after an unknown-baseline write.
      this.pendingWrites = [];
      this.pendingClearCaret = null;
      this.stalePreeditEchoes = [];
      this.ownTrailingSpaceCaret = null;
      this.sentinelAbsIndex = null;
      if (this.isComposing) {
        const stripped = extractAroundPreedit(
          info,
          this.preeditText,
          this.preeditUtf16Caret,
          null,
        );
        if (stripped.found) {
          this.available = true;
          this.absCaret = stripped.cleanAbsCaret;
          this.preCompAbsCaret = stripped.cleanAbsCaret;
          this.charBefore = stripped.charBefore;
          this.charAfter = stripped.charAfter;
        } else {
          this.available = false;
          this.absCaret = null;
          this.preCompAbsCaret = null;
          this.charBefore = "";
          this.charAfter = "";
        }
      } else {
        this.available = true;
        this.absCaret = absCaret;
        this.charBefore = clusterBefore(info.text, info.focus);
        this.charAfter = scalarAfter(info.text, info.focus);
      }
      return { disarm: true };
    }

    if (this.isComposing) {
      const sentinelKnownGone =
        this.sentinelAbsIndex !== null &&
        this.preCompAbsCaret !== null &&
        this.preCompAbsCaret > 0 &&
        isSentinelKnownGone(info, this.sentinelAbsIndex);
      const expectedBase =
        sentinelKnownGone && this.preCompAbsCaret !== null
          ? this.preCompAbsCaret - 1
          : this.preCompAbsCaret;
      const stripped = extractAroundPreedit(
        info,
        this.preeditText,
        this.preeditUtf16Caret,
        expectedBase,
      );
      const isCurrent =
        stripped.found &&
        (expectedBase === null || stripped.cleanAbsCaret === expectedBase);
      if (
        !isCurrent &&
        !(
          sentinelKnownGone &&
          stripped.found &&
          stripped.cleanAbsCaret === this.preCompAbsCaret
        ) &&
        this.stalePreeditEchoes.some(
          (echo) =>
            (echo.caret === null
              ? this.preCompAbsCaret === null
              : echo.caret === absCaret) &&
            matchesCommittedSuffix(textBeforeFocus, info.offset, echo.text),
        )
      ) {
        return { disarm: false };
      }
      if (!stripped.found) {
        this.available = false;
        this.absCaret = null;
        this.preCompAbsCaret = null;
        this.charBefore = "";
        this.charAfter = "";
        this.ownTrailingSpaceCaret = null;
        this.sentinelAbsIndex = null;
        return { disarm: true };
      }
      if (sentinelKnownGone) {
        if (
          this.preCompAbsCaret !== null &&
          stripped.cleanAbsCaret === this.preCompAbsCaret - 1 &&
          (!this.available ||
            (this.sameCharBefore(
              this.charBefore,
              stripped.charBefore,
              this.preCompAbsCaret,
            ) &&
              stripped.charAfter === this.charAfter))
        ) {
          if (this.ownTrailingSpaceCaret === this.preCompAbsCaret) {
            this.ownTrailingSpaceCaret = stripped.cleanAbsCaret;
          }
          this.preCompAbsCaret = stripped.cleanAbsCaret;
          this.absCaret = stripped.cleanAbsCaret;
          this.available = true;
          this.charBefore = stripped.charBefore;
          this.charAfter = stripped.charAfter;
          this.sentinelAbsIndex = null;
          return { disarm: false };
        }
      } else if (
        this.preCompAbsCaret !== null &&
        stripped.cleanAbsCaret === this.preCompAbsCaret
      ) {
        if (!this.available) {
          this.available = true;
          this.absCaret = stripped.cleanAbsCaret;
          this.charBefore = stripped.charBefore;
          this.charAfter = stripped.charAfter;
          return { disarm: false };
        }
        if (
          this.sameCharBefore(
            this.charBefore,
            stripped.charBefore,
            stripped.cleanAbsCaret,
          ) &&
          stripped.charAfter === this.charAfter
        ) {
          this.charBefore = stripped.charBefore;
          return { disarm: false };
        }
      }
      this.available = true;
      this.absCaret = stripped.cleanAbsCaret;
      this.preCompAbsCaret = stripped.cleanAbsCaret;
      this.charBefore = stripped.charBefore;
      this.charAfter = stripped.charAfter;
      this.ownTrailingSpaceCaret = null;
      this.sentinelAbsIndex = null;
      return { disarm: true };
    }

    const charBefore = clusterBefore(info.text, info.focus);
    const charAfter = scalarAfter(info.text, info.focus);

    if (
      this.available &&
      absCaret === this.absCaret &&
      this.sameCharBefore(this.charBefore, charBefore, absCaret) &&
      charAfter === this.charAfter
    ) {
      this.charBefore = charBefore;
      this.stalePreeditEchoes = [];
      return { disarm: false };
    }

    if (
      this.available &&
      this.sentinelAbsIndex !== null &&
      this.absCaret !== null &&
      this.absCaret > 0 &&
      absCaret === this.absCaret - 1 &&
      isSentinelKnownGone(info, this.sentinelAbsIndex) &&
      this.sameCharBefore(this.charBefore, charBefore, this.absCaret) &&
      charAfter === this.charAfter
    ) {
      if (this.ownTrailingSpaceCaret === this.absCaret) {
        this.ownTrailingSpaceCaret = absCaret;
      }
      this.absCaret = absCaret;
      this.sentinelAbsIndex = null;
      this.charBefore = charBefore;
      this.stalePreeditEchoes = [];
      return { disarm: false };
    }

    // Ignore late preedit echoes left over after Escape or Backspace-to-empty.
    if (
      this.stalePreeditEchoes.some(
        (echo) =>
          (echo.caret === null || echo.caret === absCaret) &&
          matchesCommittedSuffix(textBeforeFocus, info.offset, echo.text),
      )
    ) {
      return { disarm: false };
    }

    if (this.absCaret === null) {
      this.available = true;
      this.absCaret = absCaret;
      this.charBefore = charBefore;
      this.charAfter = charAfter;
      return { disarm: false };
    }

    this.available = true;
    this.absCaret = absCaret;
    this.charBefore = charBefore;
    this.charAfter = charAfter;
    this.ownTrailingSpaceCaret = null;
    this.sentinelAbsIndex = null;
    return { disarm: true };
  }

  /**
   * Returns the cursor snapshot to pass into `Session.setHostCursor`.
   * @returns {{ available: boolean, hasSelection: boolean, charBefore: string, charAfter: string, canDeleteSurrounding: boolean }}
   */
  hostCursor() {
    const charBefore =
      this.available &&
      this.charBefore === "\u00a0" &&
      this.ownTrailingSpaceCaret !== null &&
      this.absCaret === this.ownTrailingSpaceCaret
        ? " "
        : this.charBefore;
    return {
      available: this.available,
      hasSelection: this.hasSelection,
      charBefore,
      charAfter: this.charAfter,
      canDeleteSurrounding: this.hasSurrounding,
    };
  }
}

/**
 * Serializes ChromeOS IME lifecycle, surrounding-text, key, candidate, and
 * storage listeners over one queue while rejecting stale `contextID` events.
 * Extracted for Node unit testing (`tests/chromeos-worker.test.mjs`).
 * @param {{
 *   started: Promise<unknown>,
 *   surrounding: SurroundingTracker,
 *   isResetStorm: (context: chrome.input.ime.InputContext | null) => boolean,
 *   keepAlive: () => void,
 *   letGo: () => void,
 *   isTrapped: () => boolean,
 *   showModeInTray: (isActive: boolean) => void,
 *   syncHostCursor: () => void,
 *   beginSession: () => void,
 *   endSession: () => void,
 *   focusLost: () => void,
 *   disarmAutoSpace: () => void,
 *   handleKey: (keyData: chrome.input.ime.KeyboardEvent) => { handled: boolean, afterCalls: ImeCall[] },
 *   runAfterCalls: (afterCalls: ImeCall[]) => Promise<void>,
 *   keyEventHandled: (requestId: string, handled: boolean) => void,
 *   clickCandidate: (candidateID: number) => void,
 *   onError?: (label: string, error: unknown) => void,
 * }} deps
 */
export function createWorkerLifecycle(deps) {
  /** @type {chrome.input.ime.InputContext | null} */
  let context = null;
  /** @type {number | null} */
  let latestContextID = null;
  let active = false;
  /** @type {Promise<void>} */
  let queue = deps.started.then(() => undefined);

  const reportError =
    deps.onError ?? ((label, error) => console.error(label, error));

  /**
   * @param {string} label
   * @param {() => void | Promise<void>} task
   */
  function enqueue(label, task) {
    queue = queue
      .then(task)
      .catch((/** @type {unknown} */ error) => reportError(label, error));
  }

  function leaveField() {
    deps.surrounding.reset();
    deps.endSession();
    deps.focusLost();
    context = null;
  }

  function activateNow() {
    deps.keepAlive();
    if (!active) {
      active = true;
      deps.showModeInTray(active);
    }
  }

  return {
    enqueue,
    getContext: () => context,
    isActive: () => active,
    drain: () => queue,
    onActivate() {
      deps.keepAlive();
      enqueue("activate.failed", activateNow);
    },
    onDeactivated() {
      latestContextID = null;
      enqueue("deactivated.failed", () => {
        active = false;
        leaveField();
        if (!deps.isTrapped()) {
          deps.letGo();
        }
      });
    },
    /** @param {chrome.input.ime.InputContext} focused */
    onFocus(focused) {
      latestContextID = focused.contextID;
      enqueue("focus.failed", () => {
        // Out-of-order onFocus(B) before onBlur(A): tear down Field A first.
        if (context !== null) {
          leaveField();
        }
        deps.surrounding.reset();
        context = focused;
        activateNow();
        deps.beginSession();
      });
    },
    /** @param {number} contextID */
    onBlur(contextID) {
      if (latestContextID === contextID) {
        latestContextID = null;
      }
      enqueue("blur.failed", () => {
        if (context?.contextID === contextID) {
          leaveField();
        }
      });
    },
    /** @param {chrome.input.ime.SurroundingTextInfo} info */
    onSurroundingTextChanged(info) {
      enqueue("surrounding.failed", () => {
        if (deps.surrounding.update(info).disarm) {
          deps.disarmAutoSpace();
        }
      });
    },
    onReset() {
      enqueue("reset.failed", () => {
        if (deps.isResetStorm(context)) {
          deps.surrounding.clear();
          deps.disarmAutoSpace();
          return;
        }
        deps.surrounding.reset();
        deps.endSession();
        deps.beginSession();
      });
    },
    /**
     * @param {chrome.input.ime.KeyboardEvent} keyData
     * @param {string} requestId
     */
    onKeyEvent(keyData, requestId) {
      const arrivedContextID = latestContextID;
      enqueue("ime.queue.failed", async () => {
        let handled = false;
        /** @type {ImeCall[]} */
        let afterCalls = [];
        try {
          if (context && context.contextID === arrivedContextID) {
            deps.syncHostCursor();
            const result = deps.handleKey(keyData);
            handled = result.handled;
            afterCalls = result.afterCalls;
          }
        } catch (error) {
          reportError("key.failed", error);
        } finally {
          deps.keyEventHandled(requestId, handled);
        }
        if (afterCalls.length > 0 && context?.contextID === arrivedContextID) {
          await deps.runAfterCalls(afterCalls);
        }
      });
    },
    /** @param {number} candidateID */
    onCandidateClicked(candidateID) {
      const clickedContextID = latestContextID;
      enqueue("ime.queue.failed", () => {
        try {
          if (context && context.contextID === clickedContextID) {
            deps.syncHostCursor();
            deps.clickCandidate(candidateID);
          }
        } catch (error) {
          reportError("candidate.failed", error);
        }
      });
    },
  };
}
