import test from "node:test";
import assert from "node:assert/strict";
import {
  buildRecordBadge,
  renderHistoryEntries,
  renderModesButtons,
  renderNominateResult,
  renderOfficeConfigPanel,
  renderOfficialsTable,
  renderPalacePanel,
  renderRecommendList,
  renderRecordsEntries,
  renderRoutesPanel,
  renderSelectOptions,
  renderTemplateCriteria,
  renderTemplatesSelect,
  renderVacanciesPanel,
} from "./court-halls.mjs";

function makeFakeDoc() {
  const mk = (tag) => {
    const node = {
      tagName: tag.toUpperCase(),
      className: "",
      textContent: "",
      dataset: {},
      children: [],
      hidden: false,
      value: "",
      selected: false,
      title: "",
      appendChild(c) {
        this.children.push(c);
        return c;
      },
      replaceChildren(...items) {
        this.children = [...items];
      },
    };
    return node;
  };
  return {
    createElement: mk,
    createTextNode(text) {
      return { nodeType: 3, textContent: String(text) };
    },
  };
}

function collectText(node) {
  if (!node) return "";
  if (node.nodeType === 3) return node.textContent;
  return (node.textContent || "") + (node.children || []).map(collectText).join("");
}

test("court-halls renders record badge, routes, vacancies, modes, templates, officials, and palace", () => {
  const doc = makeFakeDoc();
  const rec = buildRecordBadge(doc, {
    accepted: 3,
    rejected: 1,
    failed: 0,
    unreviewed: 2,
    endorsed: 4,
    impeached: 1,
    verified: 2,
    grade: "甲",
    nominated: 5,
    caned: 1,
    exams: 2,
    exams_passed: 2,
    zhuangyuan: 1,
  });
  const recText = collectText(rec);
  assert.match(recText, /采纳 3/);
  assert.match(recText, /驳回 1/);
  assert.match(recText, /考成 甲/);
  assert.match(recText, /受廷杖 1/);
  assert.match(recText, /状元 1/);

  const modes = doc.createElement("div");
  renderModesButtons(
    doc,
    modes,
    [
      { code: "cabinet", label: "内阁" },
      { code: "direct", label: "直领" },
    ],
    "cabinet",
  );
  assert.equal(modes.children.length, 2);
  assert.equal(modes.children[0].className, "current");

  const tpl = doc.createElement("select");
  renderTemplatesSelect(doc, tpl, [{ name: "审计", builtin: true }]);
  assert.equal(tpl.children.length, 2);
  assert.equal(tpl.children[1].textContent, "审计（内置）");

  const crit = doc.createElement("ul");
  renderTemplateCriteria(doc, crit, { criteria: ["条一", "条二"] });
  assert.equal(crit.hidden, false);
  assert.equal(crit.children.length, 2);

  const sel = doc.createElement("select");
  renderSelectOptions(doc, sel, [{ value: "works", label: "工部" }], "works");
  assert.equal(sel.children[0].selected, true);

  const routes = doc.createElement("div");
  renderRoutesPanel(doc, routes, [
    { label: "工部", route: ["皇帝", "工部尚书"] },
    { label: "礼部", route: [], vacancy: "缺尚书" },
  ]);
  assert.equal(routes.children.length, 2);
  assert.match(collectText(routes), /工部尚书/);
  assert.match(collectText(routes), /缺尚书/);

  const vac = doc.createElement("div");
  renderVacanciesPanel(
    doc,
    vac,
    [{ office: "minister:rites", office_label: "礼部尚书", impact: "礼部无主", candidate: { id: 3, name: "张居正" } }],
    false,
  );
  assert.equal(vac.hidden, false);
  assert.match(collectText(vac), /张居正/);

  const tbody = doc.createElement("tbody");
  renderOfficialsTable(
    doc,
    tbody,
    {
      offices: [{ code: "artisan", label: "工部主事", department: "works" }],
      officials: [
        {
          id: 1,
          name: "徐光启",
          courtesy: "子先",
          art: "玄扈",
          persona: "实学",
          speciality: { code: "works", label: "工部" },
          office: { code: "minister:works", label: "工部尚书", rank: "正二品" },
          record: {
            accepted: 2,
            rejected: 0,
            failed: 0,
            unreviewed: 0,
            endorsed: 1,
            impeached: 0,
            verified: 1,
            grade: "上",
            usage: { input: 100, output: 50 },
          },
          cost: "$0.01",
          model: "gpt-test",
        },
      ],
    },
    (n) => String(n),
  );
  assert.equal(tbody.children.length, 1);
  assert.match(collectText(tbody), /徐光启/);
  assert.match(collectText(tbody), /150（\$0\.01）/);

  const palace = doc.createElement("div");
  renderPalacePanel(
    doc,
    palace,
    { question: "何以治河", zhuangyuan: null, answers: [{ id: 1, office: "工部", name: "徐光启", persona: "实学", text: "筑堤" }] },
    null,
  );
  assert.match(collectText(palace), /钦点状元/);
});

test("court-halls renders office config, recommend, nominate, history, and records", () => {
  const doc = makeFakeDoc();
  const els = {
    "config-office": Object.assign(doc.createElement("select"), { value: "minister:works" }),
    "config-current": doc.createElement("p"),
    "model-dept-set": doc.createElement("button"),
    "model-profiles-list": doc.createElement("datalist"),
    "model-profiles-hint": doc.createElement("p"),
  };
  renderOfficeConfigPanel(
    doc,
    (id) => els[id],
    {
      model: "default-m",
      offices: [{ code: "minister:works", department: "works", model: "", ceiling: "只读", budget: 2000 }],
      model_profiles: [{ name: "fast", provider: "openai", provider_label: "OpenAI", model: "gpt-x", api_key_ready: false }],
    },
    (n) => String(n),
  );
  assert.match(els["config-current"].textContent, /默认（default-m）/);
  assert.equal(els["model-dept-set"].hidden, false);
  assert.equal(els["model-profiles-list"].children.length, 1);
  assert.match(els["model-profiles-hint"].textContent, /缺凭据/);

  const rec = doc.createElement("div");
  renderRecommendList(doc, rec, [{ id: 2, name: "海瑞", office: null, record: { accepted: 1, rejected: 0, failed: 0, unreviewed: 0, endorsed: 0, impeached: 0, verified: 0, grade: "甲" } }]);
  assert.match(collectText(rec), /海瑞/);

  renderNominateResult(doc, rec, {
    tally: [{ id: 2, name: "海瑞", votes: 3 }],
    votes: [{ voter: "首辅", candidate: 2, candidate_name: "海瑞", note: "刚直" }],
  });
  assert.match(collectText(rec), /廷推得票：海瑞（#2）3 票/);

  const hist = doc.createElement("ol");
  renderHistoryEntries(doc, hist, [{ seq: 7, time: "2026-12-13 10:00", text: "颁布诏令" }]);
  assert.equal(hist.children[0].value, 7);
  assert.match(collectText(hist), /12-13 10:00/);

  const recs = doc.createElement("ul");
  renderRecordsEntries(doc, recs, [], "不存在");
  assert.equal(collectText(recs), "无相符的实录");
  renderRecordsEntries(doc, recs, [{ task: 9, handler: "徐光启", verdict: "采纳", edict: "修渠", summary: "ok" }], "");
  assert.match(collectText(recs), /#9/);
});
