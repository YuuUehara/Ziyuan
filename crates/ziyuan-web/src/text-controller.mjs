// Hanlin Translation Workbench state & lifecycle controller (翰林院译书工作台状态编排与面板桥接).
// Shared between `/assets/text-controller.mjs` and `node --test`.
import { createTextModules } from "./text-modules.mjs";

export function mountTextController({
  doc = globalThis.document,
  win = globalThis.window,
  $,
  api,
  toast,
  isAuthed,
  isViewer,
  getHall,
  getSelectedTask,
  gotoTask,
  onRenderNeoView,
  storage = typeof localStorage !== "undefined" ? localStorage : null,
  sessionStore = typeof sessionStorage !== "undefined" ? sessionStorage : null,
  confirmAction = (msg) => win.confirm(msg),
  promptAction = (msg) => win.prompt(msg),
  importMod = (spec) => import(spec),
}) {
  let textProjects = null;
  let textProject = null;
  let textBlock = null;
  let textProjectId = null;
  let textBlockId = null;
  let textPicked = null;
  let textError = null;
  let textBusy = false;
  let textLoaded = false;
  let textOutlineFilter = "";

  let translationWorkspace = null;
  let translationRoutes = null;
  let textLocation = (id) => String(id ?? "");
  let importDecoderPromise = null;
  let textModulesPromise = null;

  let humanEditor = null;
  let humanEditorLoading = null;
  let humanEditorAttempt = 0;

  let verificationView = null;
  const {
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
    getBridges,
    getRenderMod,
    getMemoryRef,
  } = createTextModules({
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
    getProjectId: () => textProjectId,
    getProject: () => textProject,
    getBlockId: () => textBlockId,
    getBlock: () => textBlock,
    getPickedParagraph: () => textPicked,
    formatLocation: (id, local) => textLocation(id, local),
    decodeImportedText,
    selectWorkspaceTab,
    selectTextBlock,
    navigateToParagraph,
    loadText,
    loadTextProject,
    onCreatedProject: async (created) => {
      textProjectId = created.id;
      textBlockId = null;
      textProject = null;
      textBlock = null;
      win.history.replaceState(null, "", textHash());
      await loadText();
    },
    onRenderNeoView: () => onRenderNeoView?.(),
    onInlineGlossaryUpdated: (project) => {
      if (humanEditor && textBlock && textBlock.project === project) renderHumanEditor();
    },
    onVerificationViewChange: (v) => {
      verificationView = v;
    },
    onBridgesMounted: () => updateHumanModeBar(),
  });

  const textDrafts = (() => {
    try {
      return JSON.parse(sessionStore?.getItem("ziyuan-text-drafts") || "{}");
    } catch {
      return {};
    }
  })();

  function textDraftKey(paragraph) {
    return `${textProjectId}/${textBlockId}/${paragraph || ""}`;
  }
  function textDraftSave() {
    try {
      sessionStore?.setItem("ziyuan-text-drafts", JSON.stringify(textDrafts));
    } catch {}
  }

  function textSelection() {
    if (translationRoutes) return translationRoutes.parseTextRoute(win.location.hash);
    const parts = win.location.hash.slice(1).split("/");
    if (!["translation", "wuying"].includes(parts[0]) || parts[1] !== "text") return null;
    return { project: parts[2] || null, block: parts[3] || null };
  }
  function textHash() {
    if (translationRoutes) return translationRoutes.textRoute(textProjectId, textBlockId);
    return "#translation/text" + (textProjectId ? "/" + textProjectId : "") + (textBlockId ? "/" + textBlockId : "");
  }

  function selectWorkspaceTab(panel) {
    translationWorkspace?.select(panel);
    if (panel === "materials") ensureMaterialsLoaded();
  }

  async function decodeImportedText(buffer, label = "文件", sourceLanguage = null) {
    if (!importDecoderPromise) importDecoderPromise = importMod("/assets/import-decoder.mjs");
    const mod = await importDecoderPromise;
    return mod.decodeImportedText(buffer, label, sourceLanguage);
  }

  function ensureTextModules() {
    if (textModulesPromise) return textModulesPromise;
    textModulesPromise = Promise.all([
      importMod("/assets/translation-workspace.mjs").then(
        ({ mountWorkspace, parseTextRoute, textRoute, textLocation: locationLabel }) => {
          textLocation = locationLabel;
          translationRoutes = { parseTextRoute, textRoute };
          translationWorkspace = mountWorkspace($("text-card"));
          translationWorkspace.update({
            project: textProjectId,
            hasSource: !!textProject?.outline?.some((c) => c.blocks.length),
          });
          renderText();
        },
      ),
      importMod("/assets/continuity.mjs").then(({ mount }) =>
        mount({
          api,
          getSelection: () => ({
            project: textProjectId,
            block: textBlockId,
            paragraph: textPicked,
            sourceLanguage: textProject?.project?.source_language || null,
          }),
          getChapters: () =>
            (textProject?.outline || []).map((c) => ({
              id: c.chapter,
              title: c.title || textLocation(c.chapter),
            })),
          refresh: () => loadTextProject(),
          navigate: navigateToParagraph,
          isViewer,
        }),
      ),
      ensureTextRenderModule(),
      ensureTextBridges(),
      ensureMaterialsPanel(),
      ensureMemoryReferences(),
    ]).catch((e) => {
      textModulesPromise = null;
      console.error(e);
    });
    return textModulesPromise;
  }

  function humanEditorEnabled() {
    if (getBridges()) return getBridges().humanEditorEnabled();
    try {
      return storage?.getItem("ziyuan-human-editor-enabled") !== "0";
    } catch {
      return true;
    }
  }
  function updateHumanModeBar() {
    getBridges()?.updateHumanModeBar({
      hasDirty: !!humanEditor?.hasDirty?.(),
      project: textProject,
    });
  }
  function setHumanEditorEnabled(on, persist = true) {
    const bridges = getBridges();
    if (bridges) {
      bridges.setHumanEditorEnabled(on, persist, {
        hasDirty: !!humanEditor?.hasDirty?.(),
        project: textProject,
      });
    } else if (persist) {
      try {
        storage?.setItem("ziyuan-human-editor-enabled", on ? "1" : "0");
      } catch {}
    }
    if (on && textBlock) renderHumanEditor();
  }

  function stepTextBlock(delta) {
    const allBlocks = (textProject?.outline || []).flatMap((c) => c.blocks || []);
    const idx = textBlockId ? allBlocks.indexOf(textBlockId) : -1;
    if (idx + delta >= 0 && idx + delta < allBlocks.length) {
      selectTextBlock(allBlocks[idx + delta]);
    }
  }

  function loadHumanEditor() {
    if (humanEditor) return Promise.resolve(humanEditor);
    if (humanEditorLoading) return humanEditorLoading;
    const attempt = humanEditorAttempt++;
    humanEditorLoading = importMod(`/assets/human-editor.mjs${attempt ? `?retry=${attempt}` : ""}`)
      .then(
        (m) => {
          humanEditor = m.mountHumanEditor($("text-human-editor"), {
            api,
            isViewer,
            enableTmSuggest: true,
            onNext: (block) => selectTextBlock(block),
            onChanged: (project, block) => {
              if (project === textProjectId && block === textBlockId) loadTextProject();
              if (project === textProjectId && block === textBlockId) loadTextVersions();
            },
          });
          renderHumanEditor();
          renderMaterialsAssociations();
        },
        (e) => {
          const host = $("text-human-editor");
          if (host) {
            host.textContent =
              "人工编辑器加载失败（" + e.message + "）；刷新页面或重新选块后重试。";
          }
        },
      )
      .finally(() => {
        humanEditorLoading = null;
      });
    return humanEditorLoading;
  }

  function renderHumanEditor() {
    updateHumanModeBar();
    const b = textBlock;
    const bridges = getBridges();
    const glossaryEntries = bridges
      ? bridges.getInlineGlossaryForProject(textProjectId)
      : (textProjectId &&
          ensureTextBridges().then((c) => c?.getInlineGlossaryForProject(textProjectId)),
        []);
    const context =
      b && b.project === textProjectId && b.block === textBlockId
        ? {
            project: textProjectId,
            block: textBlockId,
            source: b.source?.paragraphs || [],
            glossaryEntries,
          }
        : null;
    if (humanEditor) humanEditor.update(context);
    else if (context) loadHumanEditor();
  }

  function confirmLeaveDirtyDraft(targetDesc, scope = "block") {
    const dirty =
      scope === "project"
        ? !!humanEditor?.hasDirty?.()
        : !!(humanEditor?.hasActiveDirty ? humanEditor.hasActiveDirty() : humanEditor?.hasDirty?.());
    if (!dirty) return true;
    return !!confirmAction(
      `当前译稿尚有未保存改动（页面暂存不会自动落盘）。确定${targetDesc}吗？`,
    );
  }

  async function navigateToParagraph(anchor) {
    if (!anchor) return;
    if (anchor.block && anchor.block !== textBlockId) {
      if (!confirmLeaveDirtyDraft("跳转到其他译稿组", "block")) return;
    }
    selectWorkspaceTab("draft");
    if (anchor.block && anchor.block !== textBlockId) {
      textBlockId = anchor.block;
      invalidateReferences(true);
      textPicked = anchor.paragraph || null;
      win.history.replaceState(null, "", textHash());
      await loadTextBlock();
    } else if (anchor.paragraph) {
      textPick(anchor.paragraph);
    }
    const preferHuman =
      anchor.kind === "draft" ||
      (!["translation", "history", "model"].includes(anchor.kind) && humanEditorEnabled());
    if (preferHuman) {
      setHumanEditorEnabled(true, anchor.kind === "draft");
      await loadHumanEditor();
      const paraNode =
        anchor.paragraph &&
        doc.querySelector('[data-human-para="' + win.CSS.escape(anchor.paragraph) + '"]');
      (paraNode || doc.querySelector("#text-human-editor"))?.scrollIntoView({ block: "center" });
      paraNode?.querySelector("textarea")?.focus?.();
    } else {
      const drawer = $("text-model-drawer");
      if (drawer) drawer.open = true;
      const paraNode =
        anchor.paragraph &&
        doc.querySelector('[data-text-para="' + win.CSS.escape(anchor.paragraph) + '"]');
      (paraNode || drawer || doc.querySelector("#human-mode-bar"))?.scrollIntoView({
        block: "center",
      });
    }
  }

  async function loadText() {
    try {
      const list = await api("/text");
      textProjects = list.projects || [];
      const wanted = textSelection();
      if (wanted && wanted.project && textProjects.some((p) => p.id === wanted.project)) {
        textProjectId = wanted.project;
        textBlockId = wanted.block;
      } else if (!textProjects.some((p) => p.id === textProjectId)) {
        textProjectId = textProjects.length ? textProjects[0].id : null;
        textBlockId = null;
      }
      textLoaded = true;
      await loadTextProject();
    } catch (e) {
      textError = `无法加载译书项目：${e.message}`;
      renderText();
    }
    await loadNotes();
  }

  async function loadTextProject() {
    const project = textProjectId;
    const mem = getMemoryRef();
    if (mem && mem.getReferenceScope() !== `${textProjectId}/${textBlockId}`) {
      syncReferenceFacts(undefined);
    }
    if (textProject?.project.id !== project) {
      textProject = null;
      textBlock = null;
      renderText();
    }
    textError = null;
    if (!mem || project !== mem.getMemoryProject()) loadMemoryStatus(null);
    resetProjectQa(project);
    resetProjectUsage(project);
    $("materials-proposals")?.replaceChildren();
    if (!textProjectId) {
      renderText();
      return;
    }
    try {
      const loaded = await api("/text/" + encodeURIComponent(project));
      if (project !== textProjectId) return;
      textProject = loaded;
      getBridges()?.syncBatchChapters(loaded);
      loadMemoryStatus(JSON.stringify(loaded));
      if ($("workspace-tab-materials")?.getAttribute("aria-selected") === "true") {
        ensureMaterialsLoaded();
      }
    } catch (e) {
      if (project !== textProjectId) return;
      loadMemoryStatus(null);
      textError = `无法加载项目：${e.message}`;
      textProject = null;
      textBlockId = null;
      renderText();
      return;
    }
    const blocks = (textProject.outline || []).flatMap((c) => c.blocks);
    if (!blocks.includes(textBlockId)) textBlockId = blocks.length ? blocks[0] : null;
    if (!textBlockId) {
      textBlock = null;
      renderText();
      return;
    }
    win.history.replaceState(null, "", textHash());
    await loadTextBlock();
  }

  function textPickedLoad() {
    try {
      return JSON.parse(sessionStore?.getItem("ziyuan-text-picked") || "{}")[textBlockId] || null;
    } catch {
      return null;
    }
  }
  function textPickedSave() {
    try {
      const map = JSON.parse(sessionStore?.getItem("ziyuan-text-picked") || "{}");
      if (textBlockId) map[textBlockId] = textPicked;
      sessionStore?.setItem("ziyuan-text-picked", JSON.stringify(map));
    } catch {}
  }

  async function loadTextBlock() {
    if (!textProjectId || !textBlockId) return;
    const project = textProjectId;
    const block = textBlockId;
    loadVerification();
    textError = null;
    try {
      const loaded = await api(
        `/text/${encodeURIComponent(project)}/blocks/${encodeURIComponent(block)}`,
      );
      if (project !== textProjectId || block !== textBlockId) return;
      syncReferenceFacts(JSON.stringify(loaded));
      textBlock = loaded;
      const paragraphs = ((textBlock.source && textBlock.source.paragraphs) || []).map((p) => p.id);
      if (!textPicked) textPicked = textPickedLoad();
      if (textPicked && !paragraphs.includes(textPicked)) textPicked = null;
    } catch (e) {
      if (project !== textProjectId || block !== textBlockId) return;
      textBlock = null;
      textError = `无法加载此块：${e.message}`;
    }
    renderText();
    loadTextVersions();
  }

  function selectTextBlock(block) {
    if (!block || block === textBlockId) return false;
    if (!confirmLeaveDirtyDraft("切换译稿组", "block")) return false;
    textBlockId = block;
    invalidateReferences(true);
    $("materials-proposals")?.replaceChildren();
    textPicked = null;
    win.history.replaceState(null, "", textHash());
    loadTextBlock();
    return true;
  }

  function textScrollers() {
    const card = $("text-card");
    return card
      ? [...card.querySelectorAll(".text-scroll, .text-outline, .text-note-list")]
      : [];
  }
  function renderText() {
    const card = $("text-card");
    if (!card) return;
    const kept = {};
    card.querySelectorAll("[data-keep]").forEach((el) => {
      kept[el.id] = el.type === "checkbox" ? el.checked : el.value;
    });
    const focused = card.contains?.(doc.activeElement) ? doc.activeElement.id : null;
    const scroll = textScrollers().map((el) => el.scrollTop);
    renderTextNow();
    for (const [id, value] of Object.entries(kept)) {
      const el = $(id);
      if (!el) continue;
      if (el.type === "checkbox") el.checked = value;
      else if (el.tagName !== "SELECT" || [...el.options].some((o) => o.value === value)) {
        el.value = value;
      }
    }
    textScrollers().forEach((el, i) => {
      if (scroll[i] != null) el.scrollTop = scroll[i];
    });
    if (focused && $(focused)) $(focused).focus();
    if (getHall() === "neo") onRenderNeoView?.();
  }

  function textZhupiItems() {
    return (textBlock && textBlock.zhupi && textBlock.zhupi.items) || {};
  }
  function textZhupiSaved(paragraph) {
    const note = textZhupiItems()[paragraph];
    return note ? note.text : "";
  }
  function textZhupiValue(paragraph) {
    return textDrafts[textDraftKey(paragraph)] ?? textZhupiSaved(paragraph);
  }
  function textParagraph(paragraph) {
    const all = (textBlock && textBlock.source && textBlock.source.paragraphs) || [];
    const found = all.find((p) => p.id === paragraph);
    return found ? found.text : "";
  }
  function textMessage(text, error = false) {
    const out = $("text-action-result");
    if (!out) return;
    out.textContent = text;
    out.classList.toggle("error", error);
  }
  function textPick(paragraph) {
    textPicked = paragraph;
    const source = $("note-source");
    if (source && paragraph) {
      const text = textParagraph(paragraph);
      source.value = text;
      if (text.length > 200 && $("note-new-kind")) $("note-new-kind").value = "passage";
    }
    const select = $("text-zhupi-para");
    if (select && paragraph) select.value = paragraph;
    const input = $("text-zhupi-input");
    if (input) input.value = textZhupiValue(paragraph);
    $("text-card")
      ?.querySelectorAll(".text-para[data-text-para]")
      .forEach((el) => {
        el.classList.toggle("picked", el.dataset.textPara === textPicked);
      });
    textPickedSave();
    updateNoteLink();
  }
  function updateNoteLink() {
    const link = $("note-link");
    if (!link) return;
    link.textContent = textProjectId
      ? `出处：项目 ${textProjectId.slice(0, 8)}…${textPicked || textBlockId ? " · " + textLocation(textPicked || textBlockId) : ""}`
      : "未选项目：札记不记出处，只存译法。";
  }

  function renderTextNow() {
    renderHumanEditor();
    renderN2bHints();
    renderImport();
    renderExport();
    const renderMod = getRenderMod();
    if (!renderMod) {
      ensureTextRenderModule().then((m) => {
        if (m) renderText();
      });
      return;
    }
    const { hasSource } = renderMod.renderTextWorkbenchDom({
      doc,
      $,
      isViewer: isViewer(),
      projects: textProjects,
      projectId: textProjectId,
      project: textProject,
      blockId: textBlockId,
      block: textBlock,
      picked: textPicked,
      error: textError,
      outlineFilter: textOutlineFilter,
      formatLocation: (id, local) => textLocation(id, local),
      getZhupiSaved: (id) => textZhupiSaved(id),
      getZhupiValue: (id) => textZhupiValue(id),
    });
    translationWorkspace?.update({ project: textProjectId, hasSource });
    renderVerification();
    updateNoteLink();
  }

  async function textAction(path, body, done) {
    if (textBusy || !isAuthed() || isViewer()) return false;
    textBusy = true;
    textMessage("正在处理…");
    try {
      const result = await api(path, body);
      textMessage(done(result));
      await loadTextProject();
      loadTextVersions();
      return true;
    } catch (e) {
      textMessage(`操作失败：${e.message}`, true);
      return false;
    } finally {
      textBusy = false;
    }
  }

  async function onTextAction(action) {
    const b = textBlock;
    if (!b || !isAuthed() || isViewer()) return;
    const memRef = getMemoryRef();
    if (["translate", "revise"].includes(action) && memRef?.hasPending()) {
      selectWorkspaceTab("materials");
      $("reference-panel")?.scrollIntoView({ block: "nearest" });
      textMessage("已有保存的参考确认；请先查询／重试同一次确认，不要重复下诏。", true);
      return;
    }
    if (["translate", "revise"].includes(action) && (memRef?.getSelectionCount() || 0) > 0) {
      selectWorkspaceTab("materials");
      if (action !== memRef.getReferenceKind()) {
        memRef.resetForKindMismatch(action);
        textMessage("用途已变化，已清除旧选择；请重新选择参考并预览。", true);
      } else {
        memRef.triggerPreview();
      }
      return;
    }
    const base = `/text/${encodeURIComponent(b.project)}/blocks/${encodeURIComponent(b.block)}`;
    const ids = (r) => (r.tasks || []).map((t) => "#" + t).join("、");
    switch (action) {
      case "zhupi-save":
      case "zhupi-clear": {
        const select = $("text-zhupi-para");
        const input = $("text-zhupi-input");
        if (!select || !input) return;
        const paragraph = select.value;
        const text = action === "zhupi-clear" ? "" : input.value;
        if (action === "zhupi-save" && !text.trim()) {
          textMessage("朱批为空：要清除请按「清除此段朱批」。", true);
          return;
        }
        const ok = await textAction(
          `${base}/zhupi`,
          { paragraph, text },
          () =>
            action === "zhupi-clear"
              ? `已清除${textLocation(paragraph)}的朱批。`
              : `已记下${textLocation(paragraph)}的朱批。`,
        );
        if (ok) {
          delete textDrafts[textDraftKey(paragraph)];
          textDraftSave();
        }
        break;
      }
      case "context-approve":
        await textAction(
          `/text/${encodeURIComponent(b.project)}/context/approve`,
          {},
          (r) => `上下文已批准为 v${r.version}；此后下诏用此版本。`,
        );
        break;
      case "translate":
        await textAction(
          `${base}/issue`,
          { kind: "translate" },
          (r) => `已下初译诏令 ${ids(r)}：只入队，须批红后执行。`,
        );
        break;
      case "review":
        await textAction(
          `${base}/issue`,
          { kind: "review" },
          (r) => `已下审校诏令 ${ids(r)}：只入队，须批红后执行。`,
        );
        break;
      case "revise":
        await textAction(
          `${base}/issue`,
          { kind: "revise" },
          (r) => `已下修订诏令 ${ids(r)}：只入队，须批红后执行。`,
        );
        break;
      case "finalize":
        await textAction(
          `${base}/finalize`,
          {},
          (r) => `已御览定稿（译稿 ${String(r.translation_hash).slice(0, 12)}…）。`,
        );
        break;
      case "reopen": {
        const reason = promptAction("退回重修的理由（单行；此后须下修订诏令）");
        if (reason === null) return;
        if (!reason.trim()) {
          textMessage("退回须写明理由。", true);
          return;
        }
        await textAction(
          `${base}/reopen`,
          { reason: reason.trim() },
          () => "已退回重修：此后须下修订诏令。",
        );
        break;
      }
      default:
    }
  }

  function bindDomEvents() {
    if ($("text-model-drawer")) $("text-model-drawer").open = !humanEditorEnabled();
    $("human-editor-toggle")?.addEventListener("change", (event) =>
      setHumanEditorEnabled(event.target.checked, true),
    );
    $("block-prev")?.addEventListener("click", () => stepTextBlock(-1));
    $("block-next")?.addEventListener("click", () => stepTextBlock(1));
    win.addEventListener("beforeunload", (event) => {
      if (humanEditor && humanEditor.hasDirty()) {
        event.preventDefault();
        event.returnValue = "";
      }
    });
    $("text-project")?.addEventListener("change", (event) => {
      const nextId = event.target.value || null;
      if (nextId === textProjectId) return;
      if (!confirmLeaveDirtyDraft("切换项目", "project")) {
        event.target.value = textProjectId || "";
        return;
      }
      textProjectId = nextId;
      textBlockId = null;
      textOutlineFilter = "";
      if ($("text-outline-filter")) $("text-outline-filter").value = "";
      invalidateReferences(true);
      textPicked = null;
      win.history.replaceState(null, "", textHash());
      loadTextProject();
    });
    $("text-card")?.addEventListener("click", (event) => {
      const tab = event.target.closest("[data-workspace-tab]");
      if (tab?.dataset.workspaceTab === "materials") ensureMaterialsLoaded();
      const action = event.target.closest("[data-text-action]");
      if (action) {
        onTextAction(action.dataset.textAction);
        return;
      }
      const note = event.target.closest("[data-note-action]");
      if (note) {
        onNoteAction(note.dataset.noteAction, note.dataset.noteId);
        return;
      }
      const block = event.target.closest("[data-text-block]");
      if (block) {
        selectTextBlock(block.dataset.textBlock);
        return;
      }
      const paragraph = event.target.closest("[data-text-para]");
      if (paragraph) {
        textPick(paragraph.dataset.textPara);
        return;
      }
      const goto = event.target.closest("[data-goto-task]");
      if (goto) gotoTask(goto.dataset.gotoTask);
    });
    $("text-card")?.addEventListener("input", (event) => {
      if (event.target.id === "text-zhupi-input") {
        textDrafts[textDraftKey($("text-zhupi-para").value)] = event.target.value;
        textDraftSave();
      } else if (event.target.id === "text-outline-filter") {
        textOutlineFilter = event.target.value || "";
        const renderMod = getRenderMod();
        if (renderMod?.renderTextOutlineDom) {
          renderMod.renderTextOutlineDom({
            doc,
            $,
            project: textProject,
            blockId: textBlockId,
            outlineFilter: textOutlineFilter,
            listLength: (textProjects || []).length,
            formatLocation: (id, local) => textLocation(id, local),
          });
        } else {
          renderText();
        }
      }
    });
    $("text-card")?.addEventListener("change", (event) => {
      if (event.target.id === "text-zhupi-para") {
        textPicked = event.target.value;
        const input = $("text-zhupi-input");
        if (input) input.value = textZhupiValue(textPicked);
        $("text-card")
          ?.querySelectorAll(".text-para[data-text-para]")
          .forEach((el) => {
            el.classList.toggle("picked", el.dataset.textPara === textPicked);
          });
        textPickedSave();
        updateNoteLink();
      }
    });
  }

  bindDomEvents();

  return {
    ensureTextModules,
    loadText,
    loadTextProject,
    selectWorkspaceTab,
    selectTextBlock,
    runProjectQaReport,
    runProjectUsageReport,
    materialAdvice,
    loadTaskReferences,
    textSelection,
    getTextState: () => ({
      textLoaded,
      textProjects,
      textProject,
      textProjectId,
      textUsageSummaryCache: getBridges()?.getUsageSummaryCache() || null,
    }),
    setTextProjectId: (id) => {
      textProjectId = id;
    },
    getQaNavigator: () => getBridges()?.getQaNavigator() || null,
    getVerificationView: () => verificationView,
  };
}
