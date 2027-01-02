// The on-screen Sok-phah (速拍) mini keyboard hint panel: the rows the core
// builds from the locked D5 table (`keys/sokphah_keyboard_rows.rs`). Each cap
// is a button out of the tab order, matching `tps_keyboard.js`.

/** @typedef {import("../types/shared.d.ts").WireSokphahRow} WireSokphahRow */

/** How long a typed key lights its cap (matching `tps_keyboard.js`). */
const FLASH_MS = 150;

const LEGEND_TEXT =
  "∅=w · ∅m=wm · ∅ng=wx · d=-an p=-in t=-un s=-ang n=-ing c=-ong · i/u+d/s/c · iau=ig uai=uj ioo=iw · -nnh=l/lh · +r";

/**
 * @param {string} text
 * @returns {HTMLSpanElement}
 */
function cell(text) {
  const span = document.createElement("span");
  span.textContent = text;
  return span;
}

export class SokphahKeyboard {
  /** @type {HTMLElement} */
  #root;
  /** @type {Element | null} */
  #lit = null;
  /** @type {ReturnType<typeof setTimeout> | undefined} */
  #timer;

  /**
   * `onPress(key)`: a cap was clicked.
   *
   * @param {HTMLElement} root
   * @param {(key: string) => void} onPress
   */
  constructor(root, onPress) {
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
      const rawKey = cap.dataset.key ?? "";
      const uppercase = event.shiftKey !== event.getModifierState("CapsLock");
      const key =
        uppercase && rawKey >= "a" && rawKey <= "z"
          ? rawKey.toUpperCase()
          : rawKey;
      onPress(key);
    });
  }

  /**
   * @param {Node | null} node
   * @returns {boolean}
   */
  contains(node) {
    return this.#root.contains(node);
  }

  /**
   * @param {WireSokphahRow[]} rows
   * @returns {void}
   */
  draw(rows) {
    const legend = document.createElement("p");
    legend.className = "sokphah-legend";
    legend.textContent = LEGEND_TEXT;
    // Keep the 4 row divs at children[0..3] so flash(row, cap) indexes directly.
    this.#root.replaceChildren(
      ...rows.map(({ indent, caps }) => {
        const row = document.createElement("div");
        row.className = "sokphah-row";
        row.style.setProperty("--indent", String(indent));
        row.append(
          ...caps.map(({ label, key, initial, vowel, coda }) => {
            const cap = document.createElement("button");
            cap.type = "button";
            cap.className = "sokphah-cap";
            cap.tabIndex = -1;
            cap.dataset.key = key;
            cap.append(
              cell(label),
              cell(initial ?? ""),
              cell(vowel ?? ""),
              cell(coda ?? ""),
            );
            return cap;
          }),
        );
        return row;
      }),
      legend,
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
    const target = this.#root.children[row]?.children[cap] ?? null;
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
