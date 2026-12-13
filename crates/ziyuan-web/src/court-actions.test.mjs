import test from "node:test";
import assert from "node:assert/strict";
import {
  isValidDependencyList,
  mountCourtActions,
  parseCsvList,
  parseDependencyIds,
} from "./court-actions.mjs";

test("court-actions parses CSV and DAG dependency ID lists strictly", () => {
  assert.deepEqual(parseCsvList("src/a.rs， src/b.rs, "), ["src/a.rs", "src/b.rs"]);
  assert.deepEqual(parseDependencyIds("#1, 2，#3"), [1, 2, 3]);
  assert.equal(isValidDependencyList([1, 2, 3]), true);
  assert.equal(isValidDependencyList([0, 2]), false);
  assert.equal(isValidDependencyList([NaN]), false);
});

test("court-actions mounts click delegate and renders kaocheng report safely via DOM", async () => {
  const byId = new Map();
  const docListeners = new Map();
  const makeNode = (tag) => {
    const listeners = new Map();
    return {
      tagName: tag.toUpperCase(),
      id: "",
      className: "",
      textContent: "",
      value: "",
      disabled: false,
      hidden: false,
      dataset: {},
      children: [],
      appendChild(c) { this.children.push(c); return c; },
      replaceChildren(...items) { this.children = [...items]; },
      addEventListener(type, fn) {
        if (!listeners.has(type)) listeners.set(type, []);
        listeners.get(type).push(fn);
      },
      async trigger(type, event = {}) {
        for (const fn of listeners.get(type) || []) await fn(event);
      },
    };
  };
  for (const id of ["kaocheng-btn", "recommend-result", "chronicle", "all-tasks"]) {
    const n = makeNode("div");
    n.id = id;
    byId.set(id, n);
  }
  const doc = {
    createElement: makeNode,
    querySelectorAll: () => [],
    addEventListener(type, fn) {
      if (!docListeners.has(type)) docListeners.set(type, []);
      docListeners.get(type).push(fn);
    },
  };
  const calls = [];
  let showAll = false;
  let refreshed = 0;
  mountCourtActions({
    doc,
    win: { confirm: () => true, prompt: () => null },
    $: (id) => byId.get(id) || null,
    tools: ["read_file"],
    api: async (path, body) => {
      calls.push({ path, body });
      if (path === "/kaocheng") return { report: "<script>safe</script>" };
      return {};
    },
    act: async (p) => p,
    toast: () => {},
    chronicle: () => {},
    preserve: () => {},
    render: () => {},
    refresh: () => { refreshed += 1; },
    loadHistory: async () => {},
    loadRecords: async () => {},
    renderOfficeConfig: () => {},
    chosenTemplate: () => null,
    showCriteria: () => {},
    downloadDuzhiExport: () => {},
    ensureCourtEdictsModule: async () => ({}),
    ensureCourtHallsModule: async () => ({}),
    getState: () => ({ mode: { code: "direct" }, retreat: false, tasks: [], officials: [] }),
    getSelected: () => null,
    setSelected: () => {},
    setShowAll: (v) => { showAll = v; },
    setPalaceLive: () => {},
    debating: {},
    diffPrefs: {},
  });

  await byId.get("kaocheng-btn").trigger("click");
  const pre = byId.get("recommend-result").children[0];
  assert.equal(pre.className, "kaocheng");
  assert.equal(pre.textContent, "<script>safe</script>");

  const approveBtn = Object.assign(makeNode("button"), { dataset: { approve: "9" } });
  approveBtn.closest = () => approveBtn;
  for (const fn of docListeners.get("click") || []) fn({ target: approveBtn });
  assert.equal(calls.some((c) => c.path === "/tasks/9/approve"), true);

  const allBtn = Object.assign(makeNode("button"), { id: "all-tasks" });
  allBtn.closest = () => allBtn;
  for (const fn of docListeners.get("click") || []) fn({ target: allBtn });
  assert.equal(showAll, true);
  assert.equal(refreshed, 1);
});
