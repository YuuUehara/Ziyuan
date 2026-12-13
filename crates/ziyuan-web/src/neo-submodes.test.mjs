import test from "node:test";
import assert from "node:assert/strict";
import {
  formatSourceLang,
  renderQuickEdictSubmode,
  renderTranslationNeoSubmode,
  renderMinistryThemeSubmode,
} from "./neo-submodes.mjs";

function makeDoc() {
  function makeEl(tag) {
    const listeners = new Map();
    return {
      tagName: tag.toUpperCase(),
      className: "",
      textContent: "",
      value: "",
      checked: false,
      disabled: false,
      style: {},
      dataset: {},
      children: [],
      append(...nodes) {
        this.children.push(...nodes);
      },
      appendChild(node) {
        this.children.push(node);
        return node;
      },
      setAttribute() {},
      addEventListener(type, fn) {
        listeners.set(type, [...(listeners.get(type) || []), fn]);
      },
      click() {
        for (const fn of listeners.get("click") || []) fn({});
      },
    };
  }
  return {
    createElement: (tag) => makeEl(tag),
    createTextNode: (text) => ({ nodeType: 3, textContent: text }),
  };
}

test("formatSourceLang maps supported languages and falls back cleanly", () => {
  assert.equal(formatSourceLang("ja"), "日语");
  assert.equal(formatSourceLang("ko"), "韩语");
  assert.equal(formatSourceLang("ru"), "俄语");
  assert.equal(formatSourceLang("es"), "西班牙语");
  assert.equal(formatSourceLang("it"), "意大利语");
  assert.equal(formatSourceLang(""), "外语");
  assert.equal(formatSourceLang("sv"), "sv");
});

test("renderQuickEdictSubmode, renderTranslationNeoSubmode, and renderMinistryThemeSubmode mount cleanly", () => {
  const doc = makeDoc();
  const host = doc.createElement("div");
  const court = {
    viewer: false,
    modeCode: "cabinet",
    retreat: false,
    modes: [{ code: "cabinet", label: "内阁制" }],
    departments: [{ code: "works", label: "工部" }],
  };
  const trans = {
    projects: [{ id: "p1", title: "测试书目", source_language: "ja", chapters: 1 }],
    activeId: "p1",
    activeTitle: "测试书目",
    chapterCount: 1,
    totalBlocks: 2,
    finalizedBlocks: 1,
    approvedBlocks: 0,
    draftBlocks: 1,
    untranslatedBlocks: 0,
    completionPercent: 50,
    chapters: [{ title: "第一章", paragraphs: 2, blocks: [{ id: "b1", index: 1, category: "finalized", label: "已定稿" }] }],
  };
  renderQuickEdictSubmode(doc, host, court, "code-audit", {}, {});
  renderTranslationNeoSubmode(doc, host, court, trans, null, {});
  renderMinistryThemeSubmode(doc, host, court, "ye", true, false, {});
  assert.equal(host.children.length, 3);
});
