import test from "node:test";
import assert from "node:assert/strict";
import {
  EDICT_FILTERS,
  STATUS_LABEL,
  needsEmperor,
  parseSchedulePayload,
  taskHtml,
  taskRow,
} from "./court-edicts.mjs";

function sampleTask(overrides = {}) {
  return {
    id: 7,
    department: "工部",
    status: "completed",
    text: "修复 <script>alert(1)</script> 解析边界\n附注",
    worker: "陈工",
    tool_calls: 3,
    tool_failures: 1,
    usage: { input: 500, output: 120, cache_read: 250 },
    budget: null,
    model: "demo-model",
    cost: null,
    detail: "已完成修复。",
    seal: { default: false, tools: ["read_file", "write_file"], scope: ["src"], mcp: [] },
    review: null,
    censure: null,
    changes: null,
    debates: [],
    suspicions: [],
    missing_sections: [],
    needs_approval: false,
    ...overrides,
  };
}

test("needsEmperor and EDICT_FILTERS classify attention, open, and closed tasks", () => {
  const state = { retreat: false, viewer: false };
  const pendingApproval = sampleTask({ id: 1, status: "pending", needs_approval: true });
  const unreviewed = sampleTask({ id: 2, status: "completed", review: null });
  const proposedChanges = sampleTask({
    id: 3,
    status: "completed",
    review: { verdict: "accept", label: "采纳", note: "" },
    changes: { state: "proposed", version: "v1", skipped: [], files: [] },
  });
  const running = sampleTask({ id: 4, status: "assigned" });
  const closed = sampleTask({
    id: 5,
    status: "completed",
    review: { verdict: "accept", label: "采纳", note: "好" },
  });

  assert.equal(needsEmperor(pendingApproval, state), true);
  assert.equal(needsEmperor(unreviewed, state), true);
  assert.equal(needsEmperor(proposedChanges, state), true);
  assert.equal(needsEmperor(running, state), false);
  assert.equal(needsEmperor(closed, state), false);
  assert.equal(needsEmperor(unreviewed, { retreat: true }), false);

  const attentionFilter = EDICT_FILTERS.find(([c]) => c === "attention")[2];
  assert.equal(attentionFilter(proposedChanges, state), true);
  assert.equal(STATUS_LABEL.completed, "已完成");
});

test("taskHtml and taskRow escape untrusted text and render diff hunks + revise drawer", () => {
  const state = { retreat: false, viewer: false, delta: false, departments: [{ code: "works", label: "工部" }], officials: [] };
  const t = sampleTask({
    changes: {
      state: "proposed",
      version: "abc123",
      skipped: [],
      files: [
        {
          path: "src/lib.rs",
          deleted: false,
          created: false,
          additions: 1,
          deletions: 1,
          base_hash: "sha256:1234567890abcdef",
          stale: false,
          hunks: [
            {
              number: 1,
              status: "pending",
              censure: { verdict: "reject", label: "驳回建议", note: "缺少 <边界> 检查" },
              lines: [
                { kind: "-", old: 10, new: null, spans: [{ text: "let x = 1;", token: "keyword", changed: true }] },
                { kind: "+", old: null, new: 10, spans: [{ text: "let x = 2;", token: "keyword", changed: true }] },
              ],
            },
          ],
        },
      ],
    },
    revise_draft: { scope: ["src"], run_tests: true, rejected_hunks: [1] },
  });

  const html = taskHtml(t, { state });
  assert.ok(!html.includes("<script>alert(1)</script>"), "raw script tag must be escaped");
  assert.ok(html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"));
  assert.ok(html.includes("取消勾选御史建议驳回的段"));
  assert.ok(html.includes("准奏落盘"));
  assert.ok(html.includes("打回再改一轮"));
  assert.ok(html.includes("缓存命中 250 [50%]"));

  const row = taskRow(t, { selected: 7, state });
  assert.ok(row.includes("selected"));
  assert.ok(row.includes("待准奏"));
  assert.ok(!row.includes("<script>"));
});

test("parseSchedulePayload validates positive integers and node dependency indices", () => {
  const makeNode = (values) => ({
    querySelector: (sel) => {
      const m = sel.match(/\[name="([^"]+)"\]/);
      return values[m[1]];
    },
  });
  const ok = parseSchedulePayload(
    [
      makeNode({
        worker: { value: "4" },
        text: { value: "检查存储" },
        dependencies: { value: "" },
        attempts: { value: "2" },
        deadline: { value: "" },
        budget: { value: "5000" },
        artifact: { value: "docs/a.md" },
        approval_required: { checked: false },
        idempotency_key: { value: "step-1" },
      }),
      makeNode({
        worker: { value: "5" },
        text: { value: "汇总报告" },
        dependencies: { value: "1" },
        attempts: { value: "" },
        deadline: { value: "" },
        budget: { value: "" },
        artifact: { value: "" },
        approval_required: { checked: true },
        idempotency_key: { value: "" },
      }),
    ],
    true,
  );
  assert.equal(ok.parallel_writes, true);
  assert.deepEqual(ok.schedule[1].dependencies, [1]);
  assert.equal(ok.schedule[0].attempts, 2);

  assert.throws(
    () =>
      parseSchedulePayload(
        [
          makeNode({
            worker: { value: "4" },
            text: { value: "坏依赖" },
            dependencies: { value: "abc" },
            attempts: { value: "" },
            deadline: { value: "" },
            budget: { value: "" },
            artifact: { value: "" },
            approval_required: { checked: false },
            idempotency_key: { value: "" },
          }),
        ],
        false,
      ),
    /依赖须为节点序号/,
  );
});
