import test from "node:test";
import assert from "node:assert/strict";
import {
  buildBatchRequest,
  createBatchEnqueueController,
  renderBatchPreviewDom,
} from "./batch-enqueue.mjs";

function makeFakeDom() {
  const byId = new Map();
  const makeNode = (tag) => {
    const listeners = new Map();
    const node = {
      tagName: tag.toUpperCase(),
      id: "",
      className: "",
      textContent: "",
      value: "",
      children: [],
      options: [],
      appendChild(c) {
        this.children.push(c);
        if (c.tagName === "OPTION") this.options.push(c);
        if (c.id) byId.set(c.id, c);
        return c;
      },
      replaceChildren(...items) {
        this.children = [...items];
        this.options = items.filter((i) => i.tagName === "OPTION");
      },
      addEventListener(k, fn) {
        if (!listeners.has(k)) listeners.set(k, []);
        listeners.get(k).push(fn);
      },
      async trigger(k) {
        for (const fn of listeners.get(k) || []) await fn();
      },
    };
    return node;
  };
  const doc = {
    createElement: makeNode,
    createTextNode(t) { return { nodeType: 3, textContent: String(t) }; },
    getElementById: (id) => byId.get(id) || null,
  };
  for (const id of ["batch-kind", "batch-chapter", "batch-limit", "batch-preview-run", "batch-status", "batch-result"]) {
    const n = makeNode("div");
    n.id = id;
    byId.set(id, n);
  }
  byId.get("batch-kind").value = "translate";
  byId.get("batch-limit").value = "10";
  return { doc, byId };
}

function collectText(node) {
  if (!node) return "";
  if (node.nodeType === 3) return node.textContent;
  return (node.textContent || "") + (node.children || []).map(collectText).join("");
}

test("batch-enqueue normalizes request bounds and hides confirm button for viewer", () => {
  assert.deepEqual(buildBatchRequest({ kind: "review", chapter: " c0001 ", limit: 999 }), {
    kind: "review",
    chapter: "c0001",
    states: [],
    limit: 50,
  });
  const { doc, byId } = makeFakeDom();
  const host = byId.get("batch-result");
  renderBatchPreviewDom({
    doc,
    host,
    viewer: true,
    preview: {
      kind_label: "批量初译",
      fingerprint: "abcd1234abcd1234",
      selected_count: 1,
      total_matching: 1,
      limit: 20,
      truncated: false,
      estimated_tasks: 1,
      total_source_chars: 120,
      estimated_input_tokens: 1044,
      estimated_output_tokens: 332,
      candidates: [{ block: "c0001-b0001", state_label: "未开始", paragraphs: 2, source_chars: 120, estimated_input_tokens: 1044, estimated_output_tokens: 332 }],
      notice: "只读预览",
    },
  });
  assert.match(collectText(host), /观政只读模式/);
  assert.equal(byId.has("batch-issue-confirm"), false);
});

test("batch-enqueue controller previews and submits matching fingerprint", async () => {
  const { doc, byId } = makeFakeDom();
  let issuedPayload = null;
  let reloaded = 0;
  const ctrl = createBatchEnqueueController({
    doc,
    getById: (id) => byId.get(id),
    getProjectId: () => "proj1",
    getProject: () => ({ outline: [{ chapter: "c0001", title: "第一章" }] }),
    isViewer: () => false,
    apiCall: async (path, body) => {
      if (path.endsWith("/batch/preview")) {
        return {
          kind_label: "批量初译",
          fingerprint: "1122334455667788",
          selected_count: 2,
          total_matching: 2,
          limit: 10,
          truncated: false,
          estimated_tasks: 2,
          total_source_chars: 300,
          estimated_input_tokens: 2160,
          estimated_output_tokens: 730,
          candidates: [
            { block: "c0001-b0001", state_label: "未开始", paragraphs: 2, source_chars: 150, estimated_input_tokens: 1080, estimated_output_tokens: 365 },
            { block: "c0001-b0002", state_label: "未开始", paragraphs: 2, source_chars: 150, estimated_input_tokens: 1080, estimated_output_tokens: 365 },
          ],
          notice: "只入队",
        };
      }
      issuedPayload = body;
      return { issued: [["c0001-b0001", [1]], ["c0001-b0002", [2]]], errors: [] };
    },
    formatLocation: (id) => id,
    formatError: (e) => String(e),
    onIssued: () => { reloaded += 1; },
  });

  ctrl.reset("proj1");
  await byId.get("batch-preview-run").trigger("click");
  assert.equal(byId.has("batch-issue-confirm"), true);

  await byId.get("batch-issue-confirm").trigger("click");
  assert.equal(issuedPayload?.confirm, "1122334455667788");
  assert.equal(reloaded, 1);
  assert.match(byId.get("batch-status").textContent, /已入队 2 块/);
});
