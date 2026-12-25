// The engine's view of a field it types into: the editor (`editor.js`) or the
// title (`header.js` `TitleField`); its writes, and where its caret is on
// screen. Every engine write goes through the field's editor, so its history and
// the page's storage see it.

/** @typedef {import("../types/shared.d.ts").CaretPoint} CaretPoint */
/** @typedef {import("../types/shared.d.ts").HostCursor} HostCursor */
/** @typedef {import("../types/shared.d.ts").SurfaceEditor} SurfaceEditor */

const COMBINING_MARK = /\p{M}/u;

/** @type {HostCursor} */
export const UNAVAILABLE_CURSOR = Object.freeze({
  available: false,
  hasSelection: false,
  charBefore: "",
  charAfter: "",
});

/** @type {HostCursor} */
export const SELECTION_CURSOR = Object.freeze({
  available: false,
  hasSelection: true,
  charBefore: "",
  charAfter: "",
});

/**
 * Walks backward from UTF-16 offset `end` in `text`, prepending scalars onto
 * `tail` until a non-combining base scalar is included or offset 0 is reached.
 *
 * @param {string} text
 * @param {number} end
 * @param {string} [tail]
 * @returns {{ text: string, done: boolean }}
 */
export function takeClusterBefore(text, end, tail = "") {
  let pos = Math.min(end, text.length);
  let acc = tail;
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
      return { text: acc, done: true };
    }
  }
  return { text: acc, done: false };
}

/**
 * The single base Unicode scalar plus any trailing combining marks immediately
 * before UTF-16 offset `end` in `text`, or `""` at offset 0. Preserves NBSP
 * (`\u00A0`) verbatim and handles UTF-16 surrogate pairs.
 *
 * @param {string} text
 * @param {number} end
 * @returns {string}
 */
export function clusterBefore(text, end) {
  return takeClusterBefore(text, end).text;
}

/**
 * The single Unicode scalar starting at UTF-16 offset `start` in `text`, or
 * `""` at or past the end. Preserves NBSP (`\u00A0`) verbatim and handles
 * UTF-16 surrogate pairs.
 *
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

export class Surface {
  /** @type {SurfaceEditor} */
  #editor;
  /** @type {HTMLElement} */
  #editorBox;
  /** @type {HTMLElement | null} */
  #fieldAbove;
  /**
   * The editor state of the page's last write, and its snapshot.
   * @type {unknown}
   */
  #knownState = null;
  /** @type {unknown} */
  #known = null;

  /**
   * `editorBox` is `#editor`, the coordinates the panel is placed in.
   * `fieldAbove` is a field outside it and above it (the title), where the
   * composition may sit too.
   * @param {SurfaceEditor} editor
   * @param {HTMLElement} editorBox
   * @param {HTMLElement | null} [fieldAbove]
   */
  constructor(editor, editorBox, fieldAbove = null) {
    this.#editor = editor;
    this.#editorBox = editorBox;
    this.#fieldAbove = fieldAbove;
    this.#remember();
  }

  /**
   * Everything one engine reply writes, as one undo step.
   * @param {() => void} writes
   * @returns {string | null}
   */
  batch(writes) {
    const failed = this.#editor.batch(writes);
    this.#remember();
    return failed;
  }

  /**
   * Replaces the selection, or inserts at the caret. Answers whether the
   * editor did.
   * @param {string} text
   * @returns {boolean}
   */
  insert(text) {
    const isDone = this.#editor.insertText(text);
    this.#remember();
    return isDone;
  }

  /**
   * Deletes `count` Unicode scalars before the caret.
   * @param {number} count
   * @returns {void}
   */
  deleteBefore(count) {
    this.#editor.deleteBefore(count);
    this.#remember();
  }

  /**
   * The host cursor snapshot immediately around a collapsed caret,
   * `SELECTION_CURSOR` for a selection, or `UNAVAILABLE_CURSOR` otherwise.
   * @returns {HostCursor}
   */
  cursorContext() {
    return this.#editor.cursorContext();
  }

  /**
   * Whether anything but this page moved the caret or changed the text since
   * its last write: arrows, the mouse, paste, undo. Asked at the next key, the
   * one moment it matters.
   * @returns {boolean}
   */
  takeForeignChange() {
    const known = this.#known;
    this.#remember();
    return known !== this.#known;
  }

  /**
   * The caret's top left and its line height in `#editor`'s coordinates; with
   * `atStart`, those of the selection's start.
   * @param {boolean} [atStart]
   * @returns {CaretPoint}
   */
  caretPoint(atStart = false) {
    const selection = window.getSelection();
    const box = this.#editorBox.getBoundingClientRect();
    const fallback = { left: 0, top: 0, lineHeight: 0 };
    if (selection === null || selection.rangeCount === 0) {
      return fallback;
    }
    const range = selection.getRangeAt(0).cloneRange();
    range.collapse(atStart || selection.isCollapsed);
    /** @type {{ left: number, top: number, width?: number, height: number }} */
    let rect = range.getClientRects()[0] ?? range.getBoundingClientRect();
    const container = range.startContainer;
    const element =
      container instanceof Element ? container : container.parentElement;
    if (!element) {
      return fallback;
    }
    const style = getComputedStyle(element);
    let lineHeight = Number.parseFloat(style.lineHeight) || rect.height || 0;
    // An empty line or a block's start: Chromium and WebKit answer no box. The
    // node beside the caret (a `<br>` on an empty line) has one.
    if (rect.width === 0 && rect.height === 0 && rect.top === 0) {
      rect = this.#besideCaret(range, element, lineHeight);
      // `line-height: normal` names no number: the box found is the line.
      lineHeight ||= rect.height;
    }
    // The glyph box sits inside the line, as the panel's `top` expects a line.
    const leading = (lineHeight - rect.height) / 2;
    const point = {
      left: rect.left - box.left,
      top: rect.top - box.top - leading,
      lineHeight,
    };
    if (this.#fieldAbove === null) {
      return point;
    }
    const fieldTop = this.#fieldAbove.getBoundingClientRect().top - box.top;
    return { ...point, minTop: Math.min(0, fieldTop) };
  }

  /**
   * The box of the node after the caret, or the right edge of the one before
   * it; the block's own top left when there is neither.
   * @param {Range} range
   * @param {Element} element
   * @param {number} lineHeight
   * @returns {{ left: number, top: number, height: number }}
   */
  #besideCaret(range, element, lineHeight) {
    const { startContainer: container, startOffset: offset } = range;
    // The character or node after the caret, then the one before it.
    for (const isAfter of [true, false]) {
      const probe = document.createRange();
      const at = isAfter ? offset : offset - 1;
      if (container instanceof Text) {
        if (at < 0 || at >= container.length) {
          continue;
        }
        probe.setStart(container, at);
        probe.setEnd(container, at + 1);
      } else {
        const node = container.childNodes[at];
        if (node === undefined) {
          continue;
        }
        probe.selectNode(node);
      }
      const box = probe.getClientRects()[0];
      if (box !== undefined && box.height > 0) {
        return {
          left: isAfter ? box.left : box.right,
          top: box.top,
          height: box.height,
        };
      }
    }
    const block = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    return {
      left: block.left + Number.parseFloat(style.paddingLeft),
      top: block.top + Number.parseFloat(style.paddingTop),
      height: lineHeight,
    };
  }

  /**
   * An unchanged state object means nothing happened, at no cost; inside a
   * batch the committed state has not changed yet. Otherwise the snapshot, as
   * Lexical may make a new state for a selection it only normalizes.
   * @returns {void}
   */
  #remember() {
    const state = this.#editor.state();
    if (state !== this.#knownState) {
      this.#knownState = state;
      this.#known = this.#editor.snapshot();
    }
  }
}
