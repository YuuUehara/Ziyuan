import test from "node:test";
import assert from "node:assert/strict";
import {
  BLOCK_ACTION_BLOCKED_BY,
  BLOCK_STATUS_TONE,
  buildTextParagraphNode,
  filterProjectOutline,
  mountNewProjectDialog,
  renderTextOutlineDom,
  renderTextWorkbenchDom,
  textStaleText,
} from "./text-render.mjs";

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
      disabled: false,
      hidden: false,
      title: "",
      dataset: {},
      children: [],
      setAttribute(k, v) { attrs.set(k, String(v)); },
      getAttribute(k) { return attrs.get(k); },
      appendChild(c) {
        this.children.push(c);
        if (c.id) byId.set(c.id, c);
        return c;
      },
      replaceChildren(...items) {
        this.children = [...items];
      },
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, []);
        listeners.get(type).push(fn);
      },
      async trigger(type, event = { preventDefault() {} }) {
        for (const fn of listeners.get(type) || []) await fn(event);
      },
      showModal() { this.open = true; },
      close() { this.open = false; },
      focus() {},
      reset() {},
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
    "text-new-project",
    "text-project",
    "text-book-title",
    "text-project-meta",
    "text-outline",
    "text-versions",
    "text-status",
    "text-source",
    "text-zh",
    "text-pending",
    "text-materials",
    "text-actions",
    "text-import",
    "text-new-project-dialog",
    "text-new-project-form",
    "new-project-cancel",
    "new-project-status",
    "new-project-title",
    "new-project-source",
    "new-project-rights",
    "new-project-language",
    "new-project-author",
    "new-project-version",
    "new-project-date",
    "new-project-scope",
    "new-project-submit",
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

test("text-render maps stale reasons and renders ruby/emphasis paragraphs", () => {
  assert.equal(textStaleText({ reason: "zhupi_changed" }, (x) => x), "朱批已变");
  assert.match(textStaleText({ reason: "context_changed", used: 1, current: 2 }, (x) => x), /v1.*v2/);
  assert.equal(BLOCK_STATUS_TONE.human_approved, "awaiting");
  assert.deepEqual(BLOCK_ACTION_BLOCKED_BY.finalized, ["translate", "revise"]);

  const { doc } = makeFakeDom();
  const para = buildTextParagraphNode(
    doc,
    {
      id: "p1",
      text: "東京",
      inlines: [
        { kind: "ruby", base: "東京", reading: "とうきょう" },
        { kind: "emphasis", text: "夜" },
      ],
    },
    { changed: true, note: "note", source: true, picked: true, zhupi: "保留专名", formatLocation: () => "第1段" },
  );
  assert.equal(para.className, "text-para changed picked");
  assert.match(collectText(para), /東京（とうきょう）夜/);
  assert.match(collectText(para), /朱批：保留专名/);
});

test("text-render renders full workbench and validates new-project dialog", async () => {
  const { doc, byId } = makeFakeDom();
  const res = renderTextWorkbenchDom({
    doc,
    $: (id) => byId.get(id),
    isViewer: false,
    projects: [{ id: "p1", title: "测试书", chapters: 1, blocks: 1 }],
    projectId: "p1",
    project: {
      project: { id: "p1", title: "测试书", source_language: "ja", target_language: "zh-CN" },
      context: { version: 2, versions: [1, 2] },
      outline: [{ chapter: "ch1", title: "序", blocks: ["b1"] }],
      statuses: [{ block: "b1", label: "已定稿" }],
    },
    blockId: "b1",
    block: {
      block: "b1",
      status: { label: "人工版本失效", state: { state: "human_stale", reasons: [{ reason: "zhupi_changed" }] }, tasks: [7] },
      source: { paragraphs: [{ id: "p1", text: "春" }] },
      translation: { paragraphs: [{ id: "p1", text: "春日" }] },
      check: { valid: true, issues: [] },
      context: { value: { version: 2, glossary: [{ source: "春", allowed: ["春日"] }], summaries: {}, style: "典雅" } },
    },
    picked: "p1",
    error: null,
    formatLocation: (id) => `loc:${id}`,
    getZhupiSaved: () => "",
    getZhupiValue: () => "改顺",
  });
  assert.equal(res.hasSource, true);
  assert.match(collectText(byId.get("text-status")), /#7/);
  assert.match(collectText(byId.get("text-materials")), /朱批已变/);
  const finalizeBtn = byId.get("text-actions").children.find((c) => c.dataset.textAction === "finalize");
  assert.equal(finalizeBtn.disabled, true);

  let created = null;
  mountNewProjectDialog({
    $: (id) => byId.get(id),
    api: async (_p, body) => ({ project: { id: "p2", title: body.title } }),
    isViewer: () => false,
    onCreated: async (proj) => { created = proj; },
  });
  byId.get("new-project-title").value = "新书";
  byId.get("new-project-source").value = "本地";
  byId.get("new-project-rights").value = "自有";
  byId.get("new-project-language").value = "ja";
  await byId.get("text-new-project-form").trigger("submit");
  assert.equal(created?.id, "p2");
  assert.match(byId.get("text-status").textContent, /项目已建立/);
});

test("filterProjectOutline and renderTextOutlineDom filter chapters/blocks by title or status and retain current block", () => {
  const outline = [
    { chapter: "c0001", title: "雨夜开篇", blocks: ["c0001-b0001", "c0001-b0002"] },
    { chapter: "c0002", title: "长亭别离", blocks: ["c0002-b0001"] },
  ];
  const byBlock = new Map([
    ["c0001-b0001", { block: "c0001-b0001", label: "已定稿", state: { state: "finalized" } }],
    ["c0001-b0002", { block: "c0001-b0002", label: "未译", state: { state: "idle" } }],
    ["c0002-b0001", { block: "c0002-b0001", label: "待御览", state: { state: "awaiting_yulan" } }],
  ]);
  const fmt = (id) => id;

  const byChapter = filterProjectOutline(outline, byBlock, {
    query: "长亭",
    currentBlockId: "c0001-b0001",
    formatLocation: fmt,
  });
  assert.equal(byChapter.matchedBlocks, 1);
  assert.equal(byChapter.chapters.length, 2); // c0001 retained because currentBlockId is inside it
  assert.deepEqual(byChapter.chapters[0].blocks, ["c0001-b0001"]);
  assert.deepEqual(byChapter.chapters[1].blocks, ["c0002-b0001"]);

  const byStatus = filterProjectOutline(outline, byBlock, {
    query: "未译",
    currentBlockId: "c0001-b0002",
    formatLocation: fmt,
  });
  assert.equal(byStatus.matchedBlocks, 1);
  assert.equal(byStatus.chapters.length, 1);
  assert.deepEqual(byStatus.chapters[0].blocks, ["c0001-b0002"]);

  const { doc, byId } = makeFakeDom();
  renderTextOutlineDom({
    doc,
    $: (id) => byId.get(id),
    project: { outline, statuses: [...byBlock.values()] },
    blockId: "c0001-b0001",
    outlineFilter: "不存在的关键词",
    listLength: 1,
    formatLocation: fmt,
  });
  const text = collectText(byId.get("text-outline"));
  assert.match(text, /未找到匹配的章节或译稿组/);
  assert.match(text, /c0001-b0001/);
});
