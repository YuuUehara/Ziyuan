import test from "node:test";
import assert from "node:assert/strict";
import {
  buildReferenceSnapshotNodes,
  mountMemoryReferences,
  renderMemoryHitsDom,
} from "./memory-references.mjs";

function makeFakeDom() {
  const byId = new Map();
  const makeNode = (tag) => {
    const listeners = new Map();
    const classes = new Set();
    const attrs = new Map();
    const node = {
      tagName: tag.toUpperCase(),
      id: "",
      className: "",
      textContent: "",
      value: "",
      disabled: false,
      checked: false,
      dataset: {},
      children: [],
      classList: {
        add(c) { classes.add(c); },
        remove(c) { classes.delete(c); },
        contains(c) { return classes.has(c); },
      },
      setAttribute(k, v) { attrs.set(k, String(v)); },
      getAttribute(k) { return attrs.get(k); },
      appendChild(c) {
        this.children.push(c);
        if (c.id) byId.set(c.id, c);
        return c;
      },
      prepend(c) {
        this.children.unshift(c);
        return c;
      },
      replaceChildren(...items) {
        this.children = [...items];
      },
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, []);
        listeners.get(type).push(fn);
      },
      dispatch(type, event) {
        for (const fn of listeners.get(type) || []) fn(event);
      },
      querySelector() { return null; },
      scrollIntoView() {},
    };
    return node;
  };
  const doc = {
    createElement: makeNode,
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
    getElementById(id) { return byId.get(id) || null; },
  };
  for (const id of [
    "reference-panel",
    "memory-hits",
    "memory-build",
    "memory-search",
    "memory-query",
    "memory-result",
    "memory-status",
    "memory-search-form",
    "task-reference-snapshot",
  ]) {
    const n = makeNode("div");
    n.id = id;
    byId.set(id, n);
  }
  return { doc, byId };
}

function collectText(node) {
  if (!node) return "";
  if (node.nodeType === 3) return node.textContent;
  return (node.textContent || "") + (node.children || []).map(collectText).join("");
}

test("memory-references builds pure DOM snapshots and search hits", () => {
  const { doc, byId } = makeFakeDom();
  const nodes = buildReferenceSnapshotNodes(doc, {
    references: [{ block: "b1" }],
    bytes: 512,
    prompt: "参考文本内容",
  });
  const txt = nodes.map(collectText).join("\n");
  assert.match(txt, /参考 1 \/ 8 条 · 512 \/ 8192 字节/);
  assert.match(txt, /参考文本内容/);

  const host = byId.get("memory-hits");
  renderMemoryHitsDom(
    doc,
    host,
    [
      {
        project: "p1",
        block: "b1",
        paragraph: "p-1",
        source: "春の夜",
        translation: "春夜",
        selection: { origin: { context_version: 2, zhupi_version: 1 } },
      },
    ],
    (id) => `位置:${id}`,
  );
  assert.equal(host.children.length, 1);
  assert.match(collectText(host), /位置:p-1/);
  assert.match(collectText(host), /春夜/);
});

test("memory-references controller handles status, search, preview, confirm, and task snapshot", async () => {
  const { doc, byId } = makeFakeDom();
  const store = new Map();
  const storage = {
    getItem(k) { return store.has(k) ? store.get(k) : null; },
    setItem(k, v) { store.set(k, v); },
    removeItem(k) { store.delete(k); },
  };
  let issued = null;
  const calls = [];
  const api = async (path, body) => {
    calls.push({ path, body });
    if (path.endsWith("/memory")) return { available: true, records: 3, indexed: true, stale: false };
    if (path.includes("/memory/search")) {
      return {
        hits: [
          {
            project: "proj1",
            block: "blk1",
            paragraph: "p1",
            source: "雨",
            translation: "雨声",
            selection: { id: "sel1", origin: { context_version: 1, zhupi_version: 0 } },
          },
        ],
      };
    }
    if (path.endsWith("/references/preview")) {
      return {
        request: { selections: [{ id: "sel1" }] },
        fingerprint: "fp-1",
        references: [{ id: "sel1" }],
        bytes: 120,
        prompt: "外发参考文本",
      };
    }
    if (path.endsWith("/references/issue")) return { tasks: [42] };
    if (path.startsWith("/text/references/")) {
      return { current: true, reason: "", snapshot: { references: [], bytes: 10, prompt: "快照" } };
    }
    throw new Error("unexpected " + path);
  };
  const ctrl = mountMemoryReferences({
    doc,
    storage,
    getById: (id) => byId.get(id),
    api,
    isViewer: () => false,
    getProjectId: () => "proj1",
    getBlockId: () => "blk1",
    getSelectedTask: () => "42",
    formatLocation: (id) => id,
    onIssued: (r) => { issued = r; },
    randomUUID: () => "uuid-fixed",
  });

  await ctrl.loadMemoryStatus("v1");
  assert.match(byId.get("memory-status").textContent, /当前项目缓存 3 段/);

  byId.get("memory-query").value = "雨";
  await ctrl.runMemory(false);
  assert.match(byId.get("memory-result").textContent, /找到 1 条参考/);

  const cb = byId.get("memory-hits").children[0].children[0].children[0];
  cb.checked = true;
  cb.closest = () => cb;
  byId.get("memory-hits").dispatch("change", { target: cb });
  assert.equal(ctrl.getSelectionCount(), 1);

  await ctrl.triggerPreview();
  await new Promise((r) => setTimeout(r, 0));
  assert.match(collectText(byId.get("reference-panel")), /预览已就绪/);

  byId.get("reference-panel").dispatch("click", { target: { id: "reference-confirm" } });
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(issued, { tasks: [42] });
  assert.equal(store.size, 0);

  await ctrl.loadTaskReferences("42");
  assert.match(collectText(byId.get("task-reference-snapshot")), /当前仍有效/);
});
