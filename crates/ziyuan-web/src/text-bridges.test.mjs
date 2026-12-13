import test from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { readFile } from "node:fs/promises";
import { mountTextBridges } from "./text-bridges.mjs";

test("text-bridges coordinates QA, usage, verification, versions, and inline glossary", async () => {
  const byId = new Map();
  const mk = (id) => {
    const listeners = new Map();
    const n = {
      id,
      textContent: "",
      children: [],
      replaceChildren(...xs) { this.children = [...xs]; },
      scrollIntoView() {},
      addEventListener(k, fn) {
        if (!listeners.has(k)) listeners.set(k, []);
        listeners.get(k).push(fn);
      },
      async trigger(k) {
        for (const fn of listeners.get(k) || []) await fn();
      },
    };
    byId.set(id, n);
    return n;
  };
  for (const id of [
    "project-qa-run",
    "materials-project-qa-jump",
    "project-qa-status",
    "project-qa-summary",
    "project-qa-filters",
    "project-qa-issues",
    "qa-nav-bar",
    "project-usage-run",
    "materials-project-usage-jump",
    "text-project-usage",
    "project-usage-status",
    "project-usage-summary",
    "project-usage-stages",
    "project-usage-tasks",
    "project-usage-notes",
  ]) {
    mk(id);
  }
  let qaRuns = 0;
  let usageRuns = 0;
  let versionLoads = 0;
  let verifyLoads = 0;
  let glossaryUpdates = 0;
  const tabs = [];
  const bridges = mountTextBridges({
    doc: { body: { classList: { contains: () => false } } },
    win: { confirm: () => true },
    $: (id) => byId.get(id) || null,
    api: async () => ({ draft: { material: { terms: [{ source: "王都", allowed: ["王都"] }] } } }),
    toast: () => {},
    isAuthed: () => true,
    isViewer: () => false,
    getProjectId: () => "p1",
    getBlockId: () => "b1",
    getBlock: () => ({ status: null }),
    getHall: () => "translation",
    formatLocation: (id) => id,
    formatAdvice: (m) => String(m),
    readAssociations: () => [],
    selectWorkspaceTab: (t) => tabs.push(t),
    selectTextBlock: () => {},
    navigateToParagraph: () => {},
    gotoTask: () => {},
    onRenderNeoView: () => {},
    onInlineGlossaryUpdated: () => { glossaryUpdates += 1; },
    loadProjectQaMod: async () => ({
      createQaNavigator: () => ({ close() {}, isActive: () => false, update() {}, start() {} }),
      createProjectQaController: () => ({
        run: async () => { qaRuns += 1; return { issues: [] }; },
        reset() {},
        getState: () => ({ filter: "" }),
      }),
    }),
    loadProjectUsageMod: async () => ({
      summarizeProjectUsage: (r) => ({ project: "p1", total: r.total || 0 }),
      createProjectUsageController: (cfg) => ({
        run: async () => {
          usageRuns += 1;
          cfg.onReportLoaded("p1", { total: 5 });
        },
        reset() {},
      }),
    }),
    loadVerificationMod: async () => ({
      createVerificationController: () => ({ load: async () => { verifyLoads += 1; }, render() {} }),
    }),
    loadTextVersionsMod: async () => ({
      createTextVersionsController: () => ({ bindEvents() {}, load: async () => { versionLoads += 1; } }),
    }),
    loadInlineGlossaryMod: async () => ({
      extractInlineGlossaryEntries: (mat) => (mat?.terms || []).map((t) => ({ source: t.source })),
    }),
  });

  await byId.get("materials-project-qa-jump").trigger("click");
  await byId.get("materials-project-usage-jump").trigger("click");
  await bridges.loadVerification();
  await bridges.loadTextVersions();
  await bridges.refreshInlineGlossaryFromMaterial("p1", { terms: [{ source: "王都" }] });

  assert.equal(qaRuns, 1);
  assert.equal(usageRuns, 1);
  assert.equal(verifyLoads, 1);
  assert.equal(versionLoads, 1);
  assert.equal(glossaryUpdates, 1);
  assert.deepEqual(tabs, ["delivery", "delivery"]);
  assert.deepEqual(bridges.getUsageSummaryCache(), { project: "p1", total: 5 });
  assert.deepEqual(bridges.getInlineGlossaryForProject("p1"), [{ source: "王都" }]);
});

test("index.html main inline script boots cleanly with zero TDZ or syntax errors", async () => {
  const html = await readFile(new URL("./index.html", import.meta.url), "utf8");
  const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
  assert.ok(scripts.length >= 2, "expected lang script and main script");
  const mainScript = scripts[scripts.length - 1];
  const makeEl = (id = "") => {
    const cls = new Set();
    return {
      id,
      hidden: false,
      open: false,
      checked: false,
      value: "",
      textContent: "",
      dataset: {},
      classList: {
        add(c) { cls.add(c); },
        remove(c) { cls.delete(c); },
        toggle(c, f) { if (f === undefined) { if (cls.has(c)) cls.delete(c); else cls.add(c); } else if (f) cls.add(c); else cls.delete(c); },
        contains(c) { return cls.has(c); },
      },
      addEventListener() {},
      querySelector() { return null; },
      querySelectorAll() { return []; },
      replaceChildren() {},
    };
  };
  const els = new Map();
  const getEl = (id) => {
    if (!els.has(id)) els.set(id, makeEl(id));
    return els.get(id);
  };
  const doc = {
    hidden: false,
    documentElement: makeEl("html"),
    body: makeEl("body"),
    getElementById: getEl,
    querySelector: () => makeEl("q"),
    querySelectorAll: () => [],
    addEventListener() {},
  };
  const win = {
    document: doc,
    location: { hash: "", reload() {} },
    history: { replaceState() {} },
    localStorage: { getItem() { return null; }, setItem() {} },
    sessionStorage: { getItem() { return null; }, setItem() {} },
    addEventListener() {},
    setInterval() { return 1; },
    clearTimeout() {},
    setTimeout() { return 1; },
    fetch: () => new Promise(() => {}),
    EventSource: class { addEventListener() {} },
    console,
  };
  const ctx = vm.createContext({
    ...win,
    window: win,
    globalThis: win,
  });
  // Verify synchronous top-level initialization succeeds with zero ReferenceError / TDZ crash.
  vm.runInContext(mainScript, ctx, { filename: "index.html#main-script" });
  assert.equal(doc.documentElement.dataset.theme, "tianqing");
  // Verify every identifier wired into mountCourtOverlays / mountCourtActions / mountTextBridges is defined.
  for (const fnName of [
    "api",
    "act",
    "toast",
    "chronicle",
    "preserve",
    "render",
    "refresh",
    "showHall",
    "setTheme",
    "downloadDuzhiExport",
    "selectWorkspaceTab",
    "runProjectQaReport",
    "runProjectUsageReport",
    "selectTextBlock",
    "loadText",
    "loadTextProject",
    "materialAdvice",
    "statusLabel",
    "loadHistory",
    "loadRecords",
    "renderOfficeConfig",
    "chosenTemplate",
    "showCriteria",
    "ensureCourtEdictsModule",
    "ensureCourtHallsModule",
    "ensureCourtActions",
    "ensureCourtOverlays",
  ]) {
    assert.equal(
      vm.runInContext(`typeof ${fnName}`, ctx),
      "function",
      `${fnName} must be defined in index.html main script`,
    );
  }
});

