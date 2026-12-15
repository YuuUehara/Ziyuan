import test from "node:test";
import assert from "node:assert/strict";
import { createTextActionDispatcher } from "./text-actions.mjs";

function makeHarness(overrides = {}) {
  const byId = new Map();
  const makeEl = () => ({
    value: "",
    textContent: "",
    error: false,
    classList: {
      toggle(name, on) {
        if (name === "error") this._el.error = !!on;
      },
    },
    scrollIntoView() {},
  });
  const $ = (id) => {
    if (!byId.has(id)) {
      const el = makeEl();
      el.classList._el = el;
      byId.set(id, el);
    }
    return byId.get(id);
  };
  const calls = [];
  const tabs = [];
  const savedZhupi = [];
  let reloaded = 0;
  let versionsLoaded = 0;
  const disp = createTextActionDispatcher({
    $,
    api: async (path, body) => {
      calls.push([path, body]);
      if (path.endsWith("/context/approve")) return { version: 3 };
      if (path.endsWith("/issue")) return { tasks: [12] };
      if (path.endsWith("/finalize")) return { translation_hash: "abcdef1234567890" };
      return { ok: true };
    },
    isAuthed: () => true,
    isViewer: () => false,
    getBlock: () => ({ project: "proj-1", block: "c0001-b0001" }),
    getMemoryRef: () => null,
    formatLocation: (id) => `位置:${id}`,
    selectWorkspaceTab: (tab) => tabs.push(tab),
    promptAction: () => "需要重写语气",
    loadTextProject: async () => {
      reloaded += 1;
    },
    loadTextVersions: () => {
      versionsLoaded += 1;
    },
    onZhupiSaved: (p) => savedZhupi.push(p),
    ...overrides,
  });
  return { $, disp, calls, tabs, savedZhupi, stats: () => ({ reloaded, versionsLoaded }) };
}

test("text-actions blocks viewer writes and validates empty zhupi / reopen reasons", async () => {
  const viewerH = makeHarness({ isViewer: () => true });
  assert.equal(await viewerH.disp.onTextAction("translate"), false);
  assert.equal(viewerH.calls.length, 0);

  const h = makeHarness({ promptAction: () => "   " });
  h.$("text-zhupi-para").value = "c0001-p0001";
  h.$("text-zhupi-input").value = "   ";
  assert.equal(await h.disp.onTextAction("zhupi-save"), false);
  assert.match(h.$("text-action-result").textContent, /朱批为空/);
  assert.equal(h.$("text-action-result").error, true);

  assert.equal(await h.disp.onTextAction("reopen"), false);
  assert.match(h.$("text-action-result").textContent, /退回须写明理由/);
  assert.equal(h.calls.length, 0);
});

test("text-actions enforces memory reference preview guard before translate/revise", async () => {
  let previewed = 0;
  let resetKind = null;
  const h1 = makeHarness({
    getMemoryRef: () => ({
      hasPending: () => true,
      getSelectionCount: () => 0,
    }),
  });
  assert.equal(await h1.disp.onTextAction("translate"), false);
  assert.deepEqual(h1.tabs, ["materials"]);
  assert.match(h1.$("text-action-result").textContent, /已有保存的参考确认/);

  const h2 = makeHarness({
    getMemoryRef: () => ({
      hasPending: () => false,
      getSelectionCount: () => 2,
      getReferenceKind: () => "translate",
      resetForKindMismatch: (k) => {
        resetKind = k;
      },
      triggerPreview: () => {
        previewed += 1;
      },
    }),
  });
  assert.equal(await h2.disp.onTextAction("translate"), false);
  assert.equal(previewed, 1);
  assert.equal(await h2.disp.onTextAction("revise"), false);
  assert.equal(resetKind, "revise");
  assert.equal(h2.calls.length, 0);
});

test("text-actions dispatches zhupi, context-approve, translate, finalize, and reopen", async () => {
  const h = makeHarness();
  h.$("text-zhupi-para").value = "c0001-p0001";
  h.$("text-zhupi-input").value = "语气放缓";
  assert.equal(await h.disp.onTextAction("zhupi-save"), true);
  assert.deepEqual(h.savedZhupi, ["c0001-p0001"]);
  assert.match(h.$("text-action-result").textContent, /已记下位置:c0001-p0001的朱批/);

  assert.equal(await h.disp.onTextAction("context-approve"), true);
  assert.match(h.$("text-action-result").textContent, /v3/);

  assert.equal(await h.disp.onTextAction("translate"), true);
  assert.match(h.$("text-action-result").textContent, /#12/);

  assert.equal(await h.disp.onTextAction("finalize"), true);
  assert.match(h.$("text-action-result").textContent, /abcdef123456/);

  assert.equal(await h.disp.onTextAction("reopen"), true);
  assert.deepEqual(h.calls.at(-1), [
    "/text/proj-1/blocks/c0001-b0001/reopen",
    { reason: "需要重写语气" },
  ]);
  assert.deepEqual(h.stats(), { reloaded: 5, versionsLoaded: 5 });
});
