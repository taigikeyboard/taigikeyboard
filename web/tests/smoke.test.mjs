// The real engine and the real dictionaries in WASM, through the bindings the
// page will load, one key at a time as the page sends them. Cases:
// engine/composing/tests/walker_fixed_inputs_prod.rs, where each one's trace
// lives. Fixtures, not corpus/ (corpus/README.md).

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { initSync, Session } from "../target/pkg/taigi_web.js";
import { cancel, lastOf, press, topCell, type } from "./keys.mjs";

/** @typedef {import("../types/shared.d.ts").WireEmit} WireEmit */
/** @typedef {Extract<WireEmit, { type: "lookupTable" }>} LookupTableEmit */

const dictionaries = new URL("../../assets/dictionaries/", import.meta.url);
/** @type {Array<[string, string]>} */
const TOP_CANDIDATES = [
  ["kau3siu7", "教授"],
  ["kausiu", "教授"],
  ["tai5gi2", "台語"],
  ["hoogua", "予我"],
  ["taiuan", "台灣"],
  ["ginalangtsiahpngbesai", "囡仔人食飯袂使"],
];

initSync({
  module: readFileSync(
    new URL("../target/pkg/taigi_web_bg.wasm", import.meta.url),
  ),
});
const session = new Session("{}", "linux", "en");

test("an unknown platform is refused", () => {
  assert.throws(() => new Session("{}", "beos", "en"));
});

test("malformed settings are refused", () => {
  assert.throws(() => new Session("{", "linux", "en"));
});

test("an install with a dictionary missing is refused", () => {
  assert.throws(() => session.install());
});

test("keys before the install type romanization", () => {
  const [reply] = type(session, "a");
  assert.equal(reply.handled, true);
  assert.equal(lastOf(reply, "preedit")?.text, "a");
  assert.equal(lastOf(reply, "lookupTable"), undefined);
  cancel(session);
});

test("installs the dictionaries", () => {
  for (const name of session.dictionaryFiles()) {
    session.addDictionary(name, readFileSync(new URL(name, dictionaries)));
  }
  assert.ok(session.install() > 0n);
});

for (const [raw, hanji] of TOP_CANDIDATES) {
  test(`${raw} → ${hanji}`, () => {
    const replies = type(session, raw);
    const last = replies.at(-1);
    const table = last && lastOf(last, "lookupTable");
    assert.ok(table);
    assert.equal(topCell(table), hanji);
    cancel(session);
  });
}

test("Enter commits the highlighted candidate", () => {
  type(session, "taiuan");
  const reply = press(session, "Enter", "Enter");
  assert.equal(lastOf(reply, "commit")?.text, "台灣");
});

test("a click selects and writes nothing", () => {
  const replies = type(session, "taiuan");
  const last = replies.at(-1);
  const table = last && lastOf(last, "lookupTable");
  assert.ok(table);
  const position = table.cursor + 1;
  const clicked = JSON.parse(session.clickCandidate(position));
  assert.equal(lastOf(clicked, "lookupTable")?.cursor, position);
  assert.equal(lastOf(clicked, "commit"), undefined);
  cancel(session);
});

test("commitComposition writes the composition once", () => {
  type(session, "taiuan");
  const reply = JSON.parse(session.commitComposition());
  assert.ok((lastOf(reply, "commit")?.text.length ?? 0) > 0);
  assert.notEqual(lastOf(reply, "hideLookupTable"), undefined);
  assert.deepEqual(JSON.parse(session.commitComposition()).emits, []);
});

test("a Shift tap hands the keys to the page and back", () => {
  const tap = () => {
    const down = { key: "Shift", code: "ShiftLeft", shift: true };
    session.keyDown(JSON.stringify(down));
    const up = { key: "Shift", code: "ShiftLeft" };
    return JSON.parse(session.keyUp(JSON.stringify(up)));
  };
  assert.equal(lastOf(tap(), "modeChanged")?.symbol, "英");
  assert.equal(type(session, "a")[0].handled, false);
  assert.equal(lastOf(tap(), "modeChanged")?.symbol, "台");
  assert.equal(type(session, "a")[0].handled, true);
  cancel(session);

  assert.equal(
    lastOf(JSON.parse(session.toggleLanguageMode()), "modeChanged")?.symbol,
    "英",
  );
  assert.equal(JSON.parse(session.modeLine()).isEnglish, true);
  assert.equal(type(session, "a")[0].handled, false);
  assert.equal(
    lastOf(JSON.parse(session.toggleLanguageMode()), "modeChanged")?.symbol,
    "台",
  );
  assert.equal(JSON.parse(session.modeLine()).isEnglish, false);
});

test("the symbol picker chord opens the picker", () => {
  const chord = { ctrl: true, alt: true };
  const reply = press(session, ",", "Comma", chord);
  assert.ok((lastOf(reply, "lookupTable")?.cells.length ?? 0) > 0);
  session.keyUp(JSON.stringify({ key: ",", code: "Comma" }));
  cancel(session);
});

test("a switch that writes hands the settings back", () => {
  const chord = { ctrl: true, alt: true };
  assert.match(press(session, "c", "KeyC", chord).settings ?? "", /poj/);
  press(session, "c", "KeyC", chord);
});

/**
 * The list `body` typed "ti" gets, under Horizontal Expandable.
 * @param {(table: LookupTableEmit) => void} body
 * @returns {void}
 */
function underExpandable(body) {
  session.setSettings(
    JSON.stringify({ values: { candidateLayout: "expandable" } }),
  );
  try {
    const table = lastOf(
      { emits: type(session, "ti").flatMap((r) => r.emits) },
      "lookupTable",
    );
    assert.ok(table);
    body(table);
    cancel(session);
  } finally {
    session.setSettings("{}");
  }
}

test("an expandable layout measures through the page and keys go by it", () => {
  // trace: 1 em for a character, the page's width is 600: the model's row
  // holds fewer cells than the list, so there is more to unfold.
  globalThis.taigiMeasureCells = (runs) =>
    Float32Array.of(
      600,
      .../** @type {Array<[string, number]>} */ (JSON.parse(runs)).map(
        ([text, size]) => [...text].length * size,
      ),
    );
  underExpandable((table) => {
    assert.ok(table.layout);
    assert.equal(table.layout.isExpanded, false);
    assert.equal(table.layout.hasOverflow, true);
    assert.ok(table.layout.collapsed.length < table.cells.length);
    const down = press(session, "ArrowDown", "ArrowDown");
    assert.equal(lastOf(down, "lookupTable")?.layout?.isExpanded, true);
  });
});

test("a measure that throws leaves the list paged, the session alive", () => {
  globalThis.taigiMeasureCells = () => {
    throw new Error("no ruler");
  };
  underExpandable((table) => assert.equal(table.layout, undefined));
});

test("setHostCursor and disarmAutoSpace drive Han-Lo boundaries, look-ahead, and NBSP guard", () => {
  /** @param {import("../types/shared.d.ts").Reply} reply */
  const committed = (reply) =>
    reply.emits
      .filter((emit) => emit.type === "commit")
      .map((emit) => emit.text)
      .join("");

  session.setSettings(
    JSON.stringify({
      values: { autoSpaceEnabled: true, hanLoAutoSpaceEnabled: true },
    }),
  );
  try {
    // Hanji before romanization prepends a leading space.
    session.setHostCursor(true, false, "我", "", true);
    press(session, "`", "Backquote");
    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), " tâi-uân ");

    // Trailing space is suppressed before ASCII space or NBSP.
    session.setHostCursor(true, false, "", "\u00a0", true);
    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), "tâi-uân");

    // Combining-mark Latin before Hanji prepends a leading space.
    press(session, "`", "Backquote");
    session.setHostCursor(true, false, "ô\u0358", "", true);
    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), " 台灣");

    // NBSP before the caret refuses destructive punctuation swap; disarm clears arm.
    press(session, "`", "Backquote");
    session.setHostCursor(true, false, "", "", true);
    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), "tâi-uân ");
    session.setHostCursor(true, false, "\u00a0", "", true);
    assert.equal(
      lastOf(press(session, ".", "Period"), "deleteSurrounding"),
      undefined,
    );

    session.setHostCursor(true, false, "", "", true);
    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), "tâi-uân ");
    session.setHostCursor(true, false, " ", "", true);
    session.disarmAutoSpace();
    assert.equal(
      lastOf(press(session, ".", "Period"), "deleteSurrounding"),
      undefined,
    );

    // Active selection suppresses BareHanji leading-space prepend, while unavailable keeps it.
    press(session, "`", "Backquote");
    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), "台灣");
    session.setHostCursor(false, true, "", "", true);
    type(session, "taiuan");
    assert.equal(
      committed(
        JSON.parse(
          session.keyDown(
            JSON.stringify({
              key: "Enter",
              code: "Enter",
              shift: true,
              ctrl: false,
              alt: false,
              meta: false,
              repeat: false,
            }),
          ),
        ),
      ),
      "taiuan ",
    );

    type(session, "taiuan");
    assert.equal(committed(press(session, "Enter", "Enter")), "台灣");
    session.setHostCursor(false, false, "", "", true);
    type(session, "taiuan");
    assert.equal(
      committed(
        JSON.parse(
          session.keyDown(
            JSON.stringify({
              key: "Enter",
              code: "Enter",
              shift: true,
              ctrl: false,
              alt: false,
              meta: false,
              repeat: false,
            }),
          ),
        ),
      ),
      " taiuan ",
    );
  } finally {
    session.setSettings("{}");
    cancel(session);
  }
});

test("sok-phah typing, D11 passive/focused cycle, OOV Shift+Enter, POJ output, and mini keyboard", () => {
  session.setSettings(JSON.stringify({ values: { sokphahEnabled: true } }));
  try {
    const rows = JSON.parse(session.sokphahKeyboardRows());
    assert.deepEqual(
      rows.map((/** @type {{ caps: unknown[] }} */ row) => row.caps.length),
      [10, 10, 9, 7],
    );

    const tlLine = JSON.parse(session.modeLine());
    assert.equal(tlLine.script, "Tâi-lô · Sok-phah");

    // Passive live window shows `;`, `'`, `/` quick-pick labels on slots 1/2/3, keeps cursorVisible: true, and digits type tones.
    // Primary diphthong+coda (`tj5wzn5`) resolves `台灣`.
    const replies = type(session, "tj5wzn5");
    const last = replies.at(-1);
    assert.ok(last);
    const passiveTable = lastOf(last, "lookupTable");
    assert.ok(passiveTable);
    assert.equal(passiveTable.cursorVisible, true);
    assert.deepEqual(passiveTable.labels, [
      "",
      ";",
      "'",
      "/",
      "",
      "",
      "",
      "",
      "",
    ]);
    assert.equal(passiveTable.cells[0].text, "台灣");
    assert.ok(lastOf(last, "sokphahKeyboardCapTyped"));

    // ArrowDown focuses the window and arms 1..9 labels; Escape unfocuses; 2nd Escape cancels.
    const focusedReply = press(session, "ArrowDown", "ArrowDown");
    const focusedTable = lastOf(focusedReply, "lookupTable");
    assert.ok(focusedTable);
    assert.equal(focusedTable.labels[0], "1");
    const unfocusedReply = press(session, "Escape", "Escape");
    const unfocusedTable = lastOf(unfocusedReply, "lookupTable");
    assert.ok(unfocusedTable);
    assert.deepEqual(unfocusedTable.labels, [
      "",
      ";",
      "'",
      "/",
      "",
      "",
      "",
      "",
      "",
    ]);
    cancel(session);

    // Passive `;` picks slot 1 (2nd candidate), `'` picks slot 2 (3rd), `/` picks slot 3 (4th).
    const tj5Last = type(session, "tj5").at(-1);
    assert.ok(tj5Last);
    const tj5Table = lastOf(tj5Last, "lookupTable");
    assert.ok(tj5Table && tj5Table.cells.length >= 4);
    const secondText = tj5Table.cells[1].text;
    const thirdText = tj5Table.cells[2].text;
    const fourthText = tj5Table.cells[3].text;
    const pickSecond = press(session, ";", "Semicolon");
    assert.equal(lastOf(pickSecond, "commit")?.text, secondText);

    type(session, "tj5");
    const pickThird = press(session, "'", "Quote");
    assert.equal(lastOf(pickThird, "commit")?.text, thirdText);

    type(session, "tj5");
    const pickFourth = press(session, "/", "Slash");
    assert.equal(lastOf(pickFourth, "commit")?.text, fourthText);

    // Focused (number) mode secretly keeps `;`, `'`, and `/` as quick-picks for slots 1/2/3.
    type(session, "tj5");
    const focusForSemi = press(session, "ArrowDown", "ArrowDown");
    assert.equal(lastOf(focusForSemi, "lookupTable")?.labels[0], "1");
    assert.equal(
      lastOf(press(session, ";", "Semicolon"), "commit")?.text,
      secondText,
    );

    type(session, "tj5");
    press(session, "ArrowDown", "ArrowDown");
    assert.equal(
      lastOf(press(session, "'", "Quote"), "commit")?.text,
      thirdText,
    );

    type(session, "tj5");
    press(session, "ArrowDown", "ArrowDown");
    assert.equal(
      lastOf(press(session, "/", "Slash"), "commit")?.text,
      fourthText,
    );

    // Idle `;` types full-width `；`; idle `'` types full-width `、`; mid-composition `\` commits slot 0 + `、`.
    const idleSemi = press(session, ";", "Semicolon");
    assert.equal(lastOf(idleSemi, "commit")?.text, "；");
    const idleQuote = press(session, "'", "Quote");
    assert.equal(lastOf(idleQuote, "commit")?.text, "、");

    // Zero-initial syllabic nasals `wm7` -> `毋`, `wx5` -> `黃`.
    const m7Last = type(session, "wm7").at(-1);
    assert.ok(m7Last);
    const m7Table = lastOf(m7Last, "lookupTable");
    assert.ok(m7Table?.cells.some((c) => c.text === "毋"));
    cancel(session);
    const wx5Last = type(session, "wx5").at(-1);
    assert.ok(wx5Last);
    const wx5Table = lastOf(wx5Last, "lookupTable");
    assert.ok(wx5Table?.cells.some((c) => c.text === "黃"));
    cancel(session);

    // Dual-accepted medial+packed alias `tj5wud5` also resolves `台灣`.
    const aliasLast = type(session, "tj5wud5").at(-1);
    assert.ok(aliasLast);
    assert.equal(lastOf(aliasLast, "lookupTable")?.cells[0].text, "台灣");
    cancel(session);

    // Packed `-n`/`-ng` closed finals: `ls5` -> `人`, `kc2` -> `講`.
    const ls5Last = type(session, "ls5").at(-1);
    assert.ok(ls5Last);
    const ls5Table = lastOf(ls5Last, "lookupTable");
    assert.ok(ls5Table?.cells.some((c) => c.text === "人"));
    cancel(session);
    const kc2Last = type(session, "kc2").at(-1);
    assert.ok(kc2Last);
    const kc2Table = lastOf(kc2Last, "lookupTable");
    assert.ok(kc2Table?.cells.some((c) => c.text === "講"));
    cancel(session);

    // 1+2 composed `ioo = iw`: `niw2` -> `兩`.
    const niw2Last = type(session, "niw2").at(-1);
    assert.ok(niw2Last);
    const niw2Table = lastOf(niw2Last, "lookupTable");
    assert.ok(niw2Table?.cells.some((c) => c.text === "兩"));
    cancel(session);

    const backLast = type(session, "tj5wud5").at(-1);
    assert.ok(backLast);
    const firstText = lastOf(backLast, "lookupTable")?.cells[0].text;
    assert.ok(firstText);
    const backslash = press(session, "\\", "Backslash");
    assert.equal(lastOf(backslash, "commit")?.text, `${firstText}、`);

    // Enter commits slot 0 directly from passive mode.
    type(session, "tj5wud5");
    const committed = press(session, "Enter", "Enter");
    assert.equal(lastOf(committed, "commit")?.text, "台灣");

    // OOV Shift+Enter decodes phonotactically (TL then POJ).
    type(session, "fik5");
    const oovTl = press(session, "Enter", "Enter", { shift: true });
    assert.equal(lastOf(oovTl, "commit")?.text, "phîk");

    // Ctrl+Alt+C (ToggleRomanization) flips TL -> POJ while keeping Sok-phah active.
    const toggled = press(session, "c", "KeyC", { ctrl: true, alt: true });
    assert.ok(toggled.settings);
    const toggledValues = JSON.parse(toggled.settings).values;
    assert.equal(toggledValues.inputMode, "poj");
    assert.equal(toggledValues.sokphahEnabled, true);
    const pojLine = JSON.parse(session.modeLine());
    assert.equal(pojLine.script, "Pe̍h-ōe-jī · Sok-phah");

    session.setSettings(
      JSON.stringify({
        values: { inputMode: "poj", sokphahEnabled: true },
      }),
    );
    type(session, "fik5");
    const oovPoj = press(session, "Enter", "Enter", { shift: true });
    assert.equal(lastOf(oovPoj, "commit")?.text, "phêk");

    // Mini keyboard click types into the composition and flashes a cap.
    const capReply = JSON.parse(session.sokphahKeyPress("c"));
    assert.ok(lastOf(capReply, "sokphahKeyboardCapTyped"));
    assert.equal(lastOf(capReply, "preedit")?.text, "c");
    cancel(session);

    // Shift-click uppercase preserves case for D10 recasing (POJ mode active here).
    const upperCapReply = JSON.parse(session.sokphahKeyPress("C"));
    assert.ok(lastOf(upperCapReply, "sokphahKeyboardCapTyped"));
    assert.equal(lastOf(upperCapReply, "preedit")?.text, "C");
    session.sokphahKeyPress("q");
    session.sokphahKeyPress("h");
    session.sokphahKeyPress("8");
    const upperPoj = press(session, "Enter", "Enter", { shift: true });
    assert.equal(lastOf(upperPoj, "commit")?.text, "Chia̍h");
    cancel(session);

    // Virtual syllable boundaries in Sok-phah preedit (CSS gaps on the page).
    const multiLast = type(session, "tj5wzn5").at(-1);
    assert.ok(multiLast);
    const multiPreedit = lastOf(multiLast, "preedit");
    assert.equal(multiPreedit?.text, "tj5wzn5");
    assert.equal(multiPreedit?.caret, 7);
    assert.deepEqual(multiPreedit?.boundaries, [3]);
    cancel(session);

    const partialLast = type(session, "tj5w").at(-1);
    assert.ok(partialLast);
    assert.deepEqual(lastOf(partialLast, "preedit")?.boundaries, [3]);
    cancel(session);

    const singleLast = type(session, "tj5").at(-1);
    assert.ok(singleLast);
    assert.equal(lastOf(singleLast, "preedit")?.boundaries, undefined);
    cancel(session);

    const hyphenLast = type(session, "tj5-wzn5").at(-1);
    assert.ok(hyphenLast);
    assert.equal(lastOf(hyphenLast, "preedit")?.boundaries, undefined);
    cancel(session);

    // Nailed prefix shifts the pending tail's virtual boundary offset and keeps focused digit labels.
    const nailLast = type(session, "tj5wzn5gi2").at(-1);
    assert.ok(nailLast);
    assert.deepEqual(lastOf(nailLast, "preedit")?.boundaries, [3, 7]);
    const nailTable = lastOf(nailLast, "lookupTable");
    assert.ok(nailTable);
    const taiIndex = nailTable.cells.findIndex((c) => c.text === "台");
    assert.ok(taiIndex >= 0, "expected single-syllable 台 candidate");
    session.clickCandidate(taiIndex);
    const nailedReply = press(session, "Enter", "Enter");
    const nailedPreedit = lastOf(nailedReply, "preedit");
    assert.ok(nailedPreedit);
    assert.equal(nailedPreedit.text, "台wzn5gi2");
    assert.deepEqual(nailedPreedit.boundaries, [5]);
    assert.deepEqual(lastOf(nailedReply, "lookupTable")?.labels, [
      "1",
      "2",
      "3",
      "4",
      "5",
      "6",
      "7",
      "8",
      "9",
    ]);
    // Next a-z keystroke returns to passive symbol labels.
    const typedAfterNail = press(session, "a", "KeyA");
    assert.deepEqual(lastOf(typedAfterNail, "lookupTable")?.labels, [
      "",
      ";",
      "'",
      "/",
      "",
      "",
      "",
      "",
      "",
    ]);
    cancel(session);

    // Focused nail via ArrowDown/Tab -> full commit back to idle resets the next composition to passive mode.
    type(session, "tj5wzn5gi2");
    let focusedNailTable = lastOf(
      press(session, "ArrowDown", "ArrowDown"),
      "lookupTable",
    );
    assert.ok(focusedNailTable);
    assert.equal(focusedNailTable.labels[0], "1");
    for (
      let step = 0;
      step < focusedNailTable.cells.length &&
      focusedNailTable.cursor !== taiIndex;
      step++
    ) {
      focusedNailTable = lastOf(press(session, "Tab", "Tab"), "lookupTable");
      assert.ok(focusedNailTable);
    }
    assert.equal(focusedNailTable.cursor, taiIndex);
    const nailedAgain = press(session, "Enter", "Enter");
    assert.deepEqual(lastOf(nailedAgain, "lookupTable")?.labels, [
      "1",
      "2",
      "3",
      "4",
      "5",
      "6",
      "7",
      "8",
      "9",
    ]);
    press(session, "Enter", "Enter");
    const freshTj5 = type(session, "tj5").at(-1);
    assert.ok(freshTj5);
    assert.deepEqual(lastOf(freshTj5, "lookupTable")?.labels, [
      "",
      ";",
      "'",
      "/",
      "",
      "",
      "",
      "",
      "",
    ]);
    cancel(session);
  } finally {
    session.setSettings("{}");
  }

  // Outside Sok-phah, TL preedit emits no virtual syllable boundaries.
  const tlLast = type(session, "taiuan").at(-1);
  assert.ok(tlLast);
  assert.equal(lastOf(tlLast, "preedit")?.boundaries, undefined);
  cancel(session);
});
