import test from "node:test";
import assert from "node:assert/strict";

import {
  extractInlineGlossaryEntries,
  renderSourceWithGlossary,
  segmentSourceWithGlossary,
} from "./glossary-inline.mjs";

function makeFakeDoc() {
  const makeEl = (tag) => {
    const el = {
      tagName: tag.toUpperCase(),
      className: "",
      textContent: "",
      title: "",
      hidden: false,
      dataset: {},
      children: [],
      listeners: {},
      append(...nodes) {
        this.children.push(...nodes);
      },
      replaceChildren(...nodes) {
        this.children = [...nodes];
      },
      addEventListener(type, fn) {
        (this.listeners[type] ||= []).push(fn);
      },
      click() {
        for (const fn of this.listeners.click || []) fn();
      },
    };
    return el;
  };
  return {
    createElement: makeEl,
    createTextNode(text) {
      return { nodeType: 3, textContent: String(text) };
    },
  };
}

function collectNodes(node, pred, out = []) {
  if (!node) return out;
  if (pred(node)) out.push(node);
  for (const c of node.children || []) collectNodes(c, pred, out);
  return out;
}

test("extractInlineGlossaryEntries deduplicates, skips 1-char noise, and sorts longest-first", () => {
  const entries = extractInlineGlossaryEntries({
    format: 2,
    terms: [
      { source: "一", allowed: ["一"], status: "confirmed" },
      { source: "星辰", allowed: ["星辰"], status: "tentative" },
      { source: "星辰の塔", allowed: ["星辰之塔"], note: "核心地标", status: "confirmed" },
    ],
    persons: [
      {
        name: "爱丽丝",
        reading: "アリス",
        aliases: ["小爱"],
        voice: { description: "温和" },
        status: "confirmed",
      },
    ],
  });

  assert.equal(entries.some((e) => e.key === "一"), false);
  assert.equal(entries[0].key, "星辰の塔");
  const alice = entries.find((e) => e.key === "アリス");
  assert.equal(alice.kind, "person");
  assert.deepEqual(alice.targets, ["爱丽丝", "小爱"]);
});

test("segmentSourceWithGlossary matches longest-first and enforces ASCII word boundaries", () => {
  const entries = extractInlineGlossaryEntries({
    format: 2,
    terms: [
      { source: "星辰", allowed: ["星辰"], status: "tentative" },
      { source: "星辰の塔", allowed: ["星辰之塔"], status: "confirmed" },
      { source: "Arc", allowed: ["弧光"], status: "confirmed" },
    ],
    persons: [],
  });

  const jaSegs = segmentSourceWithGlossary("彼らは星辰の塔と星辰を見た。", entries);
  assert.deepEqual(
    jaSegs.map((s) => [s.text, s.entry?.key ?? null]),
    [
      ["彼らは", null],
      ["星辰の塔", "星辰の塔"],
      ["と", null],
      ["星辰", "星辰"],
      ["を見た。", null],
    ],
  );

  // "search" must not match "Arc", while standalone "arc" matches case-insensitively.
  const enSegs = segmentSourceWithGlossary("search the arc light", entries);
  assert.deepEqual(
    enSegs.map((s) => [s.text, s.entry?.key ?? null]),
    [
      ["search the ", null],
      ["arc", "Arc"],
      [" light", null],
    ],
  );
});

test("renderSourceWithGlossary renders safe popover, inserts for emperor, and stays read-only for viewer", () => {
  const doc = makeFakeDoc();
  const sourceEl = doc.createElement("p");
  const popoverEl = doc.createElement("div");
  popoverEl.hidden = true;
  const entries = extractInlineGlossaryEntries({
    format: 2,
    terms: [
      { source: "アルカディア", allowed: ["阿卡迪亚", "<script>bad</script>"], note: "古都", status: "confirmed" },
    ],
    persons: [],
  });

  const inserted = [];
  const count = renderSourceWithGlossary({
    doc,
    sourceEl,
    popoverEl,
    text: "アルカディアへ行く。",
    entries,
    viewer: false,
    canInsert: true,
    onInsert: (t) => inserted.push(t),
  });
  assert.equal(count, 1);

  const markBtn = collectNodes(sourceEl, (n) => n.className === "source-gloss-mark")[0];
  assert.equal(markBtn.textContent, "アルカディア");
  markBtn.click();
  assert.equal(popoverEl.hidden, false);

  const insertBtns = collectNodes(popoverEl, (n) => n.className.includes("source-gloss-insert"));
  assert.equal(insertBtns.length, 2);
  assert.equal(insertBtns[1].textContent, "插入：<script>bad</script>");
  insertBtns[0].click();
  assert.deepEqual(inserted, ["阿卡迪亚"]);
  assert.equal(popoverEl.hidden, true);

  // Viewer mode: read-only pills only, no insert buttons.
  renderSourceWithGlossary({
    doc,
    sourceEl,
    popoverEl,
    text: "アルカディアへ行く。",
    entries,
    viewer: true,
    canInsert: false,
    onInsert: () => {
      throw new Error("viewer must never insert");
    },
  });
  collectNodes(sourceEl, (n) => n.className === "source-gloss-mark")[0].click();
  assert.equal(collectNodes(popoverEl, (n) => n.className.includes("source-gloss-insert")).length, 0);
  const pills = collectNodes(popoverEl, (n) => n.className === "source-gloss-pill");
  assert.equal(pills.length, 2);
  assert.equal(pills[0].textContent, "阿卡迪亚");
});
