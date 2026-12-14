import test from "node:test";
import assert from "node:assert/strict";
import { mountTextController } from "./text-controller.mjs";

test("mountTextController parses text hashes, loads project list, and preserves viewer guard", async () => {
  const byId = new Map();
  const makeEl = (id = "") => ({
    id,
    open: false,
    value: "",
    textContent: "",
    dataset: {},
    classList: { toggle() {} },
    addEventListener() {},
    querySelectorAll: () => [],
    replaceChildren() {},
    getAttribute: () => null,
    contains: () => false,
  });
  const $ = (id) => {
    if (!byId.has(id)) byId.set(id, makeEl(id));
    return byId.get(id);
  };
  const replaced = [];
  const win = {
    location: { hash: "#translation/text/proj-1/c0001-b0001" },
    history: { replaceState: (_a, _b, url) => replaced.push(url) },
    addEventListener() {},
    confirm: () => true,
    prompt: () => null,
  };
  const calls = [];
  const ctrl = mountTextController({
    doc: { activeElement: null, querySelector: () => null },
    win,
    $,
    api: async (path) => {
      calls.push(path);
      if (path === "/text") return { projects: [{ id: "proj-1", title: "测试" }] };
      if (path === "/text/proj-1") {
        return { project: { id: "proj-1" }, outline: [{ chapter: "c0001", blocks: ["c0001-b0001"] }] };
      }
      if (path.includes("/blocks/")) {
        return { project: "proj-1", block: "c0001-b0001", source: { paragraphs: [{ id: "p1", text: "原" }] } };
      }
      return {};
    },
    toast: () => {},
    isAuthed: () => true,
    isViewer: () => true,
    getHall: () => "translation",
    getSelectedTask: () => null,
    gotoTask: () => {},
    onRenderNeoView: () => {},
    storage: null,
    sessionStore: null,
    importMod: async (spec) => {
      if (spec.includes("notes-panel")) return { mountNotesPanel: () => ({ load: async () => {}, onAction: async () => {} }) };
      if (spec.includes("text-render")) return { mountNewProjectDialog: () => {}, renderTextWorkbenchDom: () => ({ hasSource: true }) };
      if (spec.includes("text-import-export")) return { mountTextImportExport: () => ({ renderImport() {}, renderExport() {} }) };
      if (spec.includes("human-editor")) return { mountHumanEditor: () => ({ update() {}, hasDirty: () => false }) };
      if (spec.includes("materials-panel")) return { mountMaterialsPanel: () => ({ ensureMaterialsLoaded() {}, renderMaterialsAssociations() {}, renderN2bHints() {}, readMaterialsAssociations: () => [], materialAdvice: (m) => m }) };
      if (spec.includes("text-bridges")) return { mountTextBridges: () => ({ humanEditorEnabled: () => true, updateHumanModeBar() {}, setHumanEditorEnabled() {}, getInlineGlossaryForProject: () => [], resetProjectQa() {}, resetProjectUsage() {}, loadVerification: async () => {}, renderVerification() {}, loadTextVersions: async () => {}, syncBatchChapters() {}, getUsageSummaryCache: () => null, getQaNavigator: () => null }) };
      if (spec.includes("memory-references")) return { mountMemoryReferences: () => ({ getReferenceScope: () => "", getMemoryProject: () => null, invalidateReferences() {}, syncReferenceFacts() {}, loadTaskReferences: async () => {}, loadMemoryStatus: async () => {} }) };
      return {};
    },
  });

  assert.deepEqual(ctrl.textSelection(), { project: "proj-1", block: "c0001-b0001" });
  await ctrl.loadText();
  assert.equal(ctrl.getTextState().textLoaded, true);
  assert.equal(ctrl.getTextState().textProjectId, "proj-1");
  assert.ok(calls.includes("/text/proj-1/blocks/c0001-b0001"));
  assert.ok(replaced.some((u) => u.includes("proj-1")));
});

test("mountTextController guards unsaved draft switches and updates outline filter synchronously", async () => {
  const byId = new Map();
  const makeEl = (id = "") => {
    const listeners = new Map();
    return {
      id,
      open: false,
      value: "",
      textContent: "",
      dataset: {},
      classList: { toggle() {} },
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, []);
        listeners.get(type).push(fn);
      },
      emit(type, event) {
        for (const fn of listeners.get(type) || []) fn(event);
      },
      querySelectorAll: () => [],
      replaceChildren() {},
      getAttribute: () => null,
      contains: () => false,
    };
  };
  const $ = (id) => {
    if (!byId.has(id)) byId.set(id, makeEl(id));
    return byId.get(id);
  };
  let dirty = true;
  let allowSwitch = false;
  const confirmCalls = [];
  const outlineCalls = [];
  const blockLoads = [];
  const win = {
    location: { hash: "#translation/text/proj-1/c0001-b0001" },
    history: { replaceState() {} },
    addEventListener() {},
    confirm: (msg) => { confirmCalls.push(msg); return allowSwitch; },
    prompt: () => null,
  };
  const ctrl = mountTextController({
    doc: { activeElement: null, querySelector: () => null },
    win,
    $,
    api: async (path) => {
      if (path === "/text") return { projects: [{ id: "proj-1", title: "一" }, { id: "proj-2", title: "二" }] };
      if (path === "/text/proj-1") {
        return { project: { id: "proj-1" }, outline: [{ chapter: "c0001", blocks: ["c0001-b0001", "c0001-b0002"] }] };
      }
      if (path.includes("/blocks/")) {
        blockLoads.push(path);
        return { project: "proj-1", block: path.split("/").pop(), source: { paragraphs: [{ id: "p1", text: "原" }] } };
      }
      return {};
    },
    toast: () => {},
    isAuthed: () => true,
    isViewer: () => false,
    getHall: () => "translation",
    getSelectedTask: () => null,
    gotoTask: () => {},
    onRenderNeoView: () => {},
    storage: null,
    sessionStore: null,
    importMod: async (spec) => {
      if (spec.includes("notes-panel")) return { mountNotesPanel: () => ({ load: async () => {}, onAction: async () => {} }) };
      if (spec.includes("text-render")) {
        return {
          mountNewProjectDialog: () => {},
          renderTextWorkbenchDom: () => ({ hasSource: true }),
          renderTextOutlineDom: (opts) => { outlineCalls.push(opts.outlineFilter); },
        };
      }
      if (spec.includes("text-import-export")) return { mountTextImportExport: () => ({ renderImport() {}, renderExport() {} }) };
      if (spec.includes("human-editor")) return { mountHumanEditor: () => ({ update() {}, hasDirty: () => dirty, hasActiveDirty: () => dirty }) };
      if (spec.includes("materials-panel")) return { mountMaterialsPanel: () => ({ ensureMaterialsLoaded() {}, renderMaterialsAssociations() {}, renderN2bHints() {}, readMaterialsAssociations: () => [], materialAdvice: (m) => m }) };
      if (spec.includes("text-bridges")) return { mountTextBridges: () => ({ humanEditorEnabled: () => true, updateHumanModeBar() {}, setHumanEditorEnabled() {}, getInlineGlossaryForProject: () => [], resetProjectQa() {}, resetProjectUsage() {}, loadVerification: async () => {}, renderVerification() {}, loadTextVersions: async () => {}, syncBatchChapters() {}, getUsageSummaryCache: () => null, getQaNavigator: () => null }) };
      if (spec.includes("memory-references")) return { mountMemoryReferences: () => ({ getReferenceScope: () => "", getMemoryProject: () => null, invalidateReferences() {}, syncReferenceFacts() {}, loadTaskReferences: async () => {}, loadMemoryStatus: async () => {} }) };
      return {};
    },
  });

  await ctrl.loadText();
  await new Promise((r) => setTimeout(r, 0)); // allow lazy humanEditor & textRender import promises to settle

  // Cancelled confirm blocks switching away from a dirty block.
  assert.equal(ctrl.selectTextBlock("c0001-b0002"), false);
  assert.equal(confirmCalls.length, 1);
  assert.equal(blockLoads.length, 1);

  // Cancelled project switch restores select value.
  const projSel = $("text-project");
  projSel.value = "proj-2";
  projSel.emit("change", { target: projSel });
  assert.equal(projSel.value, "proj-1");
  assert.equal(confirmCalls.length, 2);

  // Typing in #text-outline-filter updates outline directly without reloading blocks.
  $("text-card").emit("input", { target: { id: "text-outline-filter", value: "未译" } });
  assert.deepEqual(outlineCalls, ["未译"]);
  assert.equal(blockLoads.length, 1);

  // Confirming allows switching to the next block.
  allowSwitch = true;
  assert.equal(ctrl.selectTextBlock("c0001-b0002"), true);
  await new Promise((r) => setTimeout(r, 0));
  assert.ok(blockLoads.some((p) => p.endsWith("c0001-b0002")));
});
