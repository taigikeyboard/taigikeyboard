// The settings document and the sidebar form over it. One document, in desktop's
// shape and key spellings, is what the session reads: each form control is named
// after its key, and the markup's selected option or `checked` is that key's
// default. `data-boolean` marks a select over a stored boolean, `data-requires` a
// checkbox that greys, keeping its value, while the one it names is off, and
// `data-projected` marks a control derived from persisted keys rather than
// stored under its own `name`. A section's `.setting-reset` drops its non-projected
// rows' keys, and those in `data-also`, which no row shows. `data-keep` marks a
// row it leaves: as on the desktops, a reset does not switch the language under
// the user.

import { setDisplayLanguage } from "./i18n.js";

/** @typedef {import("../types/shared.d.ts").SettingsDocument} SettingsDocument */
/** @typedef {import("../types/shared.d.ts").SettingsStore} SettingsStore */
/** @typedef {import("../types/shared.d.ts").SettingsValue} SettingsValue */

/** Also the ChromeOS input method's key in chrome.storage.sync. */
export const STORAGE_KEY = "taigi.settings";

/**
 * Returns a fresh empty settings document at revision 0.
 * @returns {SettingsDocument & { revision: number }}
 */
export function emptyDocument() {
  return { revision: 0, values: {} };
}

/**
 * A stored document, or the empty one when `text` is missing or damaged.
 * Whether the session accepts it is the session's call (`reset`).
 * @param {unknown} text
 * @returns {SettingsDocument}
 */
export function parseStored(text) {
  if (typeof text !== "string") {
    return emptyDocument();
  }
  try {
    const stored = JSON.parse(text);
    if (stored?.values?.constructor === Object) {
      return { ...emptyDocument(), ...stored };
    }
  } catch {
    // A damaged document.
  }
  return emptyDocument();
}

/**
 * The page's store. The ChromeOS options page passes its own
 * (`web/chromeos/options.js`).
 * @type {SettingsStore}
 */
const LOCAL_STORE = {
  read() {
    try {
      return parseStored(localStorage.getItem(STORAGE_KEY));
    } catch {
      // Blocked storage.
      return emptyDocument();
    }
  },
  write(json) {
    try {
      localStorage.setItem(STORAGE_KEY, json);
    } catch {
      // Private windows may refuse. The session keeps the setting for this tab.
    }
  },
};

/**
 * Reads the persisted value represented by a form control.
 * @param {HTMLInputElement | HTMLSelectElement} control
 * @returns {SettingsValue}
 */
function storedValue(control) {
  if (control instanceof HTMLInputElement && control.type === "checkbox") {
    return control.checked;
  }
  return "boolean" in control.dataset
    ? control.value === "true"
    : control.value;
}

export class Settings {
  /** @type {HTMLFormElement} */
  #form;
  /** @type {SettingsStore} */
  #store;
  /** @type {SettingsDocument} */
  #document;
  /** @type {boolean} */
  #tpsSwapRulesOpen = false;

  /**
   * `onChange(json)`: the form changed the document. `store`: `read()` the
   * stored document, `write(json)` a new one.
   * @param {HTMLFormElement} form
   * @param {(json: string) => void} onChange
   * @param {SettingsStore} [store]
   */
  constructor(form, onChange, store = LOCAL_STORE) {
    this.#form = form;
    this.#store = store;
    this.#document = store.read();
    this.#show();
    form.addEventListener("change", ({ target }) => {
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLSelectElement
      ) {
        if ("projected" in target.dataset) {
          this.#writeProjected(target.name, target.value);
        } else {
          this.#write(target.name, storedValue(target));
        }
        onChange(this.json);
      }
    });
    form.addEventListener("click", ({ target }) => {
      if (!(target instanceof HTMLElement)) {
        return;
      }
      if (target.matches(".setting-reset")) {
        this.#resetSection(target);
        onChange(this.json);
        return;
      }
      if (target.closest("[data-tps-swap-toggle]")) {
        this.#tpsSwapRulesOpen = !this.#tpsSwapRulesOpen;
        this.#show();
      }
    });
  }

  /** @returns {string} */
  get json() {
    return JSON.stringify(this.#document);
  }

  /**
   * The key panel's chord. Not a form change: the panel is looked at, so the
   * composition stays.
   * @returns {void}
   */
  toggleTpsKeyboard() {
    const tpsKeyboardShown = /** @type {HTMLInputElement} */ (
      this.#form.elements.namedItem("tpsKeyboardShown")
    );
    // The page draws the panel under TPS only; elsewhere its row is off.
    if (tpsKeyboardShown.disabled) {
      return;
    }
    this.#write("tpsKeyboardShown", !tpsKeyboardShown.checked);
  }

  /**
   * The document as the session wrote it.
   * @param {string} json
   * @returns {void}
   */
  adopt(json) {
    this.#document = /** @type {SettingsDocument} */ (JSON.parse(json));
    this.#show();
    this.#persist();
  }

  /**
   * The session refused the document: the defaults, for good, so that
   * `prepaint.js` does not paint from it again.
   * @returns {void}
   */
  reset() {
    this.#document = emptyDocument();
    this.#show();
    this.#persist();
  }

  /** @returns {void} */
  #show() {
    const { values } = this.#document;
    const controls =
      /** @type {NodeListOf<HTMLInputElement | HTMLSelectElement>} */ (
        this.#form.querySelectorAll("[name]")
      );
    for (const control of controls) {
      if ("projected" in control.dataset) {
        continue;
      }
      const value = values[control.name];
      if (control instanceof HTMLInputElement && control.type === "checkbox") {
        control.checked =
          typeof value === "boolean" ? value : control.defaultChecked;
        continue;
      }
      if (control instanceof HTMLSelectElement) {
        const effectiveValue =
          control.name === "nasalMarkerCaseMode" &&
          value === undefined &&
          values.nasalMarkerUppercaseEnabled === false
            ? "small"
            : value;
        const options = Array.from(control.options);
        const shown =
          options.find((option) => option.value === String(effectiveValue)) ??
          options.find((option) => option.defaultSelected);
        if (shown) {
          shown.selected = true;
        }
      }
    }
    const elements =
      /** @type {Record<string, HTMLInputElement | HTMLSelectElement>} */ (
        /** @type {unknown} */ (this.#form.elements)
      );
    const {
      autoSpaceEnabled,
      cAffricateEnabled,
      candidateAppearanceMode,
      candidateDisplayMode,
      candidateTextSize,
      candidateWindowEnabled,
      fHyphenEnabled,
      fontType,
      hanLoAutoSpaceEnabled,
      hanLoInWordHyphenEnabled,
      inputMethod,
      hanLoMixedEnabled,
      isTranslateSwapped,
      khinsiannInHanjiEnabled,
      outputBothScripts,
      romanization,
      toneInputScheme,
      tpsAutoCorrectEnabled,
      tpsDirectCandidateWindowEnabled,
      tpsKeyboardShown,
      tpsManualConversionEnabled,
      tpsSwapBopomofoKeysEnabled,
    } = elements;
    const dependentControls =
      /** @type {NodeListOf<HTMLInputElement | HTMLSelectElement>} */ (
        this.#form.querySelectorAll("[data-requires]")
      );
    for (const control of dependentControls) {
      const requiredKey = control.dataset.requires;
      if (requiredKey) {
        const required = /** @type {HTMLInputElement} */ (
          elements[requiredKey]
        );
        control.disabled = !required.checked;
      }
    }
    // Project Input Method × Romanization onto `inputMode` and
    // `lastRomanizationMode` without storing fake keys.
    const storedMode =
      values.inputMode === "poj" || values.inputMode === "tps"
        ? values.inputMode
        : "tl";
    const lastRoman = values.lastRomanizationMode === "poj" ? "poj" : "tl";
    const isTyping = storedMode === "tps";
    inputMethod.value = isTyping ? "tps" : "romanization";
    romanization.value = isTyping ? lastRoman : storedMode;
    romanization.disabled = isTyping;
    // TPS ignores `toneInputScheme`, so Tone Keys greys alongside c/f/layout.
    toneInputScheme.disabled = isTyping;
    // The row stays in its place outside TPS: the choice waits for the way back.
    tpsKeyboardShown.disabled = !isTyping;
    // TPS maps `c` and `f` to phonetic glyphs (`allows_c_affricate`,
    // `allows_f_hyphen`), while stored switches keep their values.
    cAffricateEnabled.disabled = isTyping;
    fHyphenEnabled.disabled = isTyping;
    // TPS keystroke auto-correct (`allows_tps_auto_correct`): greys outside TPS
    // while keeping its stored value. Its nested per-rule switches unfold only
    // when TPS is active and the master switch is on.
    const tpsMaster = /** @type {HTMLInputElement} */ (tpsAutoCorrectEnabled);
    tpsMaster.disabled = !isTyping;
    const showTpsRules = isTyping && tpsMaster.checked;
    for (const item of this.#form.querySelectorAll("[data-tps-rule]")) {
      if (item instanceof HTMLElement) {
        item.hidden = !showTpsRules;
      }
    }
    // Manual TPS conversion via Shift tap (`allows_tps_manual_conversion`):
    // greys outside TPS while keeping its stored value. Its nested `ㄧ` cycle
    // switch unfolds only when TPS is active and manual conversion is on.
    const tpsManual = /** @type {HTMLInputElement} */ (
      tpsManualConversionEnabled
    );
    tpsManual.disabled = !isTyping;
    const showTpsManualRules = isTyping && tpsManual.checked;
    for (const item of this.#form.querySelectorAll("[data-tps-manual-rule]")) {
      if (item instanceof HTMLElement) {
        item.hidden = !showTpsManualRules;
      }
    }
    // TPS direct candidate window mode (`allows_tps_direct_candidate_window`):
    // greys outside TPS or when Show Candidate Window is off, while keeping its
    // stored value.
    const candidateWindow = /** @type {HTMLInputElement} */ (
      candidateWindowEnabled
    );
    tpsDirectCandidateWindowEnabled.disabled =
      !isTyping || !candidateWindow.checked;
    // Standalone TPS bopomofo keys (`allows_tps_swap_bopomofo_keys`): greys
    // outside TPS while keeping its stored value. Its 7 nested per-rule
    // switches stay collapsed behind a disclosure button until clicked.
    const tpsSwap = /** @type {HTMLInputElement} */ (
      tpsSwapBopomofoKeysEnabled
    );
    tpsSwap.disabled = !isTyping;
    const isTpsSwapOn = isTyping && tpsSwap.checked;
    if (!isTpsSwapOn) {
      this.#tpsSwapRulesOpen = false;
    }
    const swapToggle = this.#form.querySelector("[data-tps-swap-toggle]");
    if (swapToggle instanceof HTMLButtonElement) {
      swapToggle.hidden = !isTpsSwapOn;
      swapToggle.setAttribute("aria-expanded", String(this.#tpsSwapRulesOpen));
    }
    const showTpsSwapRules = isTpsSwapOn && this.#tpsSwapRulesOpen;
    for (const item of this.#form.querySelectorAll("[data-tps-swap-rule]")) {
      if (item instanceof HTMLElement) {
        item.hidden = !showTpsSwapRules;
      }
    }
    // No Hanji to lead with (`allows_swap_toggle`) or mark (`shows_hanji`).
    const isRomanOnly = candidateDisplayMode.value === "romanOnly";
    isTranslateSwapped.disabled = isRomanOnly;
    khinsiannInHanjiEnabled.disabled = isRomanOnly;
    // Romanization Only already lists every word as its romanization, side by
    // side led by the romanization already writes it from its paired cell,
    // and TPS never shows one (`lists_roman_twins`, `allows_han_lo_mixed`).
    const isRomanFirstPairing =
      candidateDisplayMode.value === "sideBySide" &&
      isTranslateSwapped.value === "false";
    hanLoMixedEnabled.disabled = isRomanOnly || isRomanFirstPairing || isTyping;
    // TPS commits its Hanji as shown: brackets would land on picks only
    // (`allows_output_both_scripts`).
    outputBothScripts.disabled = isRomanOnly || isTyping;
    // Three-row auto-space cascade (all disabled under TPS while keeping stored values).
    const autoSpace = /** @type {HTMLInputElement} */ (autoSpaceEnabled);
    const hanLoAutoSpace = /** @type {HTMLInputElement} */ (
      hanLoAutoSpaceEnabled
    );
    const hanLoInWordHyphen = /** @type {HTMLInputElement} */ (
      hanLoInWordHyphenEnabled
    );
    autoSpace.disabled = isTyping;
    hanLoAutoSpace.disabled = isTyping || !autoSpace.checked;
    hanLoInWordHyphen.disabled =
      isTyping || !autoSpace.checked || !hanLoAutoSpace.checked;
    const root = document.documentElement;
    root.dataset.theme = candidateAppearanceMode.value;
    root.dataset.font = fontType.value;
    root.style.setProperty("--candidate-size", `${candidateTextSize.value}px`);
    root.toggleAttribute(
      "data-tps-keyboard",
      isTyping && /** @type {HTMLInputElement} */ (tpsKeyboardShown).checked,
    );
    // No form row: only its chord flips it, and TPS types no Telex keys
    // (`is_telex_guide_wanted`).
    root.toggleAttribute(
      "data-telex-guide",
      !isTyping && values.telexGuideShown === true,
    );
    // The stored tag, not the control's: the session reads an unknown one too.
    // Also refreshes setting captions for the current `<select>` values.
    setDisplayLanguage(
      typeof values.displayLanguage === "string"
        ? values.displayLanguage
        : "system",
    );
  }

  /**
   * @param {string} name
   * @param {SettingsValue} value
   * @returns {void}
   */
  #write(name, value) {
    this.#document.values[name] = value;
    this.#changed();
  }

  /**
   * Projects changes from `data-projected` controls onto the real persisted
   * keys (`inputMode`, `lastRomanizationMode`) without storing fake names.
   * @param {string} name
   * @param {string} value
   * @returns {void}
   */
  #writeProjected(name, value) {
    const { values } = this.#document;
    const storedMode =
      values.inputMode === "poj" || values.inputMode === "tps"
        ? values.inputMode
        : "tl";
    const lastRoman = values.lastRomanizationMode === "poj" ? "poj" : "tl";
    if (name === "inputMethod") {
      if (value === "tps") {
        if (storedMode !== "tps") {
          values.lastRomanizationMode = storedMode;
        }
        values.inputMode = "tps";
      } else if (storedMode === "tps") {
        values.inputMode = lastRoman;
      }
      this.#changed();
      return;
    }
    if (name === "romanization") {
      const target = value === "poj" ? "poj" : "tl";
      if (storedMode === "tps") {
        values.lastRomanizationMode = target;
      } else {
        values.inputMode = target;
      }
      this.#changed();
    }
  }

  /**
   * @param {HTMLElement} button
   * @returns {void}
   */
  #resetSection(button) {
    const { values } = this.#document;
    const section = button.closest("details");
    if (section) {
      const resettable =
        /** @type {NodeListOf<HTMLInputElement | HTMLSelectElement>} */ (
          section.querySelectorAll(
            "[name]:not([data-keep]):not([data-projected])",
          )
        );
      for (const { name } of resettable) {
        delete values[name];
      }
    }
    if (button.dataset.also) {
      for (const key of button.dataset.also.trim().split(/\s+/)) {
        if (key) {
          delete values[key];
        }
      }
    }
    this.#changed();
  }

  /** @returns {void} */
  #changed() {
    this.#document.revision = (this.#document.revision ?? 0) + 1;
    this.#show();
    this.#persist();
  }

  /** @returns {void} */
  #persist() {
    this.#store.write(this.json);
  }
}
