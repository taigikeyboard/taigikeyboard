// The ChromeOS glue's translations (web/chromeos/calls.js), without ChromeOS.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  clusterBefore,
  imeCalls,
  isResetStorm,
  keyJson,
  modeMenuItem,
  SurroundingTracker,
  scalarAfter,
  splitPostKeyCalls,
  utf16Caret,
} from "../chromeos/calls.js";

/** @typedef {import("../types/shared.d.ts").Reply} Reply */
/** @typedef {import("../types/shared.d.ts").WireEmit} WireEmit */
/** @typedef {Extract<WireEmit, { type: "lookupTable" }>} LookupTableEmit */

const ids = { engineID: "taigi", contextID: 7 };

test("a ChromeOS key becomes the session's browser key", () => {
  const json = keyJson(
    /** @type {chrome.input.ime.KeyboardEvent} */ ({
      type: "keydown",
      key: "A",
      code: "KeyA",
      shiftKey: true,
      ctrlKey: false,
      altKey: false,
      capsLock: true,
    }),
  );
  assert.deepEqual(JSON.parse(json), {
    key: "A",
    code: "KeyA",
    shift: true,
    ctrl: false,
    alt: false,
    meta: false,
    repeat: false,
  });
});

test("ChromeOS key names become the DOM's", () => {
  // Pairs as linux-chromeos r1738485 reported them.
  /** @type {Array<[string, string, string]>} */
  const reported = [
    ["Down", "ArrowDown", "ArrowDown"],
    ["Esc", "Escape", "Escape"],
    ["", "Delete", "Delete"],
    ["Ctrl", "ControlLeft", "Control"],
    ["Enter", "NumpadEnter", "Enter"],
    [";", "Semicolon", ";"],
    ["1", "Numpad1", "1"],
  ];
  for (const [key, code, expected] of reported) {
    assert.equal(
      JSON.parse(
        keyJson(/** @type {chrome.input.ime.KeyboardEvent} */ ({ key, code })),
      ).key,
      expected,
      code,
    );
  }
});

test("the preedit caret is counted in UTF-16 units", () => {
  // 𧉟 is U+2725F, two UTF-16 units: caret 2 (after 𧉟, a) is 3 there.
  assert.equal(utf16Caret("𧉟ab", 2), 3);
  assert.deepEqual(
    imeCalls(
      /** @type {Reply} */ ({
        emits: [{ type: "preedit", text: "𧉟ab", caret: 2 }],
      }),
      ids,
    ),
    [["setComposition", { contextID: 7, text: "𧉟ab", cursor: 3 }]],
  );
});

test("commit, clear and the auto-space swap map one to one", () => {
  /** @type {Reply} */
  const reply = {
    handled: true,
    emits: [
      { type: "clearPreedit" },
      { type: "commit", text: "台語" },
      { type: "deleteSurrounding", offset: -1, count: 1 },
      { type: "hideLookupTable" },
    ],
  };
  assert.deepEqual(imeCalls(reply, ids), [
    ["clearComposition", { contextID: 7 }],
    ["commitText", { contextID: 7, text: "台語" }],
    [
      "deleteSurroundingText",
      { engineID: "taigi", contextID: 7, offset: -1, length: 1 },
    ],
    [
      "setCandidateWindowProperties",
      { engineID: "taigi", properties: { visible: false } },
    ],
  ]);
});

test("only the cursor's page of candidates is sent, with page-relative IDs", () => {
  const cells = ["一", "二", "三", "四", "五"].map((text) => ({
    text,
    annotation: "x",
  }));
  /** @type {LookupTableEmit} */
  const table = {
    type: "lookupTable",
    cells,
    labels: ["1", "2"],
    cursor: 3,
    cursorVisible: true,
    pageSize: 2,
    vertical: true,
    lengths: {},
  };
  const [candidates, properties, cursor] = imeCalls(
    { handled: true, emits: [table] },
    ids,
  );
  assert.deepEqual(candidates, [
    "setCandidates",
    {
      contextID: 7,
      candidates: [
        { candidate: "三", id: 0, label: "1", annotation: "x" },
        { candidate: "四", id: 1, label: "2", annotation: "x" },
      ],
    },
  ]);
  assert.equal(properties[0], "setCandidateWindowProperties");
  const propsCall =
    /** @type {Extract<import("../chromeos/calls.js").ImeCall, ["setCandidateWindowProperties", unknown]>} */ (
      properties
    );
  assert.equal(propsCall[1].properties.pageSize, 2);
  assert.equal(propsCall[1].properties.totalCandidates, 5);
  assert.deepEqual(cursor, [
    "setCursorPosition",
    { contextID: 7, candidateID: 1 },
  ]);
});

test("a hidden cursor sets no candidate position", () => {
  /** @type {LookupTableEmit} */
  const table = {
    type: "lookupTable",
    cells: [{ text: "一" }],
    labels: ["1"],
    cursor: 0,
    cursorVisible: false,
    pageSize: 9,
    vertical: false,
    lengths: {},
  };
  const calls = imeCalls({ handled: true, emits: [table] }, ids);
  assert.equal(calls.length, 2);
});

test("emits with no ChromeOS surface make no call", () => {
  /** @type {Reply} */
  const reply = {
    handled: true,
    emits: [
      { type: "modeChanged", symbol: "A" },
      { type: "announceMode", label: "x" },
    ],
  };
  assert.deepEqual(imeCalls(reply, ids), []);
});

test("the tray row reads as the page's mode chip", () => {
  assert.deepEqual(
    modeMenuItem({
      isEnglish: false,
      mode: "台語",
      script: "Tâi-lô",
      other: "",
    }),
    { id: "mode", label: "台語 · Tâi-lô" },
  );
  assert.deepEqual(
    modeMenuItem({
      isEnglish: true,
      mode: "English",
      script: "",
      other: "台語",
    }),
    { id: "mode", label: "English · ⇧ 台語" },
  );
});

test("Google Docs and X fields are told apart from a plain field", () => {
  const plain = /** @type {chrome.input.ime.InputContext} */ (
    /** @type {unknown} */ ({
      type: "text",
      autoCapitalize: "sentences",
      spellCheck: true,
    })
  );
  const docs = /** @type {chrome.input.ime.InputContext} */ (
    /** @type {unknown} */ ({
      type: "text",
      autoCapitalize: "off",
      spellCheck: false,
    })
  );
  const x = /** @type {chrome.input.ime.InputContext} */ (
    /** @type {unknown} */ ({
      type: "text",
      autoCapitalize: "sentences",
      autoComplete: true,
      autoCorrect: true,
      shouldDoLearning: true,
      spellCheck: true,
    })
  );
  assert.equal(isResetStorm(plain), false);
  assert.equal(isResetStorm(docs), true);
  assert.equal(isResetStorm(x), true);
  assert.equal(
    isResetStorm(
      /** @type {chrome.input.ime.InputContext} */ (
        /** @type {unknown} */ ({
          type: "url",
          spellCheck: false,
        })
      ),
    ),
    false,
  );
  assert.equal(isResetStorm(null), false);
});

test("adjacent commit emits coalesce into a single commitText call", () => {
  /** @type {Reply} */
  const reply = {
    handled: true,
    emits: [
      { type: "clearPreedit" },
      { type: "commit", text: "guá" },
      { type: "commit", text: " " },
    ],
  };
  assert.deepEqual(imeCalls(reply, ids), [
    ["clearComposition", { contextID: 7 }],
    ["commitText", { contextID: 7, text: "guá " }],
  ]);
});

test("clusterBefore and scalarAfter preserve combining marks, surrogates, and NBSP", () => {
  assert.equal(clusterBefore("bô\u0358x", 3), "ô\u0358");
  assert.equal(clusterBefore("m\u0304人", 2), "m\u0304");
  assert.equal(clusterBefore("a\u030d", 2), "a\u030d");
  assert.equal(clusterBefore("𣍐x", 2), "𣍐");
  assert.equal(clusterBefore("a\u00a0b", 2), "\u00a0");
  assert.equal(clusterBefore("abc", 0), "");

  assert.equal(scalarAfter("a\u00a0b", 1), "\u00a0");
  assert.equal(scalarAfter("𣍐x", 0), "𣍐");
  assert.equal(scalarAfter("abc", 3), "");
});

test("SurroundingTracker starts unreported, reconciles writes, and disarms on jumps or invalid reports", () => {
  const tracker = new SurroundingTracker();
  assert.deepEqual(tracker.hostCursor(), {
    available: false,
    hasSelection: false,
    charBefore: "",
    charAfter: "",
    canDeleteSurrounding: false,
  });

  // First snapshot after focus initializes without disarming.
  assert.deepEqual(
    tracker.update({ text: "我", focus: 1, anchor: 1, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(tracker.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: "我",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // Duplicate identical snapshot does not disarm.
  assert.deepEqual(
    tracker.update({ text: "我", focus: 1, anchor: 1, offset: 0 }),
    { disarm: false },
  );

  // Coalesced commit confirmation updates cursor without disarming.
  tracker.noteReply({
    handled: true,
    emits: [
      { type: "commit", text: " guá" },
      { type: "commit", text: " " },
    ],
  });
  assert.equal(tracker.hostCursor().available, false);
  assert.deepEqual(
    tracker.update({ text: "我 guá ", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(tracker.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // Two-step deleteSurrounding + commit confirmation keeps available=false on intermediate offset.
  tracker.noteReply({
    handled: true,
    emits: [
      { type: "deleteSurrounding", offset: -1, count: 1 },
      { type: "commit", text: ". " },
    ],
  });
  assert.deepEqual(
    tracker.update({ text: "我 guá", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.equal(tracker.hostCursor().available, false);
  assert.deepEqual(
    tracker.update({ text: "我 guá. ", focus: 7, anchor: 7, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(tracker.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // Unexpected caret jump disarms.
  assert.deepEqual(
    tracker.update({ text: "我 guá. ", focus: 3, anchor: 3, offset: 0 }),
    { disarm: true },
  );

  // Foreign edit under the same caret offset disarms.
  assert.deepEqual(
    tracker.update({ text: "我 xá. ", focus: 3, anchor: 3, offset: 0 }),
    { disarm: true },
  );

  // Non-collapsed selection and out-of-bounds snapshot disarm and clear availability.
  assert.deepEqual(
    tracker.update({ text: "我 xá. ", focus: 3, anchor: 1, offset: 0 }),
    { disarm: true },
  );
  assert.equal(tracker.hostCursor().available, false);

  assert.deepEqual(
    tracker.update({ text: "abc", focus: 9, anchor: 9, offset: 0 }),
    { disarm: true },
  );
  assert.equal(tracker.hostCursor().available, false);

  // Mismatch during pending write clears pending list and disarms.
  assert.deepEqual(
    tracker.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  tracker.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "a " }],
  });
  assert.deepEqual(
    tracker.update({ text: "guá ", focus: 1, anchor: 1, offset: 0 }),
    { disarm: true },
  );
  assert.equal(tracker.pendingWrites.length, 0);
});

test("SurroundingTracker ignores composition echoes, disarms on jumps, and clears on reset storms", () => {
  const tracker = new SurroundingTracker();
  assert.deepEqual(
    tracker.update({ text: "tsia̍h ", focus: 7, anchor: 7, offset: 0 }),
    { disarm: false },
  );
  tracker.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "--ah", caret: 4 }],
  });
  // Composition echoes keep pre-composition charBefore (" ") intact.
  assert.deepEqual(
    tracker.update({ text: "tsia̍h --ah", focus: 11, anchor: 11, offset: 0 }),
    { disarm: false },
  );
  assert.equal(tracker.hostCursor().charBefore, " ");

  // Unrelated caret jump during composition disarms.
  assert.deepEqual(
    tracker.update({ text: "tsia̍h --ah", focus: 2, anchor: 2, offset: 0 }),
    { disarm: true },
  );

  // Reset storm invalidates cursor context while keeping hasSurrounding.
  tracker.clear();
  assert.deepEqual(tracker.hostCursor(), {
    available: false,
    hasSelection: false,
    charBefore: "",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // Full reset clears hasSurrounding back to false.
  tracker.reset();
  assert.deepEqual(tracker.hostCursor(), {
    available: false,
    hasSelection: false,
    charBefore: "",
    charAfter: "",
    canDeleteSurrounding: false,
  });
});

test("SurroundingTracker handles unknown-baseline composing, clearPreedit+commit, stale echoes, combined commit+preedit, and unknown-baseline commits", () => {
  // 1. Unknown baseline (selection/clear/fresh focus) + composing never leaks preedit.
  const t1 = new SurroundingTracker();
  assert.deepEqual(t1.update({ text: "abc", focus: 3, anchor: 0, offset: 0 }), {
    disarm: true,
  });
  t1.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "g", caret: 1 }],
  });
  assert.deepEqual(t1.update({ text: "g", focus: 1, anchor: 1, offset: 0 }), {
    disarm: true,
  });
  assert.deepEqual(t1.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: "",
    charAfter: "",
    canDeleteSurrounding: true,
  });
  // Unrelated snapshot where preedit cannot be located reports unavailable.
  assert.deepEqual(t1.update({ text: "xyz", focus: 3, anchor: 3, offset: 0 }), {
    disarm: true,
  });
  assert.equal(t1.hostCursor().available, false);

  // 2. Normal clearPreedit + commit: intermediate clear snapshot does not disarm.
  const t2 = new SurroundingTracker();
  assert.deepEqual(t2.update({ text: "", focus: 0, anchor: 0, offset: 0 }), {
    disarm: false,
  });
  t2.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "gua2", caret: 4 }],
  });
  assert.deepEqual(
    t2.update({ text: "gua2", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  t2.noteReply({
    handled: true,
    emits: [
      { type: "clearPreedit" },
      { type: "commit", text: "guá" },
      { type: "commit", text: " " },
    ],
  });
  assert.deepEqual(t2.update({ text: "", focus: 0, anchor: 0, offset: 0 }), {
    disarm: false,
  });
  assert.equal(t2.hostCursor().available, false);
  assert.deepEqual(
    t2.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t2.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 3. Late stale preedit echo arriving after clearPreedit + same-length commit is ignored.
  const t3 = new SurroundingTracker();
  t3.update({ text: "", focus: 0, anchor: 0, offset: 0 });
  t3.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "gua2", caret: 4 }],
  });
  t3.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }, { type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    t3.update({ text: "gua2", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.equal(t3.hostCursor().available, false);
  assert.deepEqual(
    t3.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t3.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 4. Commit and next preedit arriving together in one snapshot preserve pre-preedit charBefore.
  const t4 = new SurroundingTracker();
  t4.update({ text: "", focus: 0, anchor: 0, offset: 0 });
  t4.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  t4.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "-", caret: 1 }],
  });
  assert.deepEqual(
    t4.update({ text: "guá -", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t4.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 5. Commit with unknown baseline confirms matching suffix and disarms on mismatch.
  const t5 = new SurroundingTracker();
  t5.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    t5.update({ text: "hi guá ", focus: 7, anchor: 7, offset: 0 }),
    { disarm: false },
  );
  assert.equal(t5.hostCursor().available, true);

  t5.clear();
  t5.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    t5.update({ text: "other ", focus: 6, anchor: 6, offset: 0 }),
    { disarm: true },
  );
});

test("SurroundingTracker ignores late preedit echoes while composing and expires old echoes on fresh compositions", () => {
  // 1. No pending writes: lagging preedit echoes (forward and after Backspace) do not disarm.
  const t1 = new SurroundingTracker();
  t1.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 });
  t1.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "t", caret: 1 }],
  });
  t1.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ta", caret: 2 }],
  });
  assert.deepEqual(
    t1.update({ text: "guá t", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    t1.update({ text: "guá ta", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t1.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });
  // Backspace shrinks preedit before the prior "ta" snapshot finishes arriving.
  t1.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "t", caret: 1 }],
  });
  assert.deepEqual(
    t1.update({ text: "guá ta", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t1.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 2a. Unconfirmed clearPreedit + commit followed by composing: commit confirmation keeps live echoes.
  const t2a = new SurroundingTracker();
  t2a.update({ text: "", focus: 0, anchor: 0, offset: 0 });
  t2a.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }, { type: "commit", text: "guá " }],
  });
  t2a.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "t", caret: 1 }],
  });
  t2a.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ta", caret: 2 }],
  });
  assert.deepEqual(
    t2a.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    t2a.update({ text: "guá t", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    t2a.update({ text: "guá ta", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t2a.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 2b. Late echo before commit, combined commit+preedit confirmation (Case A), then another late echo.
  const t2b = new SurroundingTracker();
  t2b.update({ text: "", focus: 0, anchor: 0, offset: 0 });
  t2b.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }, { type: "commit", text: "guá " }],
  });
  t2b.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "t", caret: 1 }],
  });
  t2b.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ta", caret: 2 }],
  });
  assert.deepEqual(
    t2b.update({ text: "guá t", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    t2b.update({ text: "guá ta", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t2b.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });
  t2b.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "tai", caret: 3 }],
  });
  assert.deepEqual(
    t2b.update({ text: "guá ta", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(t2b.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 3. Fresh composition with no pending writes clears echoes from an earlier cancelled word.
  const t3 = new SurroundingTracker();
  t3.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 });
  t3.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ab", caret: 2 }],
  });
  t3.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }],
  });
  t3.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "c", caret: 1 }],
  });
  assert.deepEqual(
    t3.update({ text: "guá ab", focus: 6, anchor: 6, offset: 0 }),
    { disarm: true },
  );
});

test("splitPostKeyCalls defers deleteSurroundingText and later calls after clearComposition only when handled", () => {
  /** @type {import("../chromeos/calls.js").ImeCall[]} */
  const composingSwap = [
    ["clearComposition", { contextID: 7 }],
    [
      "deleteSurroundingText",
      { engineID: "taigi", contextID: 7, offset: -1, length: 1 },
    ],
    ["commitText", { contextID: 7, text: "好" }],
    [
      "setCandidateWindowProperties",
      { engineID: "taigi", properties: { visible: false } },
    ],
  ];

  // Idle swap without clearComposition stays in `before`.
  /** @type {import("../chromeos/calls.js").ImeCall[]} */
  const idleSwap = composingSwap.slice(1, 3);
  assert.deepEqual(splitPostKeyCalls(idleSwap, true), {
    before: idleSwap,
    after: [],
  });

  // Handled composing swap splits at deleteSurroundingText.
  assert.deepEqual(splitPostKeyCalls(composingSwap, true), {
    before: [composingSwap[0]],
    after: composingSwap.slice(1),
  });

  // Unhandled replies (e.g. Ctrl+A CommitThenPassThrough) MUST NOT split.
  assert.deepEqual(splitPostKeyCalls(composingSwap, false), {
    before: composingSwap,
    after: [],
  });
});

test("SurroundingTracker buffers unknown-baseline preedit echoes until the first commit confirms", () => {
  const tracker = new SurroundingTracker();
  for (const [text, caret] of [
    ["g", 1],
    ["gu", 2],
    ["gua", 3],
    ["guá", 3],
  ]) {
    tracker.noteReply({
      handled: true,
      emits: [{ type: "preedit", text: String(text), caret: Number(caret) }],
    });
  }

  // Lagged "g" arrives while still composing with no baseline yet.
  assert.deepEqual(
    tracker.update({ text: "g", focus: 1, anchor: 1, offset: 0 }),
    { disarm: false },
  );
  assert.equal(tracker.hostCursor().available, false);

  tracker.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }, { type: "commit", text: "guá " }],
  });

  // Lagged preedit echoes arriving after commit do not disarm.
  for (const text of ["gu", "gua", "guá"]) {
    assert.deepEqual(
      tracker.update({
        text,
        focus: text.length,
        anchor: text.length,
        offset: 0,
      }),
      { disarm: false },
    );
    assert.equal(tracker.hostCursor().available, false);
  }

  // Real commit confirmation establishes the cursor cleanly.
  assert.deepEqual(
    tracker.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(tracker.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: " ",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // Negative guard: unrelated snapshot after unknown-baseline commit still disarms.
  const tNeg = new SurroundingTracker();
  tNeg.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "guá", caret: 3 }],
  });
  tNeg.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }, { type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    tNeg.update({ text: "other ", focus: 6, anchor: 6, offset: 0 }),
    { disarm: true },
  );
});

test("SurroundingTracker prefers expectedBaseCaret, detects same-offset edits, filters idle stale echoes, invalidates unhandled keys, and promotes own trailing NBSP", () => {
  // 1. expectedBaseCaret wins when a client omits preedit matching document text before caret.
  const baseFirst = new SurroundingTracker();
  baseFirst.update({ text: "ab", focus: 2, anchor: 2, offset: 0 });
  baseFirst.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ab", caret: 2 }],
  });
  assert.deepEqual(
    baseFirst.update({ text: "ab", focus: 2, anchor: 2, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(baseFirst.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: "b",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // When preeditUtf16Caret is 0 and client includes preedit at focus, still strip it.
  const caretZero = new SurroundingTracker();
  caretZero.update({ text: "x", focus: 1, anchor: 1, offset: 0 });
  caretZero.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ab", caret: 0 }],
  });
  assert.deepEqual(
    caretZero.update({ text: "xab", focus: 1, anchor: 1, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(caretZero.hostCursor(), {
    available: true,
    hasSelection: false,
    charBefore: "x",
    charAfter: "",
    canDeleteSurrounding: true,
  });

  // 2. Composing branch disarms when charBefore or charAfter changes at the same cleanAbsCaret.
  const sameOffset = new SurroundingTracker();
  sameOffset.update({ text: "我,", focus: 1, anchor: 1, offset: 0 });
  sameOffset.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "a", caret: 1 }],
  });
  assert.deepEqual(
    sameOffset.update({ text: "你a,", focus: 2, anchor: 2, offset: 0 }),
    { disarm: true },
  );
  assert.equal(sameOffset.hostCursor().charBefore, "你");

  // 3. Idle branch filters stalePreeditEchoes after Escape/Backspace-to-empty.
  const idleEcho = new SurroundingTracker();
  idleEcho.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 });
  idleEcho.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "ab", caret: 2 }],
  });
  idleEcho.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }],
  });
  assert.deepEqual(
    idleEcho.update({ text: "guá ab", focus: 6, anchor: 6, offset: 0 }),
    { disarm: false },
  );
  assert.equal(idleEcho.hostCursor().charBefore, " ");

  // 4. Non-modifier unhandled keydown invalidates cached cursor; modifier key does not.
  const unhandled = new SurroundingTracker();
  unhandled.update({ text: "我", focus: 1, anchor: 1, offset: 0 });
  unhandled.noteUnhandledKey(
    /** @type {chrome.input.ime.KeyboardEvent} */ ({
      type: "keydown",
      key: "Shift",
      code: "ShiftLeft",
    }),
  );
  assert.equal(unhandled.hostCursor().available, true);
  unhandled.noteUnhandledKey(
    /** @type {chrome.input.ime.KeyboardEvent} */ ({
      type: "keydown",
      key: " ",
      code: "Space",
    }),
  );
  assert.equal(unhandled.hostCursor().available, false);

  // 5. Own trailing space normalized to NBSP confirms and promotes back to " "; foreign NBSP stays strict.
  const nbsp = new SurroundingTracker();
  nbsp.update({ text: "", focus: 0, anchor: 0, offset: 0 });
  nbsp.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    nbsp.update({ text: "guá\u00a0", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.equal(nbsp.hostCursor().charBefore, " ");

  // Selection clears ownTrailingSpaceCaret and reports hasSelection=true.
  assert.deepEqual(
    nbsp.update({ text: "guá\u00a0", focus: 4, anchor: 3, offset: 0 }),
    { disarm: true },
  );
  assert.equal(nbsp.hostCursor().hasSelection, true);
  nbsp.update({ text: "guá\u00a0", focus: 4, anchor: 4, offset: 0 });
  assert.equal(nbsp.hostCursor().charBefore, "\u00a0");

  // 6. noteUnhandledKey keeps absCaret so a following caret jump still disarms.
  const jumpAfterUnhandled = new SurroundingTracker();
  jumpAfterUnhandled.update({
    text: "foo bar guá ",
    focus: 12,
    anchor: 12,
    offset: 0,
  });
  jumpAfterUnhandled.noteUnhandledKey(
    /** @type {chrome.input.ime.KeyboardEvent} */ ({
      type: "keydown",
      key: "AudioVolumeUp",
      code: "AudioVolumeUp",
    }),
  );
  assert.equal(jumpAfterUnhandled.hostCursor().available, false);
  assert.deepEqual(
    jumpAfterUnhandled.update({
      text: "foo bar guá ",
      focus: 4,
      anchor: 4,
      offset: 0,
    }),
    { disarm: true },
  );

  // 7. Contenteditable turning own trailing NBSP back into ASCII space on
  // composition start does not falsely disarm.
  const nbspToSpace = new SurroundingTracker();
  nbspToSpace.update({ text: "", focus: 0, anchor: 0, offset: 0 });
  nbspToSpace.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    nbspToSpace.update({ text: "guá\u00a0", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  nbspToSpace.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "-", caret: 1 }],
  });
  assert.deepEqual(
    nbspToSpace.update({ text: "guá -", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.equal(nbspToSpace.hostCursor().charBefore, " ");

  // 8. Clean post-Escape snapshot clears stalePreeditEchoes so typing real "a" is not ignored.
  const escapeThenType = new SurroundingTracker();
  escapeThenType.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 });
  escapeThenType.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "a", caret: 1 }],
  });
  escapeThenType.noteReply({
    handled: true,
    emits: [{ type: "clearPreedit" }],
  });
  assert.deepEqual(
    escapeThenType.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    escapeThenType.update({ text: "guá a", focus: 5, anchor: 5, offset: 0 }),
    { disarm: true },
  );
  assert.equal(escapeThenType.hostCursor().available, true);
  assert.equal(escapeThenType.hostCursor().charBefore, "a");
});

test("SurroundingTracker tolerates Slate zero-width sentinel removal and preserves BOM guard", () => {
  // 1. Empty Slate Case B commit: `\uFEFF` removed on commit shifts expectedCaret by -1.
  const slateCaseB = new SurroundingTracker();
  slateCaseB.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  slateCaseB.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "gua2", caret: 4 }],
  });
  slateCaseB.update({ text: "\uFEFFgua2", focus: 5, anchor: 5, offset: 0 });
  slateCaseB.noteReply({
    handled: true,
    emits: [
      { type: "clearPreedit" },
      { type: "commit", text: "guá " },
      { type: "deleteSurrounding", offset: -1, count: 1 },
    ],
  });
  // First pending write confirms with sentinel removed -> shifts remaining delete expectedCaret 4 -> 3.
  assert.deepEqual(
    slateCaseB.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    slateCaseB.update({ text: "guá", focus: 3, anchor: 3, offset: 0 }),
    { disarm: false },
  );
  assert.equal(slateCaseB.hostCursor().charBefore, "á");

  // 2. Case A: Slate commit + next preedit arriving in one snapshot.
  const slateCaseA = new SurroundingTracker();
  slateCaseA.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  slateCaseA.noteReply({
    handled: true,
    emits: [
      { type: "commit", text: "guá " },
      { type: "preedit", text: "-", caret: 1 },
    ],
  });
  assert.deepEqual(
    slateCaseA.update({ text: "guá -", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.equal(slateCaseA.hostCursor().available, true);
  assert.equal(slateCaseA.hostCursor().charBefore, " ");

  // 3. Non-Slate BOM kept immediately before committedText still disarms.
  const nonSlateBom = new SurroundingTracker();
  nonSlateBom.update({
    text: "\uFEFF\uFEFF",
    focus: 2,
    anchor: 2,
    offset: 0,
  });
  nonSlateBom.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "a" }],
  });
  assert.deepEqual(
    nonSlateBom.update({ text: "\uFEFFa", focus: 2, anchor: 2, offset: 0 }),
    { disarm: true },
  );

  // 4. Slate `\uFEFF` removal combined with trailing `\u00A0` promotion.
  const slateNbsp = new SurroundingTracker();
  slateNbsp.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  slateNbsp.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    slateNbsp.update({ text: "guá\u00a0", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.equal(slateNbsp.hostCursor().charBefore, " ");

  // 5. Coalesced writes after `\uFEFF` propagate sentinelAbsIndex to later entries.
  const coalescedPunct = new SurroundingTracker();
  coalescedPunct.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  coalescedPunct.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  coalescedPunct.noteReply({
    handled: true,
    emits: [
      { type: "deleteSurrounding", offset: -1, count: 1 },
      { type: "commit", text: ", " },
    ],
  });
  assert.deepEqual(
    coalescedPunct.update({ text: "guá, ", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.equal(coalescedPunct.ownTrailingSpaceCaret, 5);

  const coalescedTwoWords = new SurroundingTracker();
  coalescedTwoWords.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  coalescedTwoWords.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  coalescedTwoWords.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "lí " }],
  });
  assert.deepEqual(
    coalescedTwoWords.update({
      text: "guá lí ",
      focus: 7,
      anchor: 7,
      offset: 0,
    }),
    { disarm: false },
  );

  const coalescedCaseA = new SurroundingTracker();
  coalescedCaseA.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  coalescedCaseA.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  coalescedCaseA.noteReply({
    handled: true,
    emits: [
      { type: "deleteSurrounding", offset: -1, count: 1 },
      { type: "commit", text: "--ah " },
      { type: "preedit", text: "a", caret: 1 },
    ],
  });
  assert.deepEqual(
    coalescedCaseA.update({
      text: "guá--ah a",
      focus: 9,
      anchor: 9,
      offset: 0,
    }),
    { disarm: false },
  );
  assert.equal(coalescedCaseA.hostCursor().charBefore, " ");

  // 6. Two-step idle sentinel removal (`\uFEFFguá ` exact, then `guá ` shifted).
  const twoStepIdle = new SurroundingTracker();
  twoStepIdle.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  twoStepIdle.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    twoStepIdle.update({ text: "\uFEFFguá ", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    twoStepIdle.update({ text: "guá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: false },
  );
  assert.equal(twoStepIdle.ownTrailingSpaceCaret, 4);
  assert.equal(twoStepIdle.hostCursor().charBefore, " ");

  // Two-step idle sentinel removal with own NBSP.
  const twoStepIdleNbsp = new SurroundingTracker();
  twoStepIdleNbsp.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  twoStepIdleNbsp.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    twoStepIdleNbsp.update({
      text: "\uFEFFguá\u00a0",
      focus: 5,
      anchor: 5,
      offset: 0,
    }),
    { disarm: false },
  );
  assert.deepEqual(
    twoStepIdleNbsp.update({
      text: "guá\u00a0",
      focus: 4,
      anchor: 4,
      offset: 0,
    }),
    { disarm: false },
  );
  assert.equal(twoStepIdleNbsp.ownTrailingSpaceCaret, 4);
  assert.equal(twoStepIdleNbsp.hostCursor().charBefore, " ");

  // Non-Slate BOM kept while caret moves left still disarms.
  const bomLeftArrow = new SurroundingTracker();
  bomLeftArrow.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  bomLeftArrow.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    bomLeftArrow.update({ text: "\uFEFFguá ", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.deepEqual(
    bomLeftArrow.update({ text: "\uFEFFguá ", focus: 4, anchor: 4, offset: 0 }),
    { disarm: true },
  );

  // 7. Two-step composing sentinel removal with 1-unit preedit, plus foreign-edit control.
  const twoStepComposing = new SurroundingTracker();
  twoStepComposing.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  twoStepComposing.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    twoStepComposing.update({
      text: "\uFEFFguá ",
      focus: 5,
      anchor: 5,
      offset: 0,
    }),
    { disarm: false },
  );
  twoStepComposing.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "-", caret: 1 }],
  });
  assert.deepEqual(
    twoStepComposing.update({ text: "guá -", focus: 5, anchor: 5, offset: 0 }),
    { disarm: false },
  );
  assert.equal(twoStepComposing.ownTrailingSpaceCaret, 4);
  assert.equal(twoStepComposing.hostCursor().charBefore, " ");

  const twoStepForeignEdit = new SurroundingTracker();
  twoStepForeignEdit.update({ text: "\uFEFF", focus: 1, anchor: 1, offset: 0 });
  twoStepForeignEdit.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  assert.deepEqual(
    twoStepForeignEdit.update({
      text: "\uFEFFguá ",
      focus: 5,
      anchor: 5,
      offset: 0,
    }),
    { disarm: false },
  );
  twoStepForeignEdit.noteReply({
    handled: true,
    emits: [{ type: "preedit", text: "-", caret: 1 }],
  });
  assert.deepEqual(
    twoStepForeignEdit.update({
      text: "Xguá -",
      focus: 6,
      anchor: 6,
      offset: 0,
    }),
    { disarm: true },
  );

  // 8. Coalesced 1-unit commit after delete rejects false `"exact"` when sentinel is gone.
  const coalescedFullWidthComma = new SurroundingTracker();
  coalescedFullWidthComma.update({
    text: "\uFEFF",
    focus: 1,
    anchor: 1,
    offset: 0,
  });
  coalescedFullWidthComma.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  coalescedFullWidthComma.noteReply({
    handled: true,
    emits: [
      { type: "deleteSurrounding", offset: -1, count: 1 },
      { type: "commit", text: "，" },
    ],
  });
  assert.deepEqual(
    coalescedFullWidthComma.update({
      text: "guá，",
      focus: 4,
      anchor: 4,
      offset: 0,
    }),
    { disarm: false },
  );
  assert.equal(coalescedFullWidthComma.hostCursor().available, true);

  // Real BOM still present matches `"exact"` cleanly.
  const coalescedFullWidthCommaBom = new SurroundingTracker();
  coalescedFullWidthCommaBom.update({
    text: "\uFEFF",
    focus: 1,
    anchor: 1,
    offset: 0,
  });
  coalescedFullWidthCommaBom.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "guá " }],
  });
  coalescedFullWidthCommaBom.noteReply({
    handled: true,
    emits: [
      { type: "deleteSurrounding", offset: -1, count: 1 },
      { type: "commit", text: "，" },
    ],
  });
  assert.deepEqual(
    coalescedFullWidthCommaBom.update({
      text: "\uFEFFguá，",
      focus: 5,
      anchor: 5,
      offset: 0,
    }),
    { disarm: false },
  );
  assert.equal(coalescedFullWidthCommaBom.hostCursor().available, true);

  // 9. Two coalesced 1-unit commits reject false `"exact"` when sentinel is gone.
  const coalescedOneUnitCommits = new SurroundingTracker();
  coalescedOneUnitCommits.update({
    text: "\uFEFF",
    focus: 1,
    anchor: 1,
    offset: 0,
  });
  coalescedOneUnitCommits.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "我" }],
  });
  coalescedOneUnitCommits.noteReply({
    handled: true,
    emits: [{ type: "commit", text: "我" }],
  });
  assert.deepEqual(
    coalescedOneUnitCommits.update({
      text: "我我",
      focus: 2,
      anchor: 2,
      offset: 0,
    }),
    { disarm: false },
  );
  assert.equal(coalescedOneUnitCommits.hostCursor().available, true);
});
