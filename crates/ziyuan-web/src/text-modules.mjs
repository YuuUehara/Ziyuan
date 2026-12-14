// Lazy sub-module registry for Hanlin Translation Workbench (翰林院译书工作台子模块懒加载与桥接).
// Shared between `/assets/text-modules.mjs` and `node --test`.

export function createTextModules({
  doc,
  win,
  $,
  api,
  toast,
  storage,
  isAuthed,
  isViewer,
  getHall,
  getSelectedTask,
  gotoTask,
  confirmAction,
  importMod,
  getProjectId,
  getProject,
  getBlockId,
  getBlock,
  getPickedParagraph,
  formatLocation,
  decodeImportedText,
  selectWorkspaceTab,
  selectTextBlock,
  navigateToParagraph,
  loadText,
  loadTextProject,
  onCreatedProject,
  onRenderNeoView,
  onInlineGlossaryUpdated,
  onVerificationViewChange,
  onBridgesMounted,
}) {
  let textBridgesCtrl = null;
  let textBridgesPromise = null;
  let materialsPanelCtrl = null;
  let materialsPanelPromise = null;
  let textImportExportCtrl = null;
  let textImportExportPromise = null;
  let textRenderMod = null;
  let textRenderPromise = null;
  let newProjectDialogBound = false;
  let notesCtrl = null;
  let notesPromise = null;
  let memoryRefCtrl = null;
  let memoryRefPromise = null;

  function ensureMaterialsPanel() {
    if (materialsPanelCtrl) return Promise.resolve(materialsPanelCtrl);
    if (!materialsPanelPromise) {
      materialsPanelPromise = importMod("/assets/materials-panel.mjs")
        .then(({ mountMaterialsPanel }) => {
          materialsPanelCtrl = mountMaterialsPanel({
            doc,
            win,
            getById: $,
            api,
            isAuthed,
            isViewer,
            getProjectId,
            getProject,
            getBlockId,
            getBlock,
            getPickedParagraph,
            formatLocation,
            decodeImportedText,
            onNavigate: (anchor) => navigateToParagraph(anchor),
            onInlineGlossary: (project, material) =>
              ensureTextBridges().then((c) =>
                c?.refreshInlineGlossaryFromMaterial(project, material),
              ),
            onReloadProject: () => loadTextProject(),
          });
          return materialsPanelCtrl;
        })
        .catch((err) => {
          materialsPanelPromise = null;
          console.error(err);
          return null;
        });
    }
    return materialsPanelPromise;
  }

  function ensureMaterialsLoaded() {
    if (materialsPanelCtrl) materialsPanelCtrl.ensureMaterialsLoaded();
    else ensureMaterialsPanel().then((c) => c?.ensureMaterialsLoaded());
  }
  function renderMaterialsAssociations() {
    if (materialsPanelCtrl) materialsPanelCtrl.renderMaterialsAssociations();
  }
  function renderN2bHints() {
    if (materialsPanelCtrl) materialsPanelCtrl.renderN2bHints();
    else if (getProjectId() && getBlockId()) ensureMaterialsPanel().then((c) => c?.renderN2bHints());
  }
  function readMaterialsAssociations() {
    return materialsPanelCtrl ? materialsPanelCtrl.readMaterialsAssociations() : [];
  }
  function materialAdvice(message) {
    return materialsPanelCtrl ? materialsPanelCtrl.materialAdvice(message) : String(message || "");
  }

  function ensureTextBridges() {
    if (textBridgesCtrl) return Promise.resolve(textBridgesCtrl);
    if (!textBridgesPromise) {
      textBridgesPromise = importMod("/assets/text-bridges.mjs")
        .then(({ mountTextBridges }) => {
          textBridgesCtrl = mountTextBridges({
            doc,
            win,
            $,
            api,
            toast,
            isAuthed,
            isViewer,
            getProjectId,
            getProject,
            getBlockId,
            getBlock,
            getHall,
            formatLocation,
            formatAdvice: (msg) => materialAdvice(msg),
            readAssociations: () => readMaterialsAssociations(),
            selectWorkspaceTab,
            selectTextBlock,
            navigateToParagraph,
            gotoTask,
            onBatchIssued: () => loadTextProject(),
            onRenderNeoView: () => onRenderNeoView?.(),
            onInlineGlossaryUpdated,
            onVerificationViewChange,
          });
          onBridgesMounted?.(textBridgesCtrl);
          return textBridgesCtrl;
        })
        .catch((err) => {
          textBridgesPromise = null;
          console.error(err);
          return null;
        });
    }
    return textBridgesPromise;
  }

  function resetProjectQa(projectId) {
    if (textBridgesCtrl) textBridgesCtrl.resetProjectQa(projectId);
    else ensureTextBridges().then((c) => c?.resetProjectQa(projectId));
  }
  async function runProjectQaReport() {
    const c = await ensureTextBridges();
    if (c) await c.runProjectQaReport();
  }
  function resetProjectUsage(projectId) {
    if (textBridgesCtrl) textBridgesCtrl.resetProjectUsage(projectId);
    else ensureTextBridges().then((c) => c?.resetProjectUsage(projectId));
  }
  async function runProjectUsageReport() {
    const c = await ensureTextBridges();
    if (c) await c.runProjectUsageReport();
  }
  async function loadVerification() {
    const c = await ensureTextBridges();
    if (c) await c.loadVerification();
  }
  function renderVerification() {
    if (textBridgesCtrl) textBridgesCtrl.renderVerification();
    else if (getProjectId() && getBlockId()) ensureTextBridges().then((c) => c?.renderVerification());
  }
  async function loadTextVersions() {
    const c = await ensureTextBridges();
    if (c) await c.loadTextVersions();
  }

  function ensureTextImportExport() {
    if (textImportExportCtrl) return Promise.resolve(textImportExportCtrl);
    if (!textImportExportPromise) {
      textImportExportPromise = importMod("/assets/text-import-export.mjs").then((m) => {
        textImportExportCtrl = m.mountTextImportExport({
          doc,
          api,
          isAuthed,
          isViewer,
          getProjectId,
          getProject,
          formatLocation: (id) => formatLocation(id),
          decodeImportedText,
          onImported: () => loadText(),
        });
        return textImportExportCtrl;
      });
    }
    return textImportExportPromise;
  }
  function renderExport() {
    if (textImportExportCtrl) textImportExportCtrl.renderExport();
    else ensureTextImportExport().then((c) => c.renderExport());
  }
  function renderImport() {
    if (textImportExportCtrl) textImportExportCtrl.renderImport();
    else ensureTextImportExport().then((c) => c.renderImport());
  }

  function ensureTextRenderModule() {
    if (textRenderMod) return Promise.resolve(textRenderMod);
    if (!textRenderPromise) {
      textRenderPromise = importMod("/assets/text-render.mjs")
        .then((m) => {
          textRenderMod = m;
          if (!newProjectDialogBound) {
            newProjectDialogBound = true;
            m.mountNewProjectDialog({
              $,
              api,
              isViewer,
              onCreated: onCreatedProject,
            });
          }
          return m;
        })
        .catch((err) => {
          textRenderPromise = null;
          console.error(err);
          return null;
        });
    }
    return textRenderPromise;
  }

  function ensureNotesPanel() {
    if (notesCtrl) return Promise.resolve(notesCtrl);
    if (!notesPromise) {
      notesPromise = importMod("/assets/notes-panel.mjs").then((m) => {
        notesCtrl = m.mountNotesPanel({
          doc,
          api,
          isAuthed,
          isViewer,
          getSelection: () => ({
            project: getProjectId(),
            block: getBlockId(),
            paragraph: getPickedParagraph(),
          }),
          formatLocation: (id) => formatLocation(id),
          confirmAction,
        });
        return notesCtrl;
      });
    }
    return notesPromise;
  }
  async function loadNotes() {
    const ctrl = await ensureNotesPanel();
    await ctrl.load();
  }
  async function onNoteAction(action, id) {
    const ctrl = await ensureNotesPanel();
    await ctrl.onAction(action, id);
  }

  function ensureMemoryReferences() {
    if (memoryRefCtrl) return Promise.resolve(memoryRefCtrl);
    if (!memoryRefPromise) {
      memoryRefPromise = importMod("/assets/memory-references.mjs")
        .then(({ mountMemoryReferences }) => {
          memoryRefCtrl = mountMemoryReferences({
            doc,
            storage,
            getById: $,
            api,
            isViewer,
            getProjectId,
            getBlockId,
            getSelectedTask,
            formatLocation: (id) => formatLocation(id),
            onIssued: () => loadTextProject(),
          });
          return memoryRefCtrl;
        })
        .catch((err) => {
          memoryRefPromise = null;
          console.error(err);
          return null;
        });
    }
    return memoryRefPromise;
  }
  function invalidateReferences(clear = false) {
    if (memoryRefCtrl) memoryRefCtrl.invalidateReferences(clear);
  }
  function syncReferenceFacts(facts) {
    if (memoryRefCtrl) memoryRefCtrl.syncReferenceFacts(facts);
    else ensureMemoryReferences().then((c) => c?.syncReferenceFacts(facts));
  }
  function loadTaskReferences(task) {
    return ensureMemoryReferences().then((c) => c?.loadTaskReferences(task));
  }
  function loadMemoryStatus(facts) {
    return ensureMemoryReferences().then((c) => c?.loadMemoryStatus(facts));
  }

  return {
    ensureMaterialsPanel,
    ensureMaterialsLoaded,
    renderMaterialsAssociations,
    renderN2bHints,
    readMaterialsAssociations,
    materialAdvice,
    ensureTextBridges,
    resetProjectQa,
    runProjectQaReport,
    resetProjectUsage,
    runProjectUsageReport,
    loadVerification,
    renderVerification,
    loadTextVersions,
    ensureTextImportExport,
    renderExport,
    renderImport,
    ensureTextRenderModule,
    ensureNotesPanel,
    loadNotes,
    onNoteAction,
    ensureMemoryReferences,
    invalidateReferences,
    syncReferenceFacts,
    loadTaskReferences,
    loadMemoryStatus,
    getBridges: () => textBridgesCtrl,
    getRenderMod: () => textRenderMod,
    getMemoryRef: () => memoryRefCtrl,
  };
}
