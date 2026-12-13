import test from "node:test";
import assert from "node:assert/strict";
import { connectCourtEvents, formatDurationMs, renderToolHistoryList } from "./court-events.mjs";

test("court-events formats durations and tracks SSE tool trajectory", () => {
  assert.equal(formatDurationMs(420), "420ms");
  assert.equal(formatDurationMs(2500), "2.5s");
  assert.equal(formatDurationMs(75000), "1m15.0s");

  const listeners = new Map();
  class FakeES {
    constructor(url) { this.url = url; }
    addEventListener(k, fn) { listeners.set(k, fn); }
  }
  const summaryEl = { textContent: "" };
  const ulEl = { textContent: "", children: [], replaceChildren(...xs) { this.children = [...xs]; }, appendChild(c) { this.children.push(c); } };
  const histEl = { querySelector: (s) => (s === "summary" ? summaryEl : ulEl) };
  const streamEl = { textContent: "", scrollTop: 0, scrollHeight: 50 };
  const badgeEl = { textContent: "", hidden: true };
  const byId = {
    "tool-history-3": histEl,
    "stream-3": streamEl,
    "tool-live-3": badgeEl,
  };
  const doc = {
    createElement() {
      return { className: "", textContent: "", children: [], appendChild(c) { this.children.push(c); } };
    },
  };
  const streams = {};
  const activeTools = {};
  const toolHistory = {};
  const toasts = [];
  connectCourtEvents({
    doc,
    EventSourceCtor: FakeES,
    $: (id) => byId[id] || null,
    streams,
    activeTools,
    toolHistory,
    debating: {},
    getPalaceLive: () => null,
    getSelected: () => "3",
    refresh: () => {},
    preserve: () => {},
    render: () => {},
    toast: (m, err) => toasts.push({ m, err }),
  });

  listeners.get("tool")({ data: JSON.stringify({ task: 3, step: 1, phase: "started", tool: "rank_code", summary: "auth" }) });
  assert.equal(badgeEl.hidden, false);
  assert.match(badgeEl.textContent, /rank_code auth/);

  listeners.get("tool")({ data: JSON.stringify({ task: 3, step: 1, phase: "finished", tool: "rank_code", ok: true, duration_ms: 150 }) });
  assert.equal(badgeEl.hidden, true);
  assert.equal(summaryEl.textContent, "工具执行轨迹（1 条记录）");
  assert.equal(ulEl.children.length, 1);

  listeners.get("run_error")({ data: JSON.stringify({ error: "boom" }) });
  assert.deepEqual(toasts, [{ m: "boom", err: true }]);

  renderToolHistoryList(doc, histEl, toolHistory[3]);
  assert.equal(ulEl.children.length, 1);
});
