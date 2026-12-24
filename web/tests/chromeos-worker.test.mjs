import assert from "node:assert/strict";
import test from "node:test";
import {
  createWorkerLifecycle,
  SurroundingTracker,
} from "../chromeos/calls.js";

/** @param {Promise<unknown>} [started] */
function makeRig(started = Promise.resolve()) {
  /** @type {string[]} */
  const events = [];
  /** @type {Array<[string, boolean]>} */
  const handled = [];
  /** @type {Array<[string, unknown]>} */
  const errors = [];
  let failNextKey = false;
  const lifecycle = createWorkerLifecycle({
    started,
    surrounding: new SurroundingTracker(),
    isResetStorm: () => false,
    keepAlive: () => events.push("keepAlive"),
    letGo: () => events.push("letGo"),
    isTrapped: () => false,
    showModeInTray: (isActive) => events.push(`tray:${isActive}`),
    syncHostCursor: () => events.push("syncHostCursor"),
    beginSession: () => events.push("beginSession"),
    endSession: () => events.push("endSession"),
    focusLost: () => events.push("focusLost"),
    disarmAutoSpace: () => events.push("disarmAutoSpace"),
    handleKey: (keyData) => {
      if (failNextKey) {
        failNextKey = false;
        throw new Error("boom");
      }
      events.push(`key:${keyData.key}`);
      return { handled: true, afterCalls: [] };
    },
    runAfterCalls: async () => {
      events.push("afterCalls");
    },
    keyEventHandled: (id, isHandled) => handled.push([id, isHandled]),
    clickCandidate: (id) => events.push(`clickCandidate:${id}`),
    onError: (label, error) => errors.push([label, error]),
  });
  return {
    lifecycle,
    events,
    handled,
    errors,
    failNextKeyOnce() {
      failNextKey = true;
    },
  };
}

/** @param {number} contextID */
function ctx(contextID) {
  return /** @type {chrome.input.ime.InputContext} */ ({
    contextID,
    type: "text",
  });
}

test("onFocus(B) before onBlur(A) tears down A once and keeps B live", async () => {
  const rig = makeRig();
  rig.lifecycle.onFocus(ctx(1));
  await rig.lifecycle.drain();
  rig.events.length = 0;
  rig.lifecycle.onFocus(ctx(2));
  rig.lifecycle.onBlur(1);
  await rig.lifecycle.drain();

  assert.equal(rig.lifecycle.getContext()?.contextID, 2);
  assert.deepEqual(rig.events, [
    "endSession",
    "focusLost",
    "keepAlive",
    "beginSession",
  ]);
});

test("stale onKeyEvent and onCandidateClicked for an outdated contextID are rejected", async () => {
  const rig = makeRig();
  rig.lifecycle.onFocus(ctx(1));
  await rig.lifecycle.drain();
  rig.events.length = 0;

  // Queue a blur of context 1 ahead of a key that arrives after blur set latestContextID = null,
  // and also check a key/click arriving after focus moved without waiting for the queue.
  rig.lifecycle.onBlur(1);
  const key = /** @type {chrome.input.ime.KeyboardEvent} */ ({
    type: "keydown",
    key: "a",
  });
  rig.lifecycle.onKeyEvent(key, "req-after-blur");
  rig.lifecycle.onCandidateClicked(3);
  await rig.lifecycle.drain();

  // Also simulate a key arriving while context 1 is still live in the queue but onBlur(1)
  // already ran synchronously before the key's listener fired.
  rig.lifecycle.onFocus(ctx(2));
  await rig.lifecycle.drain();
  rig.events.length = 0;
  rig.lifecycle.enqueue("hold", () => Promise.resolve());
  rig.lifecycle.onBlur(2);
  rig.lifecycle.onKeyEvent(key, "req-stale-context");
  await rig.lifecycle.drain();

  assert.deepEqual(rig.handled, [
    ["req-after-blur", false],
    ["req-stale-context", false],
  ]);
  assert.ok(!rig.events.some((e) => e.startsWith("key:")));
  assert.ok(!rig.events.some((e) => e.startsWith("clickCandidate:")));
});

test("onDeactivated followed by onActivate while startup is pending stays active", async () => {
  /** @type {() => void} */
  let finishStart = () => {};
  const started = new Promise((resolve) => {
    finishStart = () => resolve(undefined);
  });
  const rig = makeRig(started);
  rig.lifecycle.onActivate();
  rig.lifecycle.onDeactivated();
  rig.lifecycle.onActivate();
  finishStart();
  await rig.lifecycle.drain();

  assert.equal(rig.lifecycle.isActive(), true);
  assert.equal(rig.events.at(-1), "tray:true");
  assert.ok(rig.events.indexOf("letGo") < rig.events.lastIndexOf("keepAlive"));
});

test("queue recovers after a thrown error and candidate click syncs host cursor first", async () => {
  const rig = makeRig();
  rig.lifecycle.onFocus(ctx(10));
  await rig.lifecycle.drain();
  rig.events.length = 0;

  rig.failNextKeyOnce();
  const key = /** @type {chrome.input.ime.KeyboardEvent} */ ({
    type: "keydown",
    key: "a",
  });
  rig.lifecycle.onKeyEvent(key, "req-1");
  rig.lifecycle.onCandidateClicked(2);
  await rig.lifecycle.drain();

  assert.deepEqual(rig.handled, [["req-1", false]]);
  assert.equal(rig.errors.length, 1);
  assert.deepEqual(rig.events, [
    "syncHostCursor",
    "syncHostCursor",
    "clickCandidate:2",
  ]);
});
