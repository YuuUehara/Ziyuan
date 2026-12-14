// Translation Workbench sub-panel bridges (整书质检、度支账本、六事勘校、译稿版本与原文内联术语桥接).
// Pure DOM rendering (createElement / textContent). Shared between `/assets/text-bridges.mjs` and `node --test`.

export function mountTextBridges({
  doc,
  win,
  $,
  api,
  toast,
  isAuthed,
  isViewer,
  getProjectId,
  getProject = () => null,
  getBlockId,
  getBlock,
  getHall,
  formatLocation,
  formatAdvice,
  readAssociations,
  selectWorkspaceTab,
  selectTextBlock,
  navigateToParagraph,
  gotoTask,
  onBatchIssued = () => {},
  onRenderNeoView,
  onInlineGlossaryUpdated,
  onVerificationViewChange = () => {},
  loadProjectQaMod = () => import("/assets/project-qa.mjs"),
  loadProjectUsageMod = () => import("/assets/project-usage.mjs"),
  loadVerificationMod = () => import("/assets/verification-panel.mjs"),
  loadTextVersionsMod = () => import("/assets/text-versions.mjs"),
  loadInlineGlossaryMod = () => import("/assets/glossary-inline.mjs"),
  loadBatchEnqueueMod = () => import("/assets/batch-enqueue.mjs"),
}) {
  let projectQaCtrl = null;
  let projectQaCtrlPromise = null;
  let projectQaResetScope = undefined;
  let qaNavigator = null;

  let projectUsageCtrl = null;
  let projectUsageCtrlPromise = null;
  let textUsageSummaryCache = null;

  let verificationCtrl = null;
  let verificationCtrlPromise = null;

  let textVersionsCtrl = null;
  let textVersionsCtrlPromise = null;

  let inlineGlossaryModPromise = null;
  let inlineGlossaryProjectId = null;
  let inlineGlossaryEntries = [];
  let inlineGlossaryReq = 0;

  let batchCtrl = null;
  let batchCtrlPromise = null;
  function ensureBatchController() {
    if (batchCtrl) return Promise.resolve(batchCtrl);
    if (!batchCtrlPromise) {
      batchCtrlPromise = loadBatchEnqueueMod()
        .then(({ createBatchEnqueueController }) => {
          batchCtrl = createBatchEnqueueController({
            doc,
            getById: $,
            getProjectId,
            getProject,
            isViewer: () => !isAuthed() || isViewer(),
            apiCall: api,
            formatLocation,
            formatError: (e) => formatAdvice(e?.body?.error || e?.message),
            onIssued: () => onBatchIssued(),
          });
          batchCtrl.syncChapters(getProject());
          return batchCtrl;
        })
        .catch((err) => {
          batchCtrlPromise = null;
          console.error(err);
          return null;
        });
    }
    return batchCtrlPromise;
  }
  $("batch-preview-run")?.addEventListener("click", () => {
    if (!batchCtrl) ensureBatchController().then((c) => c?.runPreview());
  });

  async function toggleProjectQaIgnore(entry, remove) {
    const project = getProjectId();
    if (!project) return;
    try {
      await api("/text/" + encodeURIComponent(project) + "/qa-ignores", {
        block: entry.block,
        paragraph: entry.paragraph || "",
        code: entry.code,
        note: remove ? "" : entry.note || "",
        remove: Boolean(remove),
      });
      const ctrl = await ensureProjectQaController();
      const report = await ctrl.run();
      if (report && qaNavigator?.isActive()) {
        const st = ctrl.getState();
        const filtered = st.filter
          ? (report.issues || []).filter((i) => i.code === st.filter)
          : report.issues || [];
        qaNavigator.update(filtered);
      }
    } catch (e) {
      const status = $("project-qa-status");
      if (status) {
        status.textContent =
          (remove ? "恢复检查失败：" : "标记忽略失败：") +
          formatAdvice(e?.body?.error || e?.message);
      }
    }
  }

  function ensureProjectQaController() {
    if (projectQaCtrl) return Promise.resolve(projectQaCtrl);
    if (!projectQaCtrlPromise) {
      projectQaCtrlPromise = loadProjectQaMod().then(
        ({ createProjectQaController, createQaNavigator }) => {
          qaNavigator = createQaNavigator({
            host: $("qa-nav-bar"),
            doc,
            formatLocation,
            onNavigate: (target) => navigateToParagraph(target),
            onIgnore: (issue) => toggleProjectQaIgnore(issue, false),
            isViewer: () => doc.body.classList.contains("viewer"),
          });
          projectQaCtrl = createProjectQaController({
            doc,
            getProjectId,
            fetchReport: (project) => api("/text/" + encodeURIComponent(project) + "/qa-report"),
            formatLocation,
            formatError: (e) => formatAdvice(e?.body?.error || e?.message),
            onNavigate: (target) => navigateToParagraph(target),
            onStartNav: (list, idx) => qaNavigator?.start(list, idx),
            onIgnore: (issue) => toggleProjectQaIgnore(issue, false),
            onUnignore: (entry) => toggleProjectQaIgnore(entry, true),
            isViewer: () => doc.body.classList.contains("viewer"),
            statusEl: $("project-qa-status"),
            summaryHost: $("project-qa-summary"),
            filtersHost: $("project-qa-filters"),
            issuesHost: $("project-qa-issues"),
          });
          return projectQaCtrl;
        },
      );
    }
    return projectQaCtrlPromise;
  }

  function resetProjectQa(projectId) {
    if (projectQaCtrl) {
      qaNavigator?.close();
      projectQaResetScope = projectId;
      projectQaCtrl.reset(projectId);
      return;
    }
    if (projectQaResetScope === projectId) return;
    projectQaResetScope = projectId;
    qaNavigator?.close();
    const status = $("project-qa-status");
    if (status) {
      status.textContent = projectId
        ? "点「运行整书质检」查看当前项目的全书质量总览。"
        : "选择项目后，点「运行整书质检」查看全书质量总览。";
    }
    $("project-qa-summary")?.replaceChildren();
    $("project-qa-filters")?.replaceChildren();
    $("project-qa-issues")?.replaceChildren();
  }

  async function runProjectQaReport() {
    const ctrl = await ensureProjectQaController();
    await ctrl.run();
  }

  async function exportProjectReviewReport(format = "md", bom = false) {
    const mod = await loadProjectQaMod();
    if (!mod?.downloadProjectReviewReport) return false;
    return mod.downloadProjectReviewReport({
      doc,
      fetchFn: (...args) => win.fetch(...args),
      projectId: getProjectId(),
      format,
      bom,
      statusEl: $("project-qa-status"),
      toast,
    });
  }

  function ensureProjectUsageController() {
    if (projectUsageCtrl) return Promise.resolve(projectUsageCtrl);
    if (!projectUsageCtrlPromise) {
      projectUsageCtrlPromise = loadProjectUsageMod()
        .then(({ createProjectUsageController, summarizeProjectUsage }) => {
          projectUsageCtrl = createProjectUsageController({
            doc,
            getProjectId,
            fetchUsage: (project) => api("/text/" + encodeURIComponent(project) + "/usage"),
            formatLocation,
            formatError: (e) => formatAdvice(e?.body?.error || e?.message),
            onInspectTask: (id) => gotoTask(id),
            onOpenBlock: (blk) => {
              selectWorkspaceTab("draft");
              selectTextBlock(blk);
            },
            onReportLoaded: (_project, report) => {
              textUsageSummaryCache = summarizeProjectUsage(report);
              if (getHall() === "neo") onRenderNeoView();
            },
            statusEl: $("project-usage-status"),
            summaryHost: $("project-usage-summary"),
            stagesHost: $("project-usage-stages"),
            tasksHost: $("project-usage-tasks"),
            notesHost: $("project-usage-notes"),
          });
          return projectUsageCtrl;
        })
        .catch((err) => {
          projectUsageCtrlPromise = null;
          console.error(err);
          return null;
        });
    }
    return projectUsageCtrlPromise;
  }

  function resetProjectUsage(projectId) {
    batchCtrl?.reset(projectId);
    if (textUsageSummaryCache && textUsageSummaryCache.project !== projectId) {
      textUsageSummaryCache = null;
    }
    if (projectUsageCtrl) {
      projectUsageCtrl.reset(projectId);
      return;
    }
    const status = $("project-usage-status");
    if (status) {
      status.textContent = projectId
        ? "点「查阅度支账本」按事件簿汇总本项目四阶段模型用量与估价。"
        : "选择项目后，点「查阅度支账本」查看四阶段模型用量与估价。";
    }
    $("project-usage-summary")?.replaceChildren();
    $("project-usage-stages")?.replaceChildren();
    $("project-usage-tasks")?.replaceChildren();
    $("project-usage-notes")?.replaceChildren();
  }

  async function runProjectUsageReport() {
    const ctrl = await ensureProjectUsageController();
    if (ctrl) await ctrl.run();
  }

  function ensureVerificationController() {
    if (verificationCtrl) return Promise.resolve(verificationCtrl);
    if (!verificationCtrlPromise) {
      verificationCtrlPromise = loadVerificationMod()
        .then(({ createVerificationController }) => {
          verificationCtrl = createVerificationController({
            doc,
            getScope: () => ({ project: getProjectId() || "", block: getBlockId() || "" }),
            getBlockStatus: () => getBlock()?.status || null,
            isViewer: () => doc.body.classList.contains("viewer"),
            readAssociations,
            apiCall: api,
            toast,
            formatLocation,
            getElement: $,
            onViewChange: onVerificationViewChange,
          });
          return verificationCtrl;
        })
        .catch((err) => {
          verificationCtrlPromise = null;
          console.error(err);
          return null;
        });
    }
    return verificationCtrlPromise;
  }

  async function loadVerification() {
    const ctrl = await ensureVerificationController();
    if (ctrl) await ctrl.load();
  }

  function renderVerification() {
    if (verificationCtrl) {
      verificationCtrl.render();
      return;
    }
    if (getProjectId() && getBlockId()) {
      ensureVerificationController().then((ctrl) => ctrl?.render());
    }
  }

  function ensureTextVersionsController() {
    if (textVersionsCtrl) return Promise.resolve(textVersionsCtrl);
    if (!textVersionsCtrlPromise) {
      textVersionsCtrlPromise = loadTextVersionsMod()
        .then(({ createTextVersionsController }) => {
          textVersionsCtrl = createTextVersionsController({
            doc,
            getScope: () => ({ project: getProjectId(), block: getBlockId() }),
            isViewer: () => !isAuthed() || isViewer(),
            apiCall: api,
            confirmAction: (msg) => win.confirm(msg),
            formatLocation,
            getElement: $,
          });
          textVersionsCtrl.bindEvents();
          return textVersionsCtrl;
        })
        .catch((err) => {
          textVersionsCtrlPromise = null;
          console.error(err);
          return null;
        });
    }
    return textVersionsCtrlPromise;
  }

  async function loadTextVersions() {
    const ctrl = await ensureTextVersionsController();
    if (ctrl) await ctrl.load();
  }

  function ensureInlineGlossaryMod() {
    if (!inlineGlossaryModPromise) inlineGlossaryModPromise = loadInlineGlossaryMod();
    return inlineGlossaryModPromise;
  }

  async function refreshInlineGlossaryFromMaterial(project, material) {
    if (!project || project !== getProjectId()) return;
    try {
      const mod = await ensureInlineGlossaryMod();
      if (project !== getProjectId()) return;
      inlineGlossaryProjectId = project;
      inlineGlossaryEntries = mod.extractInlineGlossaryEntries(material);
      onInlineGlossaryUpdated(project);
    } catch {}
  }

  async function ensureInlineGlossaryLoaded(project) {
    if (!project || !isAuthed() || inlineGlossaryProjectId === project) return;
    const req = ++inlineGlossaryReq;
    try {
      const [mod, view] = await Promise.all([
        ensureInlineGlossaryMod(),
        api("/text/" + encodeURIComponent(project) + "/materials?t=" + Date.now()),
      ]);
      if (req !== inlineGlossaryReq || project !== getProjectId()) return;
      inlineGlossaryProjectId = project;
      inlineGlossaryEntries = mod.extractInlineGlossaryEntries(view?.draft?.material || null);
      onInlineGlossaryUpdated(project);
    } catch {}
  }

  function getInlineGlossaryForProject(project) {
    if (project && inlineGlossaryProjectId !== project) {
      inlineGlossaryEntries = [];
      ensureInlineGlossaryLoaded(project);
    }
    return inlineGlossaryProjectId === project ? inlineGlossaryEntries : [];
  }

  $("project-qa-run")?.addEventListener("click", runProjectQaReport);
  $("project-review-report-md")?.addEventListener("click", () =>
    exportProjectReviewReport("md", false),
  );
  $("project-review-report-csv")?.addEventListener("click", () =>
    exportProjectReviewReport("csv", true),
  );
  $("materials-project-qa-jump")?.addEventListener("click", () => {
    selectWorkspaceTab("delivery");
    runProjectQaReport();
  });
  $("project-usage-run")?.addEventListener("click", runProjectUsageReport);
  $("materials-project-usage-jump")?.addEventListener("click", () => {
    selectWorkspaceTab("delivery");
    $("text-project-usage")?.scrollIntoView?.({ block: "nearest" });
    runProjectUsageReport();
  });

  const HUMAN_TOGGLE_KEY = "ziyuan-human-editor-enabled";
  function humanEditorEnabled() {
    try { return win.localStorage?.getItem(HUMAN_TOGGLE_KEY) !== "0"; } catch { return true; }
  }
  function syncModelDrawerForMode(enabled) {
    const drawer = $("text-model-drawer");
    if (drawer) drawer.open = !enabled;
  }
  function updateHumanModeBar({ hasDirty = false, project = null } = {}) {
    const bar = $("human-mode-bar");
    const host = $("text-human-editor");
    const drawer = $("text-model-drawer");
    if (!bar || !host) return;
    const projectId = getProjectId();
    const blockId = getBlockId();
    const hasBlock = !!(projectId && blockId);
    const enabled = humanEditorEnabled();
    bar.hidden = !hasBlock;
    host.hidden = !hasBlock || !enabled;
    if (drawer) drawer.hidden = !hasBlock;
    const toggle = $("human-editor-toggle");
    if (toggle) toggle.checked = enabled;
    const note = $("human-toggle-note");
    if (note) {
      note.textContent = enabled
        ? "当前优先显示人工逐段译稿；三栏对照与模型操作已收起在下方"
        : hasDirty
          ? "已收起（尚有未保存草稿，切回可继续保存）"
          : "已收起，当前优先显示三栏对照与模型译校";
    }
    const allBlocks = (project?.outline || []).flatMap((c) => c.blocks || []);
    const idx = blockId ? allBlocks.indexOf(blockId) : -1;
    const pos = $("block-nav-pos");
    const prev = $("block-prev");
    const next = $("block-next");
    if (pos) pos.textContent = idx >= 0 ? `第 ${idx + 1} / ${allBlocks.length} 组` : "";
    if (prev) prev.disabled = idx <= 0;
    if (next) next.disabled = idx < 0 || idx >= allBlocks.length - 1;
  }
  function setHumanEditorEnabled(on, persist = true, opts = {}) {
    if (persist) {
      try { win.localStorage?.setItem(HUMAN_TOGGLE_KEY, on ? "1" : "0"); } catch {}
    }
    syncModelDrawerForMode(on);
    updateHumanModeBar(opts);
  }

  return {
    resetProjectQa,
    runProjectQaReport,
    exportProjectReviewReport,
    resetProjectUsage,
    runProjectUsageReport,
    loadVerification,
    renderVerification,
    loadTextVersions,
    refreshInlineGlossaryFromMaterial,
    getInlineGlossaryForProject,
    humanEditorEnabled,
    updateHumanModeBar,
    setHumanEditorEnabled,
    syncBatchChapters: (proj) => batchCtrl?.syncChapters(proj),
    getQaNavigator: () => qaNavigator,
    getUsageSummaryCache: () => textUsageSummaryCache,
  };
}
