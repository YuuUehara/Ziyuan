import test from "node:test";
import assert from "node:assert/strict";
import { mountCourtShell } from "./court-shell.mjs";

function makeStubDoc() {
  const byId = new Map();
  const makeEl = (id = "") => {
    const cls = new Set();
    return {
      id,
      hidden: false,
      disabled: false,
      value: "",
      innerHTML: "",
      textContent: "",
      dataset: {},
      classList: {
        toggle(c, f) {
          if (f === undefined) {
            if (cls.has(c)) cls.delete(c);
            else cls.add(c);
          } else if (f) cls.add(c);
          else cls.delete(c);
        },
        contains(c) {
          return cls.has(c);
        },
      },
      addEventListener() {},
      append() {},
      insertAdjacentHTML() {},
      focus() {},
      querySelector() {
        return null;
      },
    };
  };
  const $ = (id) => {
    if (!byId.has(id)) byId.set(id, makeEl(id));
    return byId.get(id);
  };
  return { doc: { body: makeEl("body") }, $, byId };
}

test("mountCourtShell renders header telemetry, cache hit ratio, and viewer class", () => {
  const { doc, $, byId } = makeStubDoc();
  const state = {
    viewer: true,
    retreat: false,
    mode: { code: "cabinet", label: "内阁制" },
    modes: [{ code: "cabinet", label: "内阁制" }],
    open_total: 1,
    task_total: 2,
    usage: { input: 1000, output: 200, cache_read: 500 },
    cost: "$0.01",
    treasury: null,
    watching: false,
    running: false,
    github: null,
    departments: [],
    offices: [],
    vacancies: [],
    templates: [],
    tasks: [],
    palace: null,
  };
  const shell = mountCourtShell({
    doc,
    win: { fetch: async () => ({ ok: true }) },
    $,
    esc: (s) => String(s ?? ""),
    fmt: (n) => String(n),
    api: async () => ({}),
    act: async (p) => p,
    toast: () => {},
    preserve: (fn) => fn(),
    getState: () => state,
    getHall: () => "fengtian",
    getShowAll: () => false,
    getPalaceLive: () => null,
    streams: {},
    activeTools: {},
    toolHistory: {},
    debating: {},
    diffPrefs: { layout: "unified", engine: "builtin" },
    ensureCourtEdictsModule: async () => ({
      EDICT_FILTERS: [["all", "全部", () => true], ["attention", "待理会", () => false]],
      taskRow: () => "",
      taskHtml: () => "",
      needsEmperor: () => false,
      statusLabel: (s) => String(s),
    }),
    ensureCourtHallsModule: async () => null,
    loadTaskReferences: () => {},
    onRenderNeoView: () => {},
  });
  shell.render();
  assert.equal(doc.body.classList.contains("viewer"), true);
  assert.equal(byId.get("mode-label").textContent, "内阁制");
  assert.equal(byId.get("usage-total").textContent, "1200");
  assert.match(byId.get("cost-total").textContent, /缓存命中 50%/);
  assert.equal(byId.get("run-btn").disabled, false);
});
