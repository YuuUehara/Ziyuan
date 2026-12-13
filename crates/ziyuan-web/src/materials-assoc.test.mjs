import test from "node:test";
import assert from "node:assert/strict";
import {
  fallbackParseAssociations,
  createMaterialsAssocController,
} from "./materials-assoc.mjs";

test("fallbackParseAssociations parses persons, targets, and speaker kinds", () => {
  const map = new Map([
    ["p1", { persons: "per-1, per-2", targets: "per-2", speaker: "narration" }],
    ["p2", { persons: "", targets: "", speaker: "per-1" }],
    ["p3", { persons: "", targets: "", speaker: "" }],
  ]);
  assert.deepEqual(fallbackParseAssociations(map), [
    { paragraph: "p1", persons: ["per-1", "per-2"], targets: ["per-2"], speaker: { kind: "narration" } },
    { paragraph: "p2", persons: [], targets: [], speaker: { kind: "person", person_id: "per-1" } },
  ]);
});

test("createMaterialsAssocController renders read-only N2b hints and handles missing draft", async () => {
  const host = {
    dataset: {},
    children: [],
    replaceChildren(...nodes) {
      this.children = [...nodes];
    },
    append(...nodes) {
      this.children.push(...nodes);
    },
  };
  const doc = {
    createElement: (tag) => ({
      tagName: tag.toUpperCase(),
      className: "",
      textContent: "",
      children: [],
      append(...nodes) {
        this.children.push(...nodes);
      },
      setAttribute() {},
      addEventListener() {},
    }),
    querySelectorAll: () => [],
  };
  const ctrl = createMaterialsAssocController({
    doc,
    $: (id) => (id === "text-n2b-hints" ? host : null),
    api: async () => ({ workspace_id: "w1", draft: null }),
    getProjectId: () => "proj-1",
    getBlockId: () => "c0001-b0001",
    getBlock: () => null,
    getMaterialsEditor: () => null,
    getCollabMod: () => null,
    formatLocation: (id) => id,
    onNavigate: () => {},
  });
  await ctrl.renderN2bHints();
  assert.equal(host.children.length, 1);
  assert.match(host.children[0].textContent, /尚无本地资料草稿/);
});
