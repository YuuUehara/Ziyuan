import test from "node:test";
import assert from "node:assert/strict";
import {
  fallbackMaterialAdvice,
  fallbackParseAssociations,
  mountMaterialsPanel,
} from "./materials-panel.mjs";

function makeFakeDom() {
  const byId = new Map();
  const makeNode = (tag) => {
    const listeners = new Map();
    const attrs = new Map();
    const node = {
      tagName: tag.toUpperCase(),
      id: "",
      className: "",
      textContent: "",
      value: "",
      hidden: false,
      dataset: {},
      children: [],
      classList: { toggle() {} },
      setAttribute(k, v) { attrs.set(k, String(v)); },
      getAttribute(k) { return attrs.get(k); },
      append(...items) { this.children.push(...items); },
      prepend(item) { this.children.unshift(item); },
      replaceChildren(...items) { this.children = [...items]; },
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, []);
        listeners.get(type).push(fn);
      },
      async trigger(type, event = {}) {
        for (const fn of listeners.get(type) || []) await fn(event);
      },
      querySelector() { return null; },
      querySelectorAll() { return []; },
    };
    return node;
  };
  const doc = {
    createElement: makeNode,
    getElementById(id) { return byId.get(id) || null; },
    querySelectorAll() { return []; },
  };
  for (const id of [
    "materials-status",
    "materials-save-state",
    "materials-session-state",
    "materials-validate-state",
    "materials-restore",
    "materials-discard",
    "materials-issues",
    "materials-validate",
    "materials-save",
    "materials-prepare",
    "materials-approve-context",
    "materials-associations",
    "text-n2b-hints",
    "text-materials-editor",
    "n2b-refresh",
    "n2b-assoc-state",
  ]) {
    const n = makeNode("div");
    n.id = id;
    byId.set(id, n);
  }
  return { doc, byId };
}

test("materials-panel helpers produce actionable advice and parse associations", () => {
  assert.match(fallbackMaterialAdvice("修订冲突"), /导出备份/);
  assert.match(fallbackMaterialAdvice("尚无本地资料草稿"), /准备生产资料/);
  const map = new Map([
    ["p1", { persons: "a, b", targets: "c", speaker: "narration" }],
    ["p2", { persons: "", targets: "", speaker: "alice" }],
  ]);
  const parsed = fallbackParseAssociations(map);
  assert.equal(parsed.length, 2);
  assert.deepEqual(parsed[0].speaker, { kind: "narration" });
  assert.deepEqual(parsed[1].speaker, { kind: "person", person_id: "alice" });
});

test("materials-panel controller loads, validates, prepares, and renders N2B hints", async () => {
  const { doc, byId } = makeFakeDom();
  const fakeEditor = {
    beginReceive() { return 1; },
    update() {},
    recovery() { return null; },
    modelState() { return { revision: "abcdef1234567890", dirty: false }; },
    previewState() {
      return {
        workspace_id: "ws-1",
        project_id: "proj-1",
        revision: "rev-1",
        material: { persons: [{ person_id: "p1", name: "林黛玉" }], terms: [] },
      };
    },
  };
  let reloaded = 0;
  const api = async (path) => {
    if (path.includes("/materials/validate")) return { issues: [] };
    if (path.includes("/materials/prepare")) return { bytes: 256 };
    if (path.includes("/context/approve")) return { version: 3 };
    if (path.includes("/materials/preview")) {
      return { report: { applicable: { terms: [{ term_id: "t1", paragraphs: ["p-1"] }], persons: [] } } };
    }
    if (path.includes("/materials")) {
      return { workspace_id: "ws-1", draft: { revision: "rev-1", material: { persons: [], terms: [] } } };
    }
    throw new Error("unexpected " + path);
  };
  const ctrl = mountMaterialsPanel({
    doc,
    win: { confirm: () => true, prompt: () => "", sessionStorage: {}, navigator: { clipboard: { writeText: async () => {} } } },
    getById: (id) => byId.get(id),
    api,
    isAuthed: () => true,
    isViewer: () => false,
    getProjectId: () => "proj-1",
    getProject: () => ({ project: { source_language: "ja" } }),
    getBlockId: () => "blk-1",
    getBlock: () => ({ source: { paragraphs: [{ id: "p-1", text: "春" }] } }),
    getPickedParagraph: () => "p-1",
    formatLocation: (id) => `段${id}`,
    decodeImportedText: async () => ({ text: "" }),
    onNavigate: () => {},
    onInlineGlossary: () => {},
    onReloadProject: async () => { reloaded += 1; },
    loadMaterialsEditorMod: async () => ({ mountMaterialEditor: () => fakeEditor }),
    loadMaterialsCollabMod: async () => ({}),
  });

  await ctrl.loadMaterialsView();
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(byId.get("materials-save-state").textContent, "服务器：已载入");

  await byId.get("materials-validate").trigger("click");
  assert.equal(byId.get("materials-validate-state").textContent, "校验：通过（非批准）");

  await byId.get("materials-prepare").trigger("click");
  assert.match(byId.get("materials-status").textContent, /256 字节/);

  await byId.get("materials-approve-context").trigger("click");
  assert.equal(reloaded, 1);
  assert.equal(byId.get("materials-save-state").textContent, "服务器：已批准 v3");

  await ctrl.renderN2bHints();
  assert.equal(byId.get("text-n2b-hints").children.length, 1);
});
