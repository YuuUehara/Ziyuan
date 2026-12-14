import test from "node:test";
import assert from "node:assert/strict";
import { createTextModules } from "./text-modules.mjs";

test("createTextModules lazily loads sub-modules once and caches bridges", async () => {
  const loaded = [];
  let bridgesMounted = 0;
  const mods = createTextModules({
    doc: null,
    win: null,
    $: () => null,
    api: async () => ({}),
    toast: () => {},
    storage: null,
    isAuthed: () => true,
    isViewer: () => false,
    getHall: () => "translation",
    getSelectedTask: () => null,
    gotoTask: () => {},
    confirmAction: () => true,
    importMod: async (spec) => {
      loaded.push(spec);
      if (spec === "/assets/text-bridges.mjs") {
        return {
          mountTextBridges: () => ({
            resetProjectQa: () => {},
            runProjectQaReport: async () => {},
            loadTextVersions: async () => {},
          }),
        };
      }
      if (spec === "/assets/materials-panel.mjs") {
        return {
          mountMaterialsPanel: () => ({
            materialAdvice: (m) => `adv:${m}`,
            readMaterialsAssociations: () => ["a"],
          }),
        };
      }
      throw new Error(`unexpected ${spec}`);
    },
    getProjectId: () => "p1",
    getProject: () => null,
    getBlockId: () => "c0001-b0001",
    getBlock: () => null,
    getPickedParagraph: () => null,
    formatLocation: (id) => String(id),
    decodeImportedText: async () => "",
    selectWorkspaceTab: () => {},
    selectTextBlock: () => {},
    navigateToParagraph: async () => {},
    loadText: async () => {},
    loadTextProject: async () => {},
    onCreatedProject: async () => {},
    onRenderNeoView: () => {},
    onInlineGlossaryUpdated: () => {},
    onVerificationViewChange: () => {},
    onBridgesMounted: () => {
      bridgesMounted += 1;
    },
  });

  assert.equal(mods.materialAdvice("raw"), "raw");
  assert.deepEqual(mods.readMaterialsAssociations(), []);

  await mods.ensureMaterialsPanel();
  await mods.ensureMaterialsPanel();
  assert.equal(mods.materialAdvice("x"), "adv:x");
  assert.deepEqual(mods.readMaterialsAssociations(), ["a"]);

  const b1 = await mods.ensureTextBridges();
  const b2 = await mods.ensureTextBridges();
  assert.equal(b1, b2);
  assert.equal(mods.getBridges(), b1);
  assert.equal(bridgesMounted, 1);
  assert.deepEqual(loaded, [
    "/assets/materials-panel.mjs",
    "/assets/text-bridges.mjs",
  ]);
});
