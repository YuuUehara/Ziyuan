import test from "node:test";
import assert from "node:assert/strict";

import {
  subscriptionCheckText,
  subscriptionCourier,
  subscriptionLink,
} from "./subscriptions-panel.mjs";

function makeFakeDoc() {
  return {
    createElement(tag) {
      return { tagName: tag.toUpperCase(), textContent: "", href: "", target: "", rel: "" };
    },
  };
}

test("subscriptionLink only generates anchors for validated syosetu and kakuyomu codes", () => {
  const doc = makeFakeDoc();
  const syo = subscriptionLink(doc, "n1234ab", "测试小说");
  assert.equal(syo.tagName, "A");
  assert.equal(syo.href, "https://ncode.syosetu.com/n1234ab/");
  assert.equal(syo.rel, "noopener noreferrer");

  const kaku = subscriptionLink(doc, "kakuyomu:16818093075000001234", "角川小说");
  assert.equal(kaku.tagName, "A");
  assert.equal(kaku.href, "https://kakuyomu.jp/works/16818093075000001234");

  const bad = subscriptionLink(doc, "javascript:alert(1)", "<img src=x>");
  assert.equal(bad.tagName, "SPAN");
  assert.equal(bad.href, "");
  assert.equal(bad.textContent, "<img src=x>");
});

test("subscriptionCheckText and subscriptionCourier report empty, failure, and queued counts", () => {
  assert.match(subscriptionCheckText({ status: "empty" }), /尚未关注作品/);
  assert.match(subscriptionCheckText({ failed: 1, checked: 3, notices: 2 }), /检查失败 1 部；成功 2 部/);
  assert.match(
    subscriptionCourier({ status: "ok", queued: [{ task: 7 }, { task: 8 }], already_queued: 1, errors: [] }),
    /#7、#8.*已入队过 1 件/,
  );
  assert.match(subscriptionCourier({ status: "not_founded" }), /朝廷尚未建立/);
});
