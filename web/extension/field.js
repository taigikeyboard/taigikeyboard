// A website's text field as the engine sees it: which focused elements the
// extension types into, and the page's `Surface` (`surface.js`) over each kind.
// Every write is `execCommand`, the one call that keeps a field's own undo
// history and fires the `input` an editor hears. In a `contenteditable` host
// the `beforeinput` that typing fires first is dispatched by hand: Chromium's
// `execCommand` fires none (`EditableWrites.#edit`).

import {
  clusterBefore,
  SELECTION_CURSOR,
  Surface,
  scalarAfter,
  takeClusterBefore,
  UNAVAILABLE_CURSOR,
} from "./surface.js";

/** @typedef {import("../types/shared.d.ts").CaretPoint} CaretPoint */
/** @typedef {import("../types/shared.d.ts").HostCursor} HostCursor */
/** @typedef {import("../types/shared.d.ts").SurfaceEditor} SurfaceEditor */
/**
 * @typedef {{
 *   left: number,
 *   top: number,
 *   right: number,
 *   bottom: number,
 *   width: number,
 *   height: number,
 * }} BoxRect
 */
/**
 * @typedef {(
 *   | { kind: "input", element: HTMLInputElement | HTMLTextAreaElement, anchor: Element, fontElement: Element }
 *   | { kind: "codemirror5", element: HTMLTextAreaElement, anchor: Element, fontElement: Element }
 *   | { kind: "editable", element: HTMLElement, anchor: Element, fontElement: Element }
 *   | { kind: "unsupported", element: Element, anchor: Element | null }
 * )} ClassifiedField
 */

/** `<input>` types that take plain text. */
const TEXT_TYPES = new Set(["text", "search"]);
/**
 * Types that take typing the extension leaves alone. A password is never
 * read; the others refuse the text an input method writes, or have no caret
 * to ask for.
 */
const OTHER_TYPING_TYPES = new Set([
  "password",
  "email",
  "number",
  "tel",
  "url",
]);

/**
 * The element holding the keyboard, through open shadow roots.
 * @returns {Element | null}
 */
export function focusedElement() {
  let element = document.activeElement;
  while (element?.shadowRoot?.activeElement) {
    element = element.shadowRoot.activeElement;
  }
  return element;
}

/**
 * Checks whether a CSS color string resolves to full transparency.
 * @param {string} color
 * @returns {boolean}
 */
function isTransparent(color) {
  return (
    color === "transparent" ||
    /^rgba\([^)]*,\s*0(?:\.0+)?\)$/.test(color) ||
    /\/\s*0(?:\.0+)?\)$/.test(color)
  );
}

/**
 * Reports whether an ancestor's style establishes a containing block for `position`.
 * @param {CSSStyleDeclaration} style
 * @param {string} position
 * @returns {boolean}
 */
function createsContainingBlock(style, position) {
  if (position !== "fixed" && position !== "absolute") {
    return true;
  }
  if (position === "absolute" && style.position !== "static") {
    return true;
  }
  return (
    style.transform !== "none" ||
    style.perspective !== "none" ||
    style.filter !== "none" ||
    /layout|paint|strict|content/.test(style.contain)
  );
}

/**
 * Returns the DOM parent element, crossing open shadow-root host boundaries.
 * @param {Element} element
 * @returns {Element | null}
 */
function parentOf(element) {
  if (element.parentElement) {
    return element.parentElement;
  }
  const root = element.getRootNode();
  return root instanceof ShadowRoot ? root.host : null;
}

/**
 * The part of `element` that is visible on screen, clipped by its scrolling
 * and overflow containers; `null` when it is zero-size, clipped away,
 * transparent or outside the viewport.
 * @param {Element | null | undefined} element
 * @returns {BoxRect | null}
 */
export function visibleBox(element) {
  if (!(element instanceof Element) || !element.isConnected) {
    return null;
  }
  const style = getComputedStyle(element);
  if (
    style.visibility !== "visible" ||
    Number.parseFloat(style.opacity) <= 0 ||
    style.clip === "rect(0px, 0px, 0px, 0px)" ||
    /^inset\((?:50|[5-9]\d|\d{3,})%/.test(style.clipPath) ||
    /^circle\(0(?:px|%)?[\s)]/.test(style.clipPath)
  ) {
    return null;
  }
  if (
    (element instanceof HTMLInputElement ||
      element instanceof HTMLTextAreaElement) &&
    isTransparent(style.color) &&
    isTransparent(style.caretColor)
  ) {
    return null;
  }
  const rect = element.getBoundingClientRect();
  let { left, top, right, bottom } = rect;
  if (right - left <= 1 || bottom - top <= 1) {
    return null;
  }
  let position = style.position;
  for (let parent = parentOf(element); parent; parent = parentOf(parent)) {
    const parentStyle = getComputedStyle(parent);
    if (Number.parseFloat(parentStyle.opacity) <= 0) {
      return null;
    }
    if (
      parent !== document.body &&
      parent !== document.documentElement &&
      parentStyle.display !== "contents" &&
      createsContainingBlock(parentStyle, position)
    ) {
      if (parentStyle.overflowX !== "visible") {
        const clip = parent.getBoundingClientRect();
        left = Math.max(left, clip.left);
        right = Math.min(right, clip.right);
      }
      if (parentStyle.overflowY !== "visible") {
        const clip = parent.getBoundingClientRect();
        top = Math.max(top, clip.top);
        bottom = Math.min(bottom, clip.bottom);
      }
      if (right - left <= 1 || bottom - top <= 1) {
        return null;
      }
      position = parentStyle.position;
    }
  }
  const vw = document.documentElement.clientWidth;
  const vh = document.documentElement.clientHeight;
  if (
    vw > 0 &&
    vh > 0 &&
    (right <= 0 || bottom <= 0 || left >= vw || top >= vh)
  ) {
    return null;
  }
  return {
    left,
    top,
    right,
    bottom,
    width: right - left,
    height: bottom - top,
  };
}

/**
 * The visible element a chip can sit beside for `element`, walking out to a
 * surrounding editor when `element` itself is hidden; `null` when only the
 * viewport is left.
 * @param {Element} element
 * @returns {Element | null}
 */
export function chipAnchor(element) {
  /** @type {Element | null} */
  let current = element;
  while (
    current &&
    current !== document.body &&
    current !== document.documentElement
  ) {
    if (visibleBox(current)) {
      return current;
    }
    current = parentOf(current);
  }
  return null;
}

/**
 * Builds an unsupported-field descriptor anchored to the nearest visible wrapper.
 * @param {Element} element
 * @returns {Extract<ClassifiedField, { kind: "unsupported" }>}
 */
function unsupported(element) {
  return { kind: "unsupported", element, anchor: chipAnchor(element) };
}

/**
 * Checks whether ARIA attributes mark an element as read-only or disabled.
 * @param {Element} element
 * @returns {boolean}
 */
function isAriaReadOnly(element) {
  return (
    element.getAttribute("aria-readonly") === "true" ||
    element.getAttribute("aria-disabled") === "true"
  );
}

/**
 * CodeMirror 5's `TextareaInput` parks its `<textarea>` inside a zero-height
 * wrapper directly under `.CodeMirror`; a visible `<textarea>` in a line
 * widget stays an ordinary `"input"`.
 * @param {HTMLTextAreaElement} textarea
 * @returns {Element | null}
 */
function codeMirror5Of(textarea) {
  const root = textarea.parentElement?.parentElement;
  if (
    !root?.classList.contains("CodeMirror") ||
    visibleBox(textarea) !== null ||
    !visibleBox(root)
  ) {
    return null;
  }
  return root;
}

/**
 * What `element`, the focused one, is to the extension:
 * `{ kind, element, anchor, fontElement }`, or `null` for one that takes no
 * text. `kind`: `"input"`, `"codemirror5"`, `"editable"` (`element` is the
 * editing host) or `"unsupported"`, whose keys stay the page's.
 * @param {Element | null} element
 * @returns {ClassifiedField | null}
 */
export function classify(element) {
  if (!element) {
    return null;
  }
  // A frame's keys never reach this document.
  if (element instanceof HTMLIFrameElement) {
    return unsupported(element);
  }
  // `EditContext` bypasses DOM text mutations and `execCommand` (Monaco in
  // Chromium, canvas editors).
  if (element instanceof HTMLElement && element.editContext) {
    return isAriaReadOnly(element) ? null : unsupported(element);
  }
  // Google Sheets keeps focus on a singleton cell / formula editor driven by
  // Closure key handlers (`contenteditable="false"` while navigating cells).
  const sheetsEditor = element.closest?.(
    "#waffle-rich-text-editor, [docs-unhandledkeys]",
  );
  if (sheetsEditor) {
    return isAriaReadOnly(sheetsEditor) ? null : unsupported(sheetsEditor);
  }
  if (element instanceof HTMLTextAreaElement) {
    if (element.readOnly || element.disabled) {
      return null;
    }
    const cm5 = codeMirror5Of(element);
    if (cm5) {
      return {
        kind: "codemirror5",
        element,
        anchor: cm5,
        fontElement: cm5.querySelector(".CodeMirror-code") ?? cm5,
      };
    }
    return visibleBox(element)
      ? { kind: "input", element, anchor: element, fontElement: element }
      : unsupported(element);
  }
  if (element instanceof HTMLInputElement) {
    if (element.readOnly || element.disabled) {
      return null;
    }
    if (TEXT_TYPES.has(element.type)) {
      return visibleBox(element)
        ? { kind: "input", element, anchor: element, fontElement: element }
        : unsupported(element);
    }
    return OTHER_TYPING_TYPES.has(element.type) ? unsupported(element) : null;
  }
  if (element instanceof HTMLElement && element.isContentEditable) {
    let host = element;
    while (host.parentElement?.isContentEditable) {
      host = host.parentElement;
    }
    // `getSelection` does not see into a shadow tree, and an off-screen or
    // zero-size `contenteditable` draws its text elsewhere.
    if (host.getRootNode() !== document || !visibleBox(host)) {
      return unsupported(host);
    }
    const anchor = host.closest(".cm-editor, .CodeMirror") ?? host;
    return { kind: "editable", element: host, anchor, fontElement: host };
  }
  return null;
}

/**
 * How many UTF-16 units the last `count` Unicode scalars of `text` take.
 * @param {string} text
 * @param {number} count
 * @returns {number}
 */
function unitsOfLastScalars(text, count) {
  // A scalar is at most two units.
  const tail = Array.from(text.slice(-2 * count)).slice(-count);
  return tail.join("").length;
}

/**
 * The writes on an `<input>` or a `<textarea>`, as `Surface` calls them.
 * @implements {SurfaceEditor}
 */
class InputWrites {
  /** @type {HTMLInputElement | HTMLTextAreaElement} */
  #element;
  /**
   * `deleteBefore` selected what it deletes: the commit that follows replaces
   * it, so one reply is one undo step.
   */
  #isDeletePending = false;

  /** @param {HTMLInputElement | HTMLTextAreaElement} element */
  constructor(element) {
    this.#element = element;
  }

  /**
   * Executes batched writes and commits any pending deletion.
   * @param {() => void} writes
   * @returns {string | null}
   */
  batch(writes) {
    writes();
    if (this.#isDeletePending) {
      this.#isDeletePending = false;
      document.execCommand("delete");
    }
    return null;
  }

  /**
   * Inserts `text` at the current selection using `execCommand`.
   * @param {string} text
   * @returns {boolean}
   */
  insertText(text) {
    const element = this.#element;
    this.#isDeletePending = false;
    if (focusedElement() !== element) {
      return false;
    }
    const before = element.value;
    const start = element.selectionStart ?? 0;
    const end = element.selectionEnd ?? start;
    const selected = before.slice(start, end);
    const isDone = document.execCommand("insertText", false, text);
    return isDone && (element.value !== before || selected === text);
  }

  /**
   * Selects `count` Unicode scalars preceding the caret for pending deletion.
   * @param {number} count
   * @returns {void}
   */
  deleteBefore(count) {
    const element = this.#element;
    const caret = element.selectionStart ?? 0;
    const end = element.selectionEnd ?? caret;
    const units = unitsOfLastScalars(element.value.slice(0, caret), count);
    element.setSelectionRange(caret - units, end);
    this.#isDeletePending = true;
  }

  /**
   * Reads the base+combining cluster before and single scalar after a
   * collapsed caret in this input or textarea.
   * @returns {HostCursor}
   */
  cursorContext() {
    const element = this.#element;
    const { selectionStart, selectionEnd, value } = element;
    if (
      focusedElement() !== element ||
      selectionStart === null ||
      selectionEnd === null
    ) {
      return UNAVAILABLE_CURSOR;
    }
    if (selectionStart !== selectionEnd) {
      return SELECTION_CURSOR;
    }
    return {
      available: true,
      charBefore: clusterBefore(value, selectionStart),
      charAfter: scalarAfter(value, selectionStart),
    };
  }

  /**
   * Never the same twice: `Surface` then compares snapshots.
   * @returns {object}
   */
  state() {
    return {};
  }

  /** @returns {string} */
  snapshot() {
    const { selectionStart, selectionEnd, value } = this.#element;
    return `${selectionStart},${selectionEnd}\n${value}`;
  }
}

/**
 * The text node that ends where `(container, offset)` points, and its length;
 * `null` at the host's start.
 * @param {TreeWalker} walker
 * @param {Node} container
 * @param {number} offset
 * @returns {[Text, number] | null}
 */
function textBefore(walker, container, offset) {
  if (container instanceof Text) {
    return [container, offset];
  }
  const next = container.childNodes[offset];
  walker.currentNode = next ?? container;
  const node = /** @type {Text | null} */ (
    next ? walker.previousNode() : (walker.lastChild() ?? walker.previousNode())
  );
  return node ? [node, node.length] : null;
}

/**
 * The enclosing `[data-slate-zero-width]` sentinel inside `host`, if any.
 * @param {Node} node
 * @param {HTMLElement} host
 * @returns {Element | null}
 */
function slateZeroWidthAncestor(node, host) {
  const zeroWidth = (
    node instanceof Element ? node : node.parentElement
  )?.closest("[data-slate-zero-width]");
  return zeroWidth !== null &&
    zeroWidth !== undefined &&
    host.contains(zeroWidth)
    ? zeroWidth
    : null;
}

/**
 * The range covering `count` Unicode scalars before `(container, offset)` in
 * `host`'s text, skipping `[data-slate-zero-width]` sentinels so Slate deletes
 * real document text rather than `\uFEFF`.
 * @param {HTMLElement} host
 * @param {Node} container
 * @param {number} offset
 * @param {number} count
 * @returns {{ start: [Text, number], end: [Node, number] | null } | null}
 */
function rangeBefore(host, container, offset, count) {
  const walker = document.createTreeWalker(host, NodeFilter.SHOW_TEXT);
  const startSentinel = slateZeroWidthAncestor(container, host);
  let skippedSentinel = startSentinel !== null;
  /** @type {[Node, number] | null} */
  let alignedEnd = null;
  /** @type {[Text, number] | null} */
  let found;
  if (startSentinel !== null) {
    walker.currentNode = startSentinel;
    const previous = /** @type {Text | null} */ (walker.previousNode());
    found = previous ? [previous, previous.length] : null;
  } else {
    found = textBefore(walker, container, offset);
  }
  /** @type {[Text, number] | null} */
  let point = null;
  let left = count;
  while (found && left > 0) {
    const [node, end] = found;
    if (slateZeroWidthAncestor(node, host) !== null) {
      skippedSentinel = true;
    } else if (end > 0) {
      if (point === null && skippedSentinel) {
        alignedEnd = [node, end];
      }
      const scalars = Array.from(node.data.slice(0, end));
      const taken = Math.min(left, scalars.length);
      const units = scalars.slice(scalars.length - taken).join("").length;
      point = [node, end - units];
      left -= taken;
    }
    walker.currentNode = node;
    const previous = /** @type {Text | null} */ (walker.previousNode());
    found = previous ? [previous, previous.length] : null;
  }
  return point ? { start: point, end: alignedEnd } : null;
}

const INLINE_DISPLAYS = new Set([
  "inline",
  "inline-block",
  "contents",
  "ruby",
  "ruby-text",
]);

/**
 * Whether `node` establishes a block boundary inside `host`.
 * @param {Node} node
 * @param {HTMLElement} host
 * @returns {boolean}
 */
function isBlockElement(node, host) {
  if (node === host) {
    return true;
  }
  return (
    node instanceof HTMLElement &&
    !INLINE_DISPLAYS.has(getComputedStyle(node).display)
  );
}

/**
 * Nearest enclosing block element within `host` containing `node`.
 * @param {Node} node
 * @param {HTMLElement} host
 * @returns {HTMLElement}
 */
function enclosingBlock(node, host) {
  let current = node instanceof Element ? node : node.parentElement;
  while (current && current !== host && !isBlockElement(current, host)) {
    current = current.parentElement;
  }
  return current instanceof HTMLElement ? current : host;
}

/**
 * Whether `node` is a Slate sentinel wrapper (`\uFEFF` / empty-line `<br>`).
 * @param {Node} node
 * @returns {boolean}
 */
function isSlateZeroWidth(node) {
  return node instanceof Element && node.hasAttribute("data-slate-zero-width");
}

const REPLACED_TAGS = new Set([
  "IMG",
  "SVG",
  "INPUT",
  "TEXTAREA",
  "SELECT",
  "BUTTON",
  "VIDEO",
  "AUDIO",
  "CANVAS",
  "IFRAME",
  "OBJECT",
  "EMBED",
  "HR",
  "MATH",
]);

/**
 * Next text node or `<br>` strictly inside `block`, moving `"prev"` or
 * `"next"` through inline siblings without crossing block boundaries or
 * entering Slate zero-width sentinels, non-editable inline islands, or
 * replaced elements (`<img>`, `<svg>`, `<input>`, etc.).
 * @param {HTMLElement} block
 * @param {Node | null} start
 * @param {Node | null} parent
 * @param {"prev" | "next"} dir
 * @returns {Text | HTMLBRElement | null}
 */
function adjacentLeafInBlock(block, start, parent, dir) {
  const stepSibling = (/** @type {Node} */ node) =>
    dir === "prev" ? node.previousSibling : node.nextSibling;
  const stepEdge = (/** @type {Node} */ node) =>
    dir === "prev" ? node.lastChild : node.firstChild;
  /** @type {Node | null} */
  let current = start;
  /** @type {Node | null} */
  let holder = parent;
  while (true) {
    while (current === null) {
      if (holder === null || holder === block) {
        return null;
      }
      current = stepSibling(holder);
      holder = holder.parentNode;
    }
    if (isSlateZeroWidth(current)) {
      current = stepSibling(current);
      continue;
    }
    if (current instanceof HTMLBRElement) {
      return current;
    }
    if (current instanceof Text) {
      return current;
    }
    if (
      current instanceof SVGElement ||
      (current instanceof Element &&
        REPLACED_TAGS.has(current.tagName.toUpperCase()))
    ) {
      return null;
    }
    if (current instanceof HTMLElement && current.contentEditable === "false") {
      return null;
    }
    if (current instanceof HTMLElement && !isBlockElement(current, block)) {
      const edge = stepEdge(current);
      if (edge !== null) {
        holder = current;
        current = edge;
        continue;
      }
    }
    if (current instanceof HTMLElement && isBlockElement(current, block)) {
      return null;
    }
    current = stepSibling(current);
  }
}

/**
 * Reads the base+combining cluster before and single scalar after a collapsed
 * caret inside `host`, bounded to its enclosing block.
 * @param {HTMLElement} host
 * @param {Range} range
 * @returns {HostCursor}
 */
function editableCursorContext(host, range) {
  const { startContainer: container, startOffset: offset } = range;
  const block = enclosingBlock(container, host);
  const zeroWidth = (
    container instanceof Element ? container : container.parentElement
  )?.closest("[data-slate-zero-width]");
  const inZeroWidth =
    zeroWidth !== null && zeroWidth !== undefined && block.contains(zeroWidth);

  let charBefore = "";
  /** @type {Text | HTMLBRElement | null} */
  let beforeNode = inZeroWidth
    ? adjacentLeafInBlock(
        block,
        zeroWidth.previousSibling,
        zeroWidth.parentNode,
        "prev",
      )
    : container instanceof Text
      ? container
      : adjacentLeafInBlock(
          block,
          container.childNodes[offset - 1] ?? null,
          container,
          "prev",
        );
  let beforeOffset =
    !inZeroWidth && container instanceof Text && beforeNode === container
      ? offset
      : beforeNode instanceof Text
        ? beforeNode.length
        : 0;
  while (beforeNode !== null) {
    if (beforeNode instanceof HTMLBRElement) {
      if (charBefore === "") {
        charBefore = "\n";
      }
      break;
    }
    const step = takeClusterBefore(beforeNode.data, beforeOffset, charBefore);
    charBefore = step.text;
    if (step.done) {
      break;
    }
    beforeNode = adjacentLeafInBlock(
      block,
      beforeNode.previousSibling,
      beforeNode.parentNode,
      "prev",
    );
    beforeOffset = beforeNode instanceof Text ? beforeNode.length : 0;
  }

  let charAfter = "";
  /** @type {Text | HTMLBRElement | null} */
  let afterNode = inZeroWidth
    ? adjacentLeafInBlock(
        block,
        zeroWidth.nextSibling,
        zeroWidth.parentNode,
        "next",
      )
    : container instanceof Text
      ? container
      : adjacentLeafInBlock(
          block,
          container.childNodes[offset] ?? null,
          container,
          "next",
        );
  let afterOffset =
    !inZeroWidth && container instanceof Text && afterNode === container
      ? offset
      : 0;
  while (afterNode !== null) {
    if (afterNode instanceof HTMLBRElement) {
      charAfter = "\n";
      break;
    }
    const next = scalarAfter(afterNode.data, afterOffset);
    if (next !== "") {
      charAfter = next;
      break;
    }
    afterNode = adjacentLeafInBlock(
      block,
      afterNode.nextSibling,
      afterNode.parentNode,
      "next",
    );
    afterOffset = 0;
  }

  return { available: true, charBefore, charAfter };
}

/** Held to type `?` or start a chord: on its own, no key of the site's. */
const MODIFIER_KEYS = new Set([
  "Shift",
  "Control",
  "Alt",
  "AltGraph",
  "Meta",
  "CapsLock",
]);

/** The DOM changes that show an editor rendered a write. */
const RENDER_CHANGES = { childList: true, characterData: true, subtree: true };

/**
 * The writes on a `contenteditable` host, as `Surface` calls them.
 * @implements {SurfaceEditor}
 */
class EditableWrites {
  /** @type {HTMLElement} */
  #host;
  #isDeletePending = false;
  #didWrite = false;
  #isBatching = false;
  #wroteTrailingSpace = false;
  /**
   * The caret and its text as last seen, and the token that stands for them.
   * @type {[Node | null, number, Node | null, number, string | null | undefined]}
   */
  #seen = [null, 0, null, 0, undefined];
  /**
   * Set when our last write ended with ASCII `" "`. Under default
   * `white-space: normal`, browsers store that trailing space as U+00A0;
   * while the caret and text still match this tuple, `cursorContext` reports
   * that own NBSP back as `" "` while leaving every user/page NBSP strict.
   * @type {[Node | null, number, Node | null, number, string | null | undefined] | null}
   */
  #ownSpaceSeen = null;
  #token = 0;
  /** A listener cancelled a write of this batch: the DOM is the editor's. */
  #isEditorWrite = false;
  /**
   * Waits for the editor's own render of a cancelled write.
   * @type {MutationObserver | null}
   */
  #render = null;
  /**
   * What surrounds Slate's own caret after a write it has not rendered yet,
   * while the DOM still shows the text and the caret from before it. `null`
   * once the DOM is current. Slate alone: another editor that cancelled a
   * write and changed nothing has refused it, and a delete that trusts the
   * refused text would take a character of the user's.
   * @type {HostCursor | null}
   */
  #unrendered = null;
  /** The text of the batch's last write, `""` after a deletion. */
  #lastInserted = "";

  /** @param {HTMLElement} host */
  constructor(host) {
    this.#host = host;
  }

  /**
   * Executes batched edits and reconciles selection afterwards.
   * @param {() => void} writes
   * @returns {string | null}
   */
  batch(writes) {
    this.#isBatching = true;
    this.#didWrite = false;
    this.#isEditorWrite = false;
    this.#wroteTrailingSpace = false;
    this.#lastInserted = "";
    let isRendered = false;
    const charAfter = this.#charAfterSelection();
    const changes = new MutationObserver(() => {});
    changes.observe(this.#host, RENDER_CHANGES);
    try {
      writes();
      if (this.#isDeletePending) {
        this.#isDeletePending = false;
        this.#wroteTrailingSpace = false;
        this.#lastInserted = "";
        this.#didWrite =
          this.#edit("deleteContentBackward", "delete", null) || this.#didWrite;
      }
    } finally {
      this.#isBatching = false;
      isRendered = changes.takeRecords().length > 0;
      changes.disconnect();
    }
    // A reply that only redraws the panel leaves an earlier write's render
    // still to come.
    if (!this.#didWrite) {
      return null;
    }
    this.#stopAwaitingRender();
    const isRenderPending = this.#isEditorWrite && !isRendered;
    if (isRenderPending && this.#host.hasAttribute("data-slate-editor")) {
      const charBefore = clusterBefore(
        this.#lastInserted,
        this.#lastInserted.length,
      );
      this.#unrendered =
        charBefore === ""
          ? UNAVAILABLE_CURSOR
          : { available: true, charBefore, charAfter };
    }
    const after = this.#currentSeen();
    this.#seen = after;
    this.#ownSpaceSeen = this.#wroteTrailingSpace ? after : null;
    // The browser's own edit has landed by the next microtask, and so has
    // Lexical's reconciliation of one it cancelled.
    queueMicrotask(() => {
      const settled = this.#currentSeen();
      this.#seen = settled;
      if (this.#ownSpaceSeen !== null) {
        this.#ownSpaceSeen = settled;
      }
    });
    if (isRenderPending) {
      this.#awaitRender();
    }
    return null;
  }

  /**
   * An editor that cancelled the write may render it in a later task (Slate,
   * through React), replacing the caret's text node: until then, the caret
   * the microtask saw is the one before the write. The first change to the
   * host's DOM is that render, and the caret it lands on is this write's.
   * The site's next key or click ends the wait first:
   * `Surface.takeForeignChange` and `caretMoved` see whatever those do (undo,
   * a click) as foreign.
   * @returns {void}
   */
  #awaitRender() {
    const observer = new MutationObserver(() => {
      const settled = this.#currentSeen();
      this.#seen = settled;
      if (this.#ownSpaceSeen !== null) {
        this.#ownSpaceSeen = settled;
      }
      this.#stopAwaitingRender();
    });
    observer.observe(this.#host, RENDER_CHANGES);
    this.#render = observer;
    // After `content.js`'s listeners, which are the window's first.
    addEventListener("keydown", this.#onSiteInput, true);
    addEventListener("pointerdown", this.#onSiteInput, true);
  }

  /**
   * A key the engine took never gets here; a bare modifier and a click on the
   * candidates change nothing in the field.
   * @param {KeyboardEvent | PointerEvent} event
   * @returns {void}
   */
  #onSiteInput = (event) => {
    const isModifier =
      event instanceof KeyboardEvent && MODIFIER_KEYS.has(event.key);
    const isOnOverlay = event
      .composedPath()
      .some(
        (target) =>
          target instanceof Element && target.localName === "taigi-keyboard",
      );
    if (!isModifier && !isOnOverlay) {
      this.#stopAwaitingRender();
    }
  };

  #stopAwaitingRender = () => {
    this.#unrendered = null;
    if (this.#render === null) {
      return;
    }
    this.#render.disconnect();
    this.#render = null;
    removeEventListener("keydown", this.#onSiteInput, true);
    removeEventListener("pointerdown", this.#onSiteInput, true);
  };

  /**
   * The caret, when it is in this host.
   * @returns {Range | null}
   */
  #range() {
    const selection = getSelection();
    if (selection === null || selection.rangeCount === 0) {
      return null;
    }
    const range = selection.getRangeAt(0);
    return this.#host.contains(range.commonAncestorContainer) ? range : null;
  }

  /**
   * One edit of the selection, as typing makes it: a cancelable `beforeinput`
   * on the host, then the browser's own edit unless a listener cancelled it.
   * Chromium's `execCommand` fires `input` but no `beforeinput`, so an editor
   * that edits its model from `beforeinput` alone (Slate) would never hear
   * the write; a cancelled event is that editor's own write, and the DOM is
   * its to change.
   * @param {"insertText" | "deleteContentBackward"} inputType
   * @param {"insertText" | "delete"} command
   * @param {string | null} data
   * @returns {boolean}
   */
  #edit(inputType, command, data) {
    if (this.#range() === null) {
      return false;
    }
    return (
      this.#dispatch(inputType, data) ||
      document.execCommand(command, false, data ?? undefined)
    );
  }

  /**
   * Fires `beforeinput` over the selection. Answers whether a listener
   * cancelled it, which makes the edit the editor's own.
   * @param {"insertText" | "deleteContentBackward"} inputType
   * @param {string | null} data
   * @returns {boolean}
   */
  #dispatch(inputType, data) {
    const range = this.#range();
    if (range === null) {
      return false;
    }
    const event = new InputEvent("beforeinput", {
      inputType,
      data,
      bubbles: true,
      cancelable: true,
      composed: true,
      targetRanges: [new StaticRange(range)],
    });
    if (this.#host.dispatchEvent(event)) {
      return false;
    }
    this.#isEditorWrite = true;
    return true;
  }

  /**
   * Inserts `text` into the editable host if the selection lies within it.
   * @param {string} text
   * @returns {boolean}
   */
  insertText(text) {
    this.#isDeletePending = false;
    const isDone = this.#edit("insertText", "insertText", text);
    if (isDone) {
      this.#lastInserted = text;
      this.#wroteTrailingSpace = text.endsWith(" ");
    }
    this.#didWrite ||= isDone;
    return isDone;
  }

  /**
   * Selects `count` Unicode scalars preceding the caret for deletion.
   * @param {number} count
   * @returns {void}
   */
  deleteBefore(count) {
    this.#wroteTrailingSpace = false;
    const range = this.#range();
    if (range === null) {
      return;
    }
    if (this.#unrendered !== null) {
      this.#deleteUnrendered(count);
      return;
    }
    const found = rangeBefore(
      this.#host,
      range.startContainer,
      range.startOffset,
      count,
    );
    if (found === null) {
      return;
    }
    const [endContainer, endOffset] = found.end ?? [
      range.endContainer,
      range.endOffset,
    ];
    getSelection()?.setBaseAndExtent(...found.start, endContainer, endOffset);
    // `selectionchange` is otherwise queued as a task after `execCommand`:
    // editors that sync their model selection from it (CodeMirror 6's
    // `DOMObserver`, which otherwise mistakes a Mac `. ` swap for double-space
    // autocorrect) need to see the backward selection first.
    document.dispatchEvent(new Event("selectionchange"));
    this.#isDeletePending = true;
  }

  /**
   * The text to delete is in the editor's model alone, so there is nothing in
   * the DOM to select: a collapsed `deleteContentBackward`, as Backspace
   * fires, deletes one character before the editor's own caret. One it does
   * not cancel would have the browser delete from the outdated DOM.
   * @param {number} count
   * @returns {void}
   */
  #deleteUnrendered(count) {
    for (let deleted = 0; deleted < count; deleted += 1) {
      if (!this.#dispatch("deleteContentBackward", null)) {
        return;
      }
      this.#lastInserted = "";
      this.#didWrite = true;
    }
  }

  /**
   * The character after the caret, or after the selection a write replaces.
   * @returns {string}
   */
  #charAfterSelection() {
    if (this.#unrendered !== null) {
      return this.#unrendered.charAfter;
    }
    const range = this.#range()?.cloneRange();
    range?.collapse(false);
    return range ? editableCursorContext(this.#host, range).charAfter : "";
  }

  /**
   * Reads the base+combining cluster before and single scalar after a
   * collapsed caret within the enclosing block of this editable host.
   * @returns {HostCursor}
   */
  cursorContext() {
    const range = this.#range();
    if (range === null) {
      return UNAVAILABLE_CURSOR;
    }
    if (this.#unrendered !== null) {
      return this.#unrendered;
    }
    if (!range.collapsed) {
      return SELECTION_CURSOR;
    }
    const ctx = editableCursorContext(this.#host, range);
    if (
      ctx.available &&
      ctx.charBefore === "\u00a0" &&
      this.#ownSpaceSeen !== null &&
      this.#sameSeen(this.#ownSpaceSeen, this.#currentSeen())
    ) {
      return { available: true, charBefore: " ", charAfter: ctx.charAfter };
    }
    return ctx;
  }

  /**
   * @param {[Node | null, number, Node | null, number, string | null | undefined]} left
   * @param {[Node | null, number, Node | null, number, string | null | undefined]} right
   * @returns {boolean}
   */
  #sameSeen(left, right) {
    return left.every((part, index) => part === right[index]);
  }

  /** @returns {object} */
  state() {
    return {};
  }

  /** @returns {[Node | null, number, Node | null, number, string | null | undefined]} */
  #currentSeen() {
    const selection = getSelection();
    if (selection === null) {
      return [null, 0, null, 0, undefined];
    }
    const { anchorNode, anchorOffset, focusNode, focusOffset } = selection;
    return [
      anchorNode,
      anchorOffset,
      focusNode,
      focusOffset,
      anchorNode?.nodeValue,
    ];
  }

  /**
   * The caret's points and the text it stands in. A change elsewhere in the
   * document is no concern of the engine's, and reading a whole document on
   * every key would be.
   * @returns {number}
   */
  snapshot() {
    const seen = this.#currentSeen();
    if (!this.#sameSeen(seen, this.#seen)) {
      this.#seen = seen;
      if (!this.#isBatching) {
        this.#ownSpaceSeen = null;
      }
      this.#token += 1;
    }
    return this.#token;
  }
}

/** What a caret's place in an `<input>` or `<textarea>` depends on. */
const MIRRORED = [
  "boxSizing",
  "width",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "direction",
  "fontFamily",
  "fontSize",
  "fontStyle",
  "fontVariant",
  "fontWeight",
  "fontStretch",
  "letterSpacing",
  "lineHeight",
  "tabSize",
  "textAlign",
  "textIndent",
  "textTransform",
  "wordSpacing",
];

/**
 * A text input or a textarea. The selection API does not reach inside one,
 * so the caret is measured on a copy of its text laid out as it is.
 */
class InputSurface extends Surface {
  /** @type {HTMLInputElement | HTMLTextAreaElement} */
  #element;
  /** @type {HTMLElement} */
  #mirror;

  /**
   * `mirror`: an element of the overlay, out of sight but laid out.
   * @param {HTMLInputElement | HTMLTextAreaElement} element
   * @param {HTMLElement} box
   * @param {HTMLElement} mirror
   */
  constructor(element, box, mirror) {
    super(new InputWrites(element), box);
    this.#element = element;
    this.#mirror = mirror;
  }

  /**
   * Measures the caret coordinates in overlay coordinates via the mirror element.
   * @override
   * @param {boolean} [atStart]
   * @returns {CaretPoint}
   */
  caretPoint(atStart = false) {
    const element = this.#element;
    const mirror = this.#mirror;
    const style = getComputedStyle(element);
    const mirrorStyle = /** @type {Record<string, string>} */ (
      /** @type {unknown} */ (mirror.style)
    );
    const computedStyle = /** @type {Record<string, string>} */ (
      /** @type {unknown} */ (style)
    );
    const isLine = element instanceof HTMLInputElement;
    for (const property of MIRRORED) {
      mirrorStyle[property] = computedStyle[property];
    }
    mirror.style.borderStyle = "solid";
    mirror.style.whiteSpace = isLine ? "pre" : "pre-wrap";
    mirror.style.overflowWrap = isLine ? "normal" : "break-word";
    const at =
      (atStart ? element.selectionStart : element.selectionEnd) ??
      element.value.length;
    const mark = document.createElement("span");
    // A box even at the text's end.
    mark.textContent = element.value.slice(at) || ".";
    mirror.replaceChildren(element.value.slice(0, at), mark);
    const origin = mirror.getBoundingClientRect();
    const caret = mark.getClientRects()[0] ?? mark.getBoundingClientRect();
    mirror.replaceChildren();
    const field = element.getBoundingClientRect();
    const lineHeight = Number.parseFloat(style.lineHeight) || caret.height;
    const leading = (lineHeight - caret.height) / 2;
    // An input centres its one line; a textarea starts at its padding.
    const top = isLine
      ? field.top + (field.height - lineHeight) / 2
      : field.top + caret.top - origin.top - leading - element.scrollTop;
    const left = field.left + caret.left - origin.left - element.scrollLeft;
    // A caret scrolled out of the field stays at the field's edge.
    return {
      left: Math.max(field.left, Math.min(left, field.right)),
      top: Math.max(field.top, Math.min(top, field.bottom - lineHeight)),
      lineHeight,
    };
  }
}

class CodeMirror5Writes extends InputWrites {
  /** @type {Element} */
  #root;

  /**
   * @param {HTMLTextAreaElement} element
   * @param {Element} root
   */
  constructor(element, root) {
    super(element);
    this.#root = root;
  }

  /**
   * @override
   * @returns {HostCursor}
   */
  cursorContext() {
    if (this.#root.querySelector(".CodeMirror-selected")) {
      return SELECTION_CURSOR;
    }
    const ctx = super.cursorContext();
    // CM5 empties its hidden textarea across cursor moves and resets, so an
    // empty textarea means unknown context rather than BOF/EOF; it also
    // never reliably mirrors text after the cursor.
    if (!ctx.available || (ctx.charBefore === "" && ctx.charAfter === "")) {
      return UNAVAILABLE_CURSOR;
    }
    return { available: true, charBefore: ctx.charBefore, charAfter: "" };
  }

  /**
   * @override
   * @returns {string}
   */
  snapshot() {
    const cursor = /** @type {HTMLElement | null} */ (
      this.#root.querySelector(
        ".CodeMirror-cursors > .CodeMirror-cursor:not(.CodeMirror-secondarycursor)",
      )
    );
    return `${super.snapshot()}\n${cursor?.style.cssText ?? ""}`;
  }
}

/**
 * CodeMirror 5 (`inputStyle: "textarea"`): `TextareaInput` diffs the hidden
 * `<textarea>`'s value against its `prevInput` on `input`, while the visible
 * caret is `.CodeMirror-cursor` inside `.CodeMirror`.
 */
class CodeMirror5Surface extends Surface {
  /** @type {HTMLTextAreaElement} */
  #textarea;
  /** @type {Element} */
  #root;
  /** @type {HTMLElement} */
  #box;

  /**
   * @param {HTMLTextAreaElement} textarea
   * @param {Element} root
   * @param {HTMLElement} box
   */
  constructor(textarea, root, box) {
    super(new CodeMirror5Writes(textarea, root), box);
    this.#textarea = textarea;
    this.#root = root;
    this.#box = box;
  }

  /**
   * Reads the CodeMirror 5 visual cursor or selection box relative to the overlay.
   * @override
   * @param {boolean} [atStart]
   * @returns {CaretPoint}
   */
  caretPoint(atStart = false) {
    const root = this.#root;
    const code = root.querySelector(".CodeMirror-code") ?? root;
    const scroll = root.querySelector(".CodeMirror-scroll") ?? root;
    const cursor = root.querySelector(
      ".CodeMirror-cursors > .CodeMirror-cursor:not(.CodeMirror-secondarycursor)",
    );
    const selected = cursor
      ? []
      : root.querySelectorAll(".CodeMirror-selected");
    let x;
    let y;
    let height = 0;
    if (cursor) {
      const rect = cursor.getBoundingClientRect();
      x = rect.left;
      y = rect.top;
      height = rect.height;
    } else if (selected.length > 0) {
      const pick = atStart ? selected[0] : selected[selected.length - 1];
      const rect = pick.getBoundingClientRect();
      x = atStart ? rect.left : rect.right;
      y = rect.top;
      height = rect.height;
    } else {
      const rect = (
        this.#textarea.parentElement ?? this.#textarea
      ).getBoundingClientRect();
      x = rect.left;
      y = rect.top;
    }
    const lineHeight =
      Number.parseFloat(getComputedStyle(code).lineHeight) || height || 0;
    const leading = height > 0 ? (lineHeight - height) / 2 : 0;
    const box = this.#box.getBoundingClientRect();
    const field = visibleBox(scroll) ?? scroll.getBoundingClientRect();
    return {
      left: Math.max(field.left, Math.min(x, field.right)) - box.left,
      top:
        Math.max(field.top, Math.min(y - leading, field.bottom - lineHeight)) -
        box.top,
      lineHeight,
    };
  }
}

/**
 * The surface of what `classify` answered `"input"`, `"codemirror5"` or
 * `"editable"`. `box`: the overlay's box, which covers the viewport, so a
 * caret's point in it is its point on screen.
 * @param {Exclude<ClassifiedField, { kind: "unsupported" }>} classified
 * @param {HTMLElement} box
 * @param {HTMLElement} mirror
 * @returns {Surface}
 */
export function surfaceOf(classified, box, mirror) {
  if (classified.kind === "codemirror5") {
    return new CodeMirror5Surface(classified.element, classified.anchor, box);
  }
  return classified.kind === "input"
    ? new InputSurface(classified.element, box, mirror)
    : new Surface(new EditableWrites(classified.element), box);
}
