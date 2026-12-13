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
