// The title is the user's to edit or delete, as ZenPen's header is. An edited
// title is kept in `localStorage`; it names a saved file (`save.js`). The engine
// composes in it as in the editor, through `TitleField`, a `Surface` editor
// over its plain text.

import {
  clusterBefore,
  SELECTION_CURSOR,
  scalarAfter,
  UNAVAILABLE_CURSOR,
} from "./surface.js";

/** @typedef {import("../types/shared.d.ts").HostCursor} HostCursor */
/** @typedef {import("../types/shared.d.ts").SurfaceEditor} SurfaceEditor */

const STORAGE_KEY = "taigi.title";

/**
 * @param {HTMLElement} title
 * @param {() => void} focusText
 * @returns {void}
 */
export function keepTitle(title, focusText) {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    // ZenPen's `loadState`: an empty title opens on the default one.
    if (stored) {
      title.textContent = stored;
    }
  } catch {
    // Blocked storage: the markup's title shows.
  }
  title.addEventListener("input", () => {
    try {
      localStorage.setItem(STORAGE_KEY, title.textContent);
    } catch {
      // Blocked storage: the edit lasts for this visit.
    }
  });
  // One line: Enter moves on to the text, unless the engine took it (a
  // composition's Enter commits it).
  title.addEventListener("keydown", (event) => {
    if (
      event.key === "Enter" &&
      !event.isComposing &&
      !event.defaultPrevented
    ) {
      event.preventDefault();
      focusText();
    }
  });
}

/**
 * The point `index` UTF-16 units into `root`'s text, in one of its text nodes;
 * `root`'s end past its text.
 *
 * @param {HTMLElement} root
 * @param {number} index
 * @returns {[Node, number]}
 */
function pointAt(root, index) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let rest = index;
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const size = /** @type {Text} */ (node).length;
    if (rest <= size) {
      return [node, rest];
    }
    rest -= size;
  }
  return [root, root.childNodes.length];
}

/**
 * The engine's writes into the title, as `Editor` takes them for the text:
 * the browser's own editing (`execCommand`), so its undo and the title's
 * `input` save see each one. Plain text, one line.
 *
 * @implements {SurfaceEditor}
 */
export class TitleField {
  /** @type {HTMLElement} */
  #root;
  /** @type {string[] | null} */
  #bufferedInserts = null;

  /** @param {HTMLElement} root */
  constructor(root) {
    this.#root = root;
  }

  /**
   * Coalesces consecutive `insertText` writes inside one batch into a single
   * `execCommand("insertText")` so undo reverts a commit and its trailing
   * auto-space in one step.
   *
   * @param {() => void} writes
   * @returns {string | null}
   */
  batch(writes) {
    if (this.#bufferedInserts !== null) {
      writes();
      return null;
    }
    this.#bufferedInserts = [];
    try {
      writes();
      return this.#flushInserts();
    } finally {
      this.#bufferedInserts = null;
    }
  }

  /** @returns {string | null} */
  #flushInserts() {
    if (this.#bufferedInserts === null || this.#bufferedInserts.length === 0) {
      return null;
    }
    const text = this.#bufferedInserts.join("");
    this.#bufferedInserts.length = 0;
    if (this.#selection() === null) {
      return text;
    }
    return document.execCommand("insertText", false, text.replace(/\n/g, " "))
      ? null
      : text;
  }

  /**
   * The caret's selection in the title, with the focus there; `null` when the
   * title has neither.
   *
   * @returns {Selection | null}
   */
  #selection() {
    const selection = window.getSelection();
    if (
      document.activeElement !== this.#root ||
      selection === null ||
      selection.rangeCount === 0 ||
      !this.#root.contains(selection.anchorNode)
    ) {
      return null;
    }
    return selection;
  }

  /**
   * The text before the caret, or the selection's start.
   *
   * @param {Selection} selection
   * @returns {string}
   */
  #before(selection) {
    const range = selection.getRangeAt(0).cloneRange();
    range.setStart(this.#root, 0);
    return range.toString();
  }

  /**
   * The text after the caret, or the selection's end.
   *
   * @param {Selection} selection
   * @returns {string}
   */
  #after(selection) {
    const range = selection.getRangeAt(0).cloneRange();
    range.setEnd(this.#root, this.#root.childNodes.length);
    return range.toString();
  }

  /**
   * Reads the base+combining cluster before and single scalar after a
   * collapsed caret in the title; `SELECTION_CURSOR` for a selection, or
   * `UNAVAILABLE_CURSOR` otherwise.
   *
   * @returns {HostCursor}
   */
  cursorContext() {
    const selection = this.#selection();
    if (selection === null) {
      return UNAVAILABLE_CURSOR;
    }
    if (!selection.isCollapsed) {
      return SELECTION_CURSOR;
    }
    const before = this.#before(selection);
    const after = this.#after(selection);
    return {
      available: true,
      charBefore: clusterBefore(before, before.length),
      charAfter: scalarAfter(after, 0),
    };
  }

  /**
   * Replaces the selection, or inserts at the caret; a line break goes as a
   * space. Answers whether the title took it.
   *
   * @param {string} text
   * @returns {boolean}
   */
  insertText(text) {
    if (this.#selection() === null) {
      return false;
    }
    if (this.#bufferedInserts !== null) {
      this.#bufferedInserts.push(text);
      return true;
    }
    return document.execCommand("insertText", false, text.replace(/\n/g, " "));
  }

  /**
   * Deletes `count` Unicode scalars before the caret: a combining tone mark
   * is one of its own, as `Editor.deleteBefore` counts.
   *
   * @param {number} count
   * @returns {void}
   */
  deleteBefore(count) {
    this.#flushInserts();
    const selection = this.#selection();
    if (count <= 0 || selection === null || !selection.isCollapsed) {
      return;
    }
    const before = this.#before(selection);
    const kept = Array.from(before).slice(0, -count).join("");
    const range = document.createRange();
    range.setStart(...pointAt(this.#root, kept.length));
    range.setEnd(...pointAt(this.#root, before.length));
    selection.removeAllRanges();
    selection.addRange(range);
    document.execCommand("delete");
  }

  /**
   * The snapshot itself: a string, so an unchanged one compares equal.
   *
   * @returns {string}
   */
  state() {
    return this.snapshot();
  }

  /**
   * The caret's place and the text.
   *
   * @returns {string}
   */
  snapshot() {
    const selection = this.#selection();
    const caret =
      selection === null
        ? ""
        : `${this.#before(selection).length},${selection.toString().length}`;
    return `${caret}\n${this.#root.textContent}`;
  }
}
