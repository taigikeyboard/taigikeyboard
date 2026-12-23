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
 * Tracks ChromeOS `onSurroundingTextChanged` snapshots, distinguishing
 * confirmations of this worker's own writes and composition echoes from
 * unexpected caret jumps, foreign edits, and selections (roadmap D12).
 */
export class SurroundingTracker {
  hasSurrounding = false;
  available = false;
  charBefore = "";
  charAfter = "";
  /** @type {number | null} */
  absCaret = null;
  isComposing = false;
  /** @type {number | null} */
  preCompAbsCaret = null;
  preeditUtf16Len = 0;
  preeditUtf16Caret = 0;
  /** @type {number[]} */
  pendingExpectedCarets = [];

  /** Full reset for focus/blur/deactivated/non-storm reset transitions. */
  reset() {
    this.hasSurrounding = false;
    this.available = false;
    this.charBefore = "";
    this.charAfter = "";
    this.absCaret = null;
    this.isComposing = false;
    this.preCompAbsCaret = null;
    this.preeditUtf16Len = 0;
    this.preeditUtf16Caret = 0;
    this.pendingExpectedCarets = [];
  }

  /**
   * Soft invalidation for reset storms (Google Docs / X): drops cached cursor
   * context and pending expectations while retaining `hasSurrounding`.
   */
  clear() {
    this.available = false;
    this.charBefore = "";
    this.charAfter = "";
    this.absCaret = null;
    this.pendingExpectedCarets = [];
  }

  /**
   * Records writes and composition changes emitted by a session reply so the
   * resulting asynchronous `onSurroundingTextChanged` events do not falsely
   * disarm auto-space.
   * @param {Reply} reply
   */
  noteReply(reply) {
    let cursor =
      this.pendingExpectedCarets.length > 0
        ? this.pendingExpectedCarets[this.pendingExpectedCarets.length - 1]
        : this.isComposing
          ? this.preCompAbsCaret
          : this.absCaret;
    let wrote = false;
    /** @type {number[]} */
    const expected = [];
    /** @type {string | null} */
    let pendingCommit = null;

    const flushCommit = () => {
      if (pendingCommit === null) {
        return;
      }
      wrote = true;
      if (cursor !== null) {
        cursor += pendingCommit.length;
        expected.push(cursor);
      }
      pendingCommit = null;
    };

    for (const emit of reply.emits) {
      switch (emit.type) {
        case "commit":
          pendingCommit = (pendingCommit ?? "") + emit.text;
          break;
        case "deleteSurrounding":
          flushCommit();
          wrote = true;
          if (cursor !== null) {
            cursor = Math.max(0, cursor - emit.count);
            expected.push(cursor);
          }
          break;
        case "preedit":
          flushCommit();
          if (!this.isComposing) {
            this.preCompAbsCaret = cursor;
          }
          this.isComposing = true;
          this.preeditUtf16Len = emit.text.length;
          this.preeditUtf16Caret = utf16Caret(emit.text, emit.caret);
          break;
        case "clearPreedit":
          flushCommit();
          this.isComposing = false;
          this.preeditUtf16Len = 0;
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
      this.available = false;
      if (expected.length > 0) {
        this.pendingExpectedCarets.push(...expected);
      }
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
      this.absCaret = null;
      this.pendingExpectedCarets = [];
      return { disarm: true };
    }

    const absCaret = info.offset + info.focus;
    const charBefore = clusterBefore(info.text, info.focus);
    const charAfter = scalarAfter(info.text, info.focus);

    if (this.pendingExpectedCarets.length > 0) {
      const match = this.pendingExpectedCarets.indexOf(absCaret);
      if (match >= 0) {
        this.pendingExpectedCarets = this.pendingExpectedCarets.slice(
          match + 1,
        );
        if (this.pendingExpectedCarets.length === 0) {
          this.available = true;
          this.absCaret = absCaret;
          this.charBefore = charBefore;
          this.charAfter = charAfter;
        } else {
          this.available = false;
          this.absCaret = absCaret;
        }
        return { disarm: false };
      }
      this.pendingExpectedCarets = [];
      this.available = true;
      this.absCaret = absCaret;
      this.charBefore = charBefore;
      this.charAfter = charAfter;
      return { disarm: true };
    }

    if (this.isComposing) {
      const matchesComposition =
        this.preCompAbsCaret !== null &&
        (absCaret === this.preCompAbsCaret ||
          absCaret === this.preCompAbsCaret + this.preeditUtf16Caret ||
          absCaret === this.preCompAbsCaret + this.preeditUtf16Len);
      if (matchesComposition) {
        return { disarm: false };
      }
      this.available = true;
      this.absCaret = absCaret;
      this.charBefore = charBefore;
      this.charAfter = charAfter;
      return { disarm: true };
    }

    if (this.absCaret === null) {
      this.available = true;
      this.absCaret = absCaret;
      this.charBefore = charBefore;
      this.charAfter = charAfter;
      return { disarm: false };
    }

    if (
      absCaret === this.absCaret &&
      charBefore === this.charBefore &&
      charAfter === this.charAfter
    ) {
      return { disarm: false };
    }

    this.available = true;
    this.absCaret = absCaret;
    this.charBefore = charBefore;
    this.charAfter = charAfter;
    return { disarm: true };
  }

  /**
   * Returns the cursor snapshot to pass into `Session.setHostCursor`.
   * @returns {{ available: boolean, charBefore: string, charAfter: string, canDeleteSurrounding: boolean }}
   */
  hostCursor() {
    return {
      available: this.available,
      charBefore: this.charBefore,
      charAfter: this.charAfter,
      canDeleteSurrounding: this.hasSurrounding,
    };
  }
}
