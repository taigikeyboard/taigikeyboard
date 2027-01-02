// The on-screen TPS key panel: the rows the core builds from the layout table, so
// it cannot drift from what the keys type (`keys/tps_keyboard_rows.rs`). Each cap
// is a button out of the tab order: whoever can reach it by Tab has the key itself.

/** @typedef {import("../types/shared.d.ts").WireTpsRow} WireTpsRow */
/** @typedef {"left" | "right"} ShiftSide */
/**
 * @typedef {{
 *   cap: HTMLButtonElement | null,
 *   held: boolean,
 *   downAt: number,
 *   timer: ReturnType<typeof setTimeout> | undefined,
 * }} ShiftCapState
 */

/** How long a typed key lights its cap (desktop TPS roadmap § Flash). */
const FLASH_MS = 150;

/**
 * Maps a `KeyboardEvent.code` to `"left"`, `"right"`, or `null`.
 *
 * @param {string} code
 * @returns {ShiftSide | null}
 */
function shiftSideOf(code) {
  if (code === "ShiftLeft") {
    return "left";
  }
  if (code === "ShiftRight") {
    return "right";
  }
  return null;
}

/**
 * @param {string} text
 * @returns {HTMLSpanElement}
 */
function cell(text) {
  const span = document.createElement("span");
  span.textContent = text;
  return span;
}

export class TpsKeyboard {
  /** @type {HTMLElement} */
  #root;
  /** @type {HTMLButtonElement[][]} */
  #caps = [];
  /** @type {Element | null} */
  #lit = null;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  #timer;
  /** @type {Record<ShiftSide, ShiftCapState>} */
  #shifts = {
    left: { cap: null, held: false, downAt: 0, timer: undefined },
    right: { cap: null, held: false, downAt: 0, timer: undefined },
  };

  /**
   * `onPress(glyph)`: a glyph cap was clicked. A click is the release over the
   * cap the press began on, as on both desktop panels.
   * `onShift()`: either `⇧` cap was clicked.
   *
   * @param {HTMLElement} root
   * @param {(glyph: string) => void} onPress
   * @param {() => void} onShift
   */
  constructor(root, onPress, onShift) {
    this.#root = root;
    // Focus stays in the editor, which a commit needs.
    root.addEventListener("mousedown", (event) => event.preventDefault());
    root.addEventListener("click", (event) => {
      const target = /** @type {Element | null} */ (event.target);
      const cap = /** @type {HTMLButtonElement | null} */ (
        target?.closest("button") ?? null
      );
      if (!cap) {
        return;
      }
      const { shift } = cap.dataset;
      if (shift === "left" || shift === "right") {
        this.#flashShift(shift);
        onShift();
        return;
      }
      const { glyph = "", shiftGlyph } = cap.dataset;
      const { top, height } = cap.getBoundingClientRect();
      // `detail` 0: a screen reader's activation, which has no position.
      const isTopHalf = event.detail !== 0 && event.clientY < top + height / 2;
      const isShiftLayer = event.shiftKey || isTopHalf;
      onPress(isShiftLayer && shiftGlyph ? shiftGlyph : glyph);
    });
    window.addEventListener(
      "keydown",
      (event) => {
        const side = shiftSideOf(event.code);
        if (!side) {
          return;
        }
        const state = this.#shifts[side];
        if (!state.held) {
          state.held = true;
          state.downAt = performance.now();
        }
        clearTimeout(state.timer);
        state.timer = undefined;
        state.cap?.toggleAttribute("data-lit", true);
      },
      { capture: true },
    );
    window.addEventListener(
      "keyup",
      (event) => {
        const side = shiftSideOf(event.code);
        if (!side) {
          return;
        }
        const state = this.#shifts[side];
        const elapsed = performance.now() - state.downAt;
        const remaining = state.held ? Math.max(0, FLASH_MS - elapsed) : 0;
        state.held = false;
        clearTimeout(state.timer);
        if (remaining > 0) {
          state.timer = setTimeout(() => {
            state.timer = undefined;
            if (!state.held) {
              state.cap?.removeAttribute("data-lit");
            }
          }, remaining);
        } else {
          state.timer = undefined;
          state.cap?.removeAttribute("data-lit");
        }
      },
      { capture: true },
    );
    window.addEventListener("blur", () => {
      for (const side of /** @type {const} */ (["left", "right"])) {
        const state = this.#shifts[side];
        state.held = false;
        clearTimeout(state.timer);
        state.timer = undefined;
        state.cap?.removeAttribute("data-lit");
      }
    });
  }

  /**
   * Flashes a Shift cap briefly when clicked while not physically held.
   *
   * @param {ShiftSide} side
   * @returns {void}
   */
  #flashShift(side) {
    const state = this.#shifts[side];
    if (state.held) {
      return;
    }
    clearTimeout(state.timer);
    state.cap?.toggleAttribute("data-lit", true);
    state.timer = setTimeout(() => {
      state.timer = undefined;
      if (!state.held) {
        state.cap?.removeAttribute("data-lit");
      }
    }, FLASH_MS);
  }

  /**
   * Builds a `⇧` Shift cap button and binds it to `this.#shifts[side]`.
   *
   * @param {ShiftSide} side
   * @returns {HTMLButtonElement}
   */
  #shiftCap(side) {
    const cap = document.createElement("button");
    cap.type = "button";
    cap.className = "tps-cap tps-cap-shift";
    cap.tabIndex = -1;
    cap.dataset.shift = side;
    cap.toggleAttribute("data-lit", this.#shifts[side].held);
    cap.append(cell(""), cell(""), cell("⇧"));
    this.#shifts[side].cap = cap;
    return cap;
  }

  /**
   * @param {Node | null} node
   * @returns {boolean}
   */
  contains(node) {
    return this.#root.contains(node);
  }

  /**
   * @param {WireTpsRow[]} rows
   * @returns {void}
   */
  draw(rows) {
    this.#caps = [];
    this.#shifts.left.cap = null;
    this.#shifts.right.cap = null;
    this.#root.replaceChildren(
      ...rows.map(({ indent, caps }, rowIndex) => {
        const isBottomRow = rowIndex === rows.length - 1;
        const row = document.createElement("div");
        row.className = "tps-row";
        // Left Shift (1.25u) takes the bottom row's ANSI stagger before Z.
        row.style.setProperty("--indent", String(isBottomRow ? 0 : indent));
        const glyphCaps = caps.map(({ label, glyph, shiftGlyph }) => {
          const cap = document.createElement("button");
          cap.type = "button";
          cap.className = "tps-cap";
          cap.tabIndex = -1;
          cap.dataset.glyph = glyph;
          if (shiftGlyph) {
            cap.dataset.shiftGlyph = shiftGlyph;
          }
          const shiftCell = cell(shiftGlyph ?? "");
          if (shiftGlyph === "\u02c7" || shiftGlyph === "\u02c6") {
            shiftCell.className = "tps-cap-shift-mark";
          }
          cap.append(cell(label), shiftCell, cell(glyph));
          // Unified `ㄫㆭㄥ` key: show a subtle `ㄥ` aligned vertically with `ㄫ`
          // and horizontally with `ㆭ` so typists see `ㄥ` lives on this key.
          if (glyph === "ㄫ" && shiftGlyph === "ㆭ") {
            const hint = document.createElement("small");
            hint.className = "tps-cap-hint";
            hint.setAttribute("aria-hidden", "true");
            hint.textContent = "ㄥ";
            cap.append(hint);
          }
          return cap;
        });
        this.#caps.push(glyphCaps);
        if (isBottomRow) {
          row.append(
            this.#shiftCap("left"),
            ...glyphCaps,
            this.#shiftCap("right"),
          );
        } else {
          row.append(...glyphCaps);
        }
        return row;
      }),
    );
  }

  /**
   * One cap at a time: a new key moves the light.
   *
   * @param {number} row
   * @param {number} cap
   * @returns {void}
   */
  flash(row, cap) {
    this.#lit?.removeAttribute("data-lit");
    clearTimeout(this.#timer);
    const target = this.#caps[row]?.[cap] ?? null;
    this.#lit = target;
    if (!target) {
      return;
    }
    target.toggleAttribute("data-lit", true);
    this.#timer = setTimeout(() => {
      target.removeAttribute("data-lit");
    }, FLASH_MS);
  }
}
