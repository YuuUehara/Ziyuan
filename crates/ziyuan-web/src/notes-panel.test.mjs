import test from "node:test";
import assert from "node:assert/strict";

import { renderNotesList } from "./notes-panel.mjs";

function makeFakeDoc() {
  const makeEl = (tag) => ({
    tagName: tag.toUpperCase(),
    className: "",
    textContent: "",
    title: "",
    scrollTop: 0,
    dataset: {},
    attrs: {},
    children: [],
    setAttribute(k, v) { this.attrs[k] = String(v); },
    append(...nodes) { this.children.push(...nodes); },
    replaceChildren(...nodes) { this.children = [...nodes]; },
  });
  return {
    createElement: makeEl,
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
  };
}

function collectNodes(node, pred, out = []) {
  if (!node) return out;
  if (pred(node)) out.push(node);
  for (const c of node.children || []) collectNodes(c, pred, out);
  return out;
}

test("renderNotesList safely renders empty state and note cards via pure DOM without HTML injection", () => {
  const doc = makeFakeDoc();
  const host = doc.createElement("div");

  renderNotesList({ doc, host, notes: [] });
  assert.match(host.children[0].textContent, /尚无札记/);

  renderNotesList({
    doc,
    host,
    notes: [
      {
        id: "note-001",
        kind: "word",
        source: "<script>alert(1)</script>",
        zh: "安全译文",
        remark: "全书统一",
        project: "abcdef123456",
        block: "c0001-b0001",
        paragraph: "c0001-p0002",
      },
    ],
    formatLocation: (id) => `Loc(${id})`,
  });

  const articles = collectNodes(host, (n) => n.tagName === "ARTICLE");
  assert.equal(articles.length, 1);
  const srcEl = collectNodes(host, (n) => n.className === "src")[0];
  assert.equal(srcEl.textContent, "<script>alert(1)</script>");
  const promoteBtn = collectNodes(host, (n) => n.attrs?.["data-note-action"] === "promote")[0];
  assert.equal(promoteBtn.attrs["data-note-id"], "note-001");
  assert.match(promoteBtn.title, /text context approve/);
});
