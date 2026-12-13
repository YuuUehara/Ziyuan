import test from "node:test";
import assert from "node:assert/strict";
import {
  versionStateLabel,
  formatVersionOptionLabel,
  formatVersionDiffChange,
  tokenizeForDiff,
  computeWordDiff,
  diffCharStats,
  renderVersionDiffView,
  createTextVersionsController,
} from "./text-versions.mjs";

function makeDoc() {
  const byId = new Map();
  function makeEl(tag, id = "") {
    const listeners = new Map();
    const el = {
      tagName: tag.toUpperCase(),
      id,
      className: "",
      value: "",
      disabled: false,
      textContent: "",
      children: [],
      append(...nodes) {
        for (const n of nodes) this.children.push(n);
        if (this.tagName === "SELECT" && !this.value && this.children.length) {
          this.value = this.children[0].value;
        }
      },
      replaceChildren(...nodes) {
        this.children = [];
        this.value = "";
        this.append(...nodes);
      },
      addEventListener(type, fn) {
        const arr = listeners.get(type) || [];
        arr.push(fn);
        listeners.set(type, arr);
      },
      trigger(type) {
        for (const fn of listeners.get(type) || []) fn({});
      },
    };
    if (id) byId.set(id, el);
    return el;
  }
  return {
    byId,
    makeEl,
    createElement: (tag) => makeEl(tag),
    getElementById: (id) => byId.get(id) || null,
  };
}

function collectText(node) {
  if (!node) return "";
  if (typeof node === "string") return node;
  if (!node.children?.length) return node.textContent || "";
  return node.children.map(collectText).join("");
}

test("versionStateLabel and formatVersionDiffChange render readable Chinese labels safely", () => {
  assert.equal(versionStateLabel("draft"), "草稿");
  assert.equal(versionStateLabel("finalized"), "定稿");
  assert.equal(versionStateLabel("manual"), "手工");
  const opt = formatVersionOptionLabel({ state: "approved", label: "初审", created_ms: 0 });
  assert.match(opt, /^准奏 · 初审 · /);

  assert.equal(
    formatVersionDiffChange(
      { paragraph: "c0001-p0002", kind: "changed", old: "旧译", new: "新译" },
      () => "第1章 · 第2段",
    ),
    "第1章 · 第2段 · 改写：旧译 → 新译",
  );
  assert.equal(
    formatVersionDiffChange({ paragraph: "c0001-p0003", kind: "markup" }, (id) => id),
    "c0001-p0003 · 标记",
  );
});

test("computeWordDiff highlights fine-grained CJK/English word changes and respects matrix guard", () => {
  assert.deepEqual(tokenizeForDiff("Rust 译稿"), ["Rust", " ", "译", "稿"]);
  const ops = computeWordDiff("清晨薄雾笼罩长安。", "清晨微风拂过长安。");
  assert.deepEqual(ops, [
    { kind: "equal", text: "清晨" },
    { kind: "del", text: "薄雾笼罩" },
    { kind: "ins", text: "微风拂过" },
    { kind: "equal", text: "长安。" },
  ]);
  assert.deepEqual(diffCharStats(ops), { removed: 4, added: 4 });

  const fallback = computeWordDiff("甲乙丙丁", "戊己庚辛", 2);
  assert.deepEqual(fallback, [
    { kind: "del", text: "甲乙丙丁" },
    { kind: "ins", text: "戊己庚辛" },
  ]);
});

test("renderVersionDiffView builds pure-DOM word diff cards with XSS safety and dual-column drawer", () => {
  const doc = makeDoc();
  const host = doc.makeEl("div", "version-diff");
  const status = doc.makeEl("p", "version-status");
  renderVersionDiffView({
    doc,
    host,
    statusEl: status,
    formatLocation: (id) => `第1段(${id})`,
    result: {
      against: "draft",
      changes: [
        { paragraph: "p1", kind: "added", new: "<img src=x onerror=alert(1)>" },
        { paragraph: "p2", kind: "changed", old: "旧句长安", new: "新句长安" },
        { paragraph: "p3", kind: "markup" },
      ],
    },
  });
  assert.match(status.textContent, /3 处差异（对比草稿/);
  assert.equal(host.children.length, 3);
  const addedCard = host.children[0];
  assert.equal(addedCard.tagName, "ARTICLE");
  assert.equal(addedCard.children[1].children[0].tagName, "INS");
  assert.equal(addedCard.children[1].children[0].textContent, "<img src=x onerror=alert(1)>");

  const changedCard = host.children[1];
  assert.equal(changedCard.children[0].children[1].textContent, "-1 / +1 字");
  const inline = changedCard.children[1];
  assert.equal(inline.children[0].tagName, "DEL");
  assert.equal(inline.children[0].textContent, "旧");
  assert.equal(inline.children[1].tagName, "INS");
  assert.equal(inline.children[1].textContent, "新");
  assert.equal(inline.children[2].tagName, "SPAN");
  assert.equal(inline.children[2].textContent, "句长安");
  const pairDrawer = changedCard.children[2];
  assert.equal(pairDrawer.tagName, "DETAILS");
  assert.match(collectText(pairDrawer), /快照旧稿旧句长安当前草稿新句长安/);
});

test("createTextVersionsController reverses list order, enforces viewer read-only, and confirms prune", async () => {
  const doc = makeDoc();
  doc.makeEl("select", "version-list");
  doc.makeEl("p", "version-status");
  doc.makeEl("div", "version-diff");
  doc.makeEl("button", "version-compare-current");
  doc.makeEl("button", "version-compare-draft");
  doc.makeEl("button", "version-save");
  doc.makeEl("button", "version-prune");

  let viewer = true;
  const calls = [];
  const ctrl = createTextVersionsController({
    doc,
    getScope: () => ({ project: "proj-1", block: "c0001-b0001" }),
    isViewer: () => viewer,
    apiCall: async (path, body) => {
      calls.push([path, body]);
      if (path.includes("/versions?t=")) {
        return {
          versions: [
            { id: "v1", state: "draft", created_ms: 1000 },
            { id: "v2", state: "approved", created_ms: 2000 },
          ],
        };
      }
      if (path.endsWith("/versions/prune") && body?.dry_run) {
        return { candidates: ["v1"] };
      }
      if (path.endsWith("/versions/prune") && !body?.dry_run) {
        return { deleted: ["v1"], kept: 1 };
      }
      return {};
    },
    confirmAction: () => true,
  });

  await ctrl.load();
  const list = doc.byId.get("version-list");
  assert.equal(list.children.length, 2);
  assert.equal(list.children[0].value, "v2");
  assert.equal(doc.byId.get("version-compare-current").disabled, false);
  assert.equal(doc.byId.get("version-save").disabled, true);
  assert.equal(doc.byId.get("version-prune").disabled, true);

  viewer = false;
  ctrl.renderButtons();
  assert.equal(doc.byId.get("version-save").disabled, false);

  // 背景轮询刷新时若快照列表未变，应保留用户已选快照与打开的差异视图。
  list.value = "v1";
  doc.byId.get("version-diff").append(doc.makeEl("article"));
  await ctrl.load();
  assert.equal(list.value, "v1");
  assert.equal(doc.byId.get("version-diff").children.length, 1);

  await ctrl.prune();
  assert.match(doc.byId.get("version-status").textContent, /^共 2 份/);
  assert.ok(calls.some(([p, b]) => p.endsWith("/versions/prune") && b?.dry_run === false));
});
