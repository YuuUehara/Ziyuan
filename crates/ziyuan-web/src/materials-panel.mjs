// Local Materials Panel controller module (本地资料编辑、校验、TBX/CSV/跨卷资料包、临时关联、段旁提示、块级检查与评论).
// Pure DOM rendering (createElement / textContent). Shared between `/assets/materials-panel.mjs` and `node --test`.

function el(doc, tag, className = "", text = null) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== null && text !== undefined) node.textContent = String(text);
  return node;
}

export function fallbackMaterialAdvice(message) {
  const msg = String(message || "");
  if (/请求身份已被不同内容使用|修订冲突|冲突/.test(msg)) {
    return msg + " 下一步：重新读取服务器资料；当前输入可先导出备份，再决定保留哪一份。";
  }
  if (/尚无本地资料草稿/.test(msg)) {
    return msg + " 下一步：先新增一条术语或人物，保存草稿，再准备生产资料。";
  }
  if (/不是有效 JSON|JSON 无效|格式不对/.test(msg)) {
    return msg + " 下一步：检查括号和逗号；可先导出备份再修改。";
  }
  if (/准备.*失败|准备生产资料/.test(msg)) {
    return msg + " 下一步：先保存并通过校验，再点「准备生产资料」。";
  }
  return msg;
}

export function fallbackParseAssociations(assocMap) {
  const out = [];
  for (const [paragraph, value] of assocMap) {
    const persons = String(value.persons || "").split(",").map((s) => s.trim()).filter(Boolean);
    const targets = String(value.targets || "").split(",").map((s) => s.trim()).filter(Boolean);
    const speakerText = String(value.speaker || "").trim();
    let speaker;
    if (speakerText === "narration") speaker = { kind: "narration" };
    else if (speakerText === "unknown") speaker = { kind: "unknown" };
    else if (speakerText) speaker = { kind: "person", person_id: speakerText };
    if (persons.length || targets.length || speaker) {
      out.push({ paragraph, persons, targets, speaker });
    }
  }
  return out;
}

export function mountMaterialsPanel({
  doc,
  win,
  getById,
  api,
  fetchFn = (u, opts) => win.fetch(u, opts),
  isAuthed,
  isViewer,
  getProjectId,
  getProject,
  getBlockId,
  getBlock,
  getPickedParagraph,
  formatLocation,
  decodeImportedText,
  onNavigate,
  onInlineGlossary,
  onReloadProject,
  loadMaterialsEditorMod = (attempt) =>
    import(`/assets/materials-editor.mjs${attempt ? `?retry=${attempt}` : ""}`),
  loadMaterialsCollabMod = () => import("/assets/materials-collab.mjs"),
}) {
  const $ = getById || ((id) => doc.getElementById(id));
  let materialsEditor = null;
  let materialsEditorLoading = null;
  let materialsEditorAttempt = 0;
  let materialsLoadedProject = null;
  let materialsLoadingProject = null;
  let materialsCollabMod = null;
  let materialsCollabPromise = null;
  let materialsAssoc = new Map();
  let materialsAssocProject = null;
  let assocPersonLabels = new Map();
  let n2bKey = null;
  let materialsSaveRequest = null;
  let qaIssues = [];

  function ensureCollabMod() {
    if (materialsCollabMod) return Promise.resolve(materialsCollabMod);
    if (!materialsCollabPromise) {
      materialsCollabPromise = loadMaterialsCollabMod().then((m) => (materialsCollabMod = m));
    }
    return materialsCollabPromise;
  }

  function materialAdvice(message) {
    if (materialsCollabMod?.formatMaterialAdvice) {
      return materialsCollabMod.formatMaterialAdvice(message);
    }
    return fallbackMaterialAdvice(message);
  }

  function setMaterialState(kind, text) {
    const id =
      kind === "save"
        ? "materials-save-state"
        : kind === "session"
          ? "materials-session-state"
          : "materials-validate-state";
    const node = $(id);
    if (node) node.textContent = text;
  }

  function hideMaterialsRecovery() {
    const restore = $("materials-restore");
    const discard = $("materials-discard");
    if (restore) restore.hidden = true;
    if (discard) discard.hidden = true;
  }

  function renderMaterialsState() {
    const st = materialsEditor?.modelState?.();
    if (!st) return;
    const bits = [];
    bits.push("服务器修订：" + (st.revision ? st.revision.slice(0, 12) + "…" : "无草稿"));
    bits.push("本地未保存：" + (st.dirty ? "是" : "否"));
    if (st.mirrorError) bits.push("页面暂存不可用");
    const recovery = materialsEditor?.recovery?.();
    if (recovery) bits.push("有页面暂存可恢复");
    const statusEl = $("materials-status");
    if (statusEl) statusEl.textContent = bits.join("｜");
  }

  function readMaterialsAssociations() {
    if (materialsCollabMod?.parseMaterialsAssociations) {
      return materialsCollabMod.parseMaterialsAssociations(materialsAssoc);
    }
    return fallbackParseAssociations(materialsAssoc);
  }

  function renderAssocTags(box) {
    if (!box) return;
    const input = box.querySelector?.("input");
    const host = box.querySelector?.(".assoc-tags");
    if (!input || !host) return;
    const values = String(input.value || "").split(",").map((s) => s.trim()).filter(Boolean);
    host.replaceChildren(
      ...values.map((value) => {
        const chip = el(doc, "span", "assoc-tag");
        chip.append(assocPersonLabels.get(value) || value);
        const remove = el(doc, "button", "assoc-tag-x", "×");
        remove.type = "button";
        remove.setAttribute("aria-label", "移除 " + value);
        remove.addEventListener("click", () => {
          const rest = String(input.value || "")
            .split(",")
            .map((s) => s.trim())
            .filter((s) => s && s !== value);
          input.value = rest.join(",");
          input.dispatchEvent(new Event("input", { bubbles: true }));
        });
        chip.append(remove);
        return chip;
      }),
    );
  }

  function fillAssocDatalists() {
    const persons = materialsEditor?.previewState?.()?.material?.persons || [];
    const labels = new Map(persons.map((p) => [p.person_id, p.name || p.person_id]));
    assocPersonLabels = labels;
    const ids = persons.map((p) => p.person_id).filter(Boolean);
    const personList = $("assoc-person-ids");
    if (personList) {
      personList.replaceChildren(
        ...ids.map((id) => {
          const o = doc.createElement("option");
          o.value = id;
          o.label = labels.get(id);
          return o;
        }),
      );
    }
    const speakerList = $("assoc-speaker-ids");
    if (speakerList) {
      speakerList.replaceChildren(
        ...["narration", "unknown", ...ids].map((id) => {
          const o = doc.createElement("option");
          o.value = id;
          o.label = labels.get(id) || id;
          return o;
        }),
      );
    }
    const makeOpt = (label, value) => {
      const o = doc.createElement("option");
      o.value = value;
      o.textContent = label;
      return o;
    };
    for (const select of doc.querySelectorAll?.("select.assoc-pick") || []) {
      const current = select.value;
      const field = select.dataset.pick;
      const options = ["persons", "targets"].includes(field)
        ? ids.map((id) => [id, labels.get(id) ? labels.get(id) + "（" + id + "）" : id])
        : [
            ["narration", "旁白（narration）"],
            ["unknown", "未知（unknown）"],
            ...ids.map((id) => [id, labels.get(id) ? labels.get(id) + "（" + id + "）" : id]),
          ];
      const placeholder = field === "persons" ? "选人物" : field === "targets" ? "选对象" : "选说话人";
      if (field !== "speaker") {
        select.multiple = ids.length > 0;
        select.size = ids.length > 0 ? Math.min(3, ids.length + 1) : 1;
      }
      select.replaceChildren(
        makeOpt(placeholder, ""),
        ...options.map(([value, label]) => makeOpt(label, value)),
      );
      select.value = options.some(([value]) => value === current) ? current : "";
    }
    for (const box of doc.querySelectorAll?.(".assoc-field") || []) renderAssocTags(box);
  }

  function associationRow(paragraph) {
    const row = el(doc, "div", "assoc-row");
    row.dataset.assocId = paragraph.id;
    const label = el(doc, "label", "", formatLocation(paragraph.id));
    const make = (placeholder, field) => {
      const input = doc.createElement("input");
      input.type = "text";
      input.placeholder = placeholder;
      input.dataset.field = field;
      input.addEventListener("input", () => {
        const saved = materialsAssoc.get(paragraph.id) || { persons: "", targets: "", speaker: "" };
        materialsAssoc.set(paragraph.id, { ...saved, [field]: input.value });
        renderAssocTags(input.closest?.(".assoc-field"));
      });
      return input;
    };
    const persons = make("人物 ID", "persons");
    persons.setAttribute("list", "assoc-person-ids");
    const targets = make("称呼对象 ID", "targets");
    targets.setAttribute("list", "assoc-person-ids");
    const speaker = make("说话人（选填）", "speaker");
    speaker.setAttribute("list", "assoc-speaker-ids");

    const pick = (field, placeholder) => {
      const select = el(doc, "select", "assoc-pick");
      select.dataset.pick = field;
      select.setAttribute("aria-label", placeholder);
      const opt = doc.createElement("option");
      opt.value = "";
      opt.textContent = placeholder;
      select.append(opt);
      select.addEventListener("change", () => {
        const chosen =
          field === "speaker" ? [select.value] : [...(select.selectedOptions || [])].map((o) => o.value);
        if (!chosen.some(Boolean)) return;
        const input = field === "speaker" ? speaker : field === "persons" ? persons : targets;
        if (field === "speaker") {
          input.value = select.value;
        } else {
          const parts = String(input.value || "").split(",").map((s) => s.trim()).filter(Boolean);
          for (const value of chosen) if (value && !parts.includes(value)) parts.push(value);
          input.value = parts.join(",");
        }
        input.dispatchEvent(new Event("input", { bubbles: true }));
        if (select.multiple) {
          for (const option of select.options || []) option.selected = false;
        } else {
          select.value = "";
        }
      });
      return select;
    };

    const fieldBox = (input, select) => {
      const box = el(doc, "div", "assoc-field");
      const tags = el(doc, "div", "assoc-tags");
      box.append(input, select, tags);
      queueMicrotask(() => renderAssocTags(box));
      return box;
    };

    row.append(
      label,
      fieldBox(persons, pick("persons", "选人物")),
      fieldBox(targets, pick("targets", "选对象")),
      fieldBox(speaker, pick("speaker", "选说话人")),
    );
    return row;
  }

  function renderMaterialsAssociations() {
    const host = $("materials-associations");
    if (!host) return;
    const project = getProjectId();
    if (project !== materialsAssocProject) {
      materialsAssocProject = project;
      materialsAssoc.clear();
      host.replaceChildren();
    }
    const paragraphs = getBlock()?.source?.paragraphs;
    if (!Array.isArray(paragraphs) || !paragraphs.length) {
      host.replaceChildren();
      return;
    }
    let title = host.querySelector?.('[data-role="assoc-title"]');
    if (!title) {
      title = el(
        doc,
        "p",
        "hint",
        "临时关联（只用于本次预览，不保存）：人物与称呼对象选或填人物 ID，多个用逗号分隔；说话人可选旁白、未知或人物 ID。",
      );
      title.dataset.role = "assoc-title";
      host.prepend(title);
    }
    const wanted = new Set(paragraphs.map((p) => p.id));
    const existing = new Map();
    for (const row of [...(host.querySelectorAll?.("[data-assoc-id]") || [])]) {
      if (!wanted.has(row.dataset.assocId)) row.remove();
      else existing.set(row.dataset.assocId, row);
    }
    fillAssocDatalists();
    for (const paragraph of paragraphs) {
      const saved = materialsAssoc.get(paragraph.id) || { persons: "", targets: "", speaker: "" };
      let row = existing.get(paragraph.id);
      if (!row) {
        row = associationRow(paragraph);
        host.append(row);
      }
      const inputs = row.querySelectorAll?.("input") || [];
      if (inputs[0] && inputs[0].value !== saved.persons) inputs[0].value = saved.persons;
      if (inputs[1] && inputs[1].value !== saved.targets) inputs[1].value = saved.targets;
      if (inputs[2] && inputs[2].value !== saved.speaker) inputs[2].value = saved.speaker;
    }
    fillAssocDatalists();
  }

  async function renderN2bHints() {
    const host = $("text-n2b-hints");
    if (!host) return;
    const project = getProjectId();
    const block = getBlockId();
    if (!project || !block) {
      host.replaceChildren();
      host.dataset.key = "";
      return;
    }
    const epoch = {};
    n2bKey = epoch;
    try {
      const view = await api("/text/" + encodeURIComponent(project) + "/materials");
      if (n2bKey !== epoch) return;
      const draft = view.draft;
      const associations = readMaterialsAssociations();
      const key =
        project + "/" + block + "/" + (draft?.revision || "none") + "/" + JSON.stringify(associations);
      if (host.dataset.key === key) return;
      host.dataset.key = key;
      host.replaceChildren();
      const hint = el(doc, "p", "hint");
      if (!draft) {
        hint.textContent = "段旁提示：尚无本地资料草稿（只读；不影响生产）。";
        host.append(hint);
        return;
      }
      const result = await api("/text/" + encodeURIComponent(project) + "/materials/preview", {
        workspace_id: view.workspace_id,
        material: draft.material,
        block,
        associations,
      });
      if (n2bKey !== epoch) return;
      const applicable = result.report?.applicable || {};
      const terms = applicable.terms || [];
      const persons = applicable.persons || [];
      if (!terms.length && !persons.length) {
        hint.textContent = "段旁提示：当前块没有适用的本地术语或人物（只读）。";
      } else {
        hint.append("段旁提示（只读，未批准，不外发）：");
        const addGroup = (label, items, idKey) => {
          hint.append(label + "：");
          items.forEach((item, index) => {
            if (index) hint.append("；");
            const button = el(doc, "button", "link-button", item[idKey]);
            button.type = "button";
            const paraLabels = (item.paragraphs || []).map((p) => formatLocation(p)).join("、");
            button.title = "定位到段落 " + paraLabels;
            button.addEventListener("click", () => {
              const first = (item.paragraphs || [])[0];
              if (first) onNavigate({ block, paragraph: first });
            });
            hint.append(button, "（" + paraLabels + "）");
          });
        };
        if (terms.length) addGroup("术语", terms, "term_id");
        if (persons.length) {
          if (terms.length) hint.append("｜");
          const names = new Map(
            (materialsEditor?.previewState?.()?.material?.persons || []).map((p) => [p.person_id, p.name]),
          );
          addGroup(
            "人物",
            persons.map((p) => ({
              ...p,
              person_id: names.get(p.person_id)
                ? names.get(p.person_id) + "（" + p.person_id + "）"
                : p.person_id,
            })),
            "person_id",
          );
        }
      }
      host.append(hint);
    } catch (e) {
      if (n2bKey !== epoch) return;
      const hint = el(doc, "p", "hint", "段旁提示暂不可用：" + (e.body?.error || e.message));
      host.replaceChildren(hint);
    }
  }

  function loadMaterialsEditor() {
    if (materialsEditor || materialsEditorLoading) return;
    const attempt = materialsEditorAttempt++;
    materialsEditorLoading = loadMaterialsEditorMod(attempt)
      .then(
        (m) => {
          materialsEditor = m.mountMaterialEditor($("text-materials-editor"), {
            storage: win.sessionStorage,
            confirm: (message) => win.confirm(message),
            viewer: () => !isAuthed() || isViewer(),
          });
          loadMaterialsView();
        },
        (e) => {
          materialsLoadingProject = null;
          const st = $("materials-status");
          if (st) st.textContent = "本地资料编辑器加载失败（" + e.message + "）；刷新页面后重试。";
        },
      )
      .finally(() => {
        materialsEditorLoading = null;
      });
  }

  async function loadMaterialsView() {
    const project = getProjectId();
    if (!project) {
      const st = $("materials-status");
      if (st) st.textContent = "请先选择项目。";
      return;
    }
    materialsLoadingProject = project;
    if (!materialsEditor) {
      loadMaterialsEditor();
      return;
    }
    const statusEl = $("materials-status");
    if (statusEl) statusEl.textContent = "正在读取本地资料…";
    try {
      const ticket = materialsEditor.beginReceive();
      const view = await api("/text/" + encodeURIComponent(project) + "/materials?t=" + Date.now());
      if (project !== getProjectId()) return;
      materialsLoadedProject = project;
      materialsEditor.update(view, ticket);
      onInlineGlossary(project, view?.draft?.material || null);
      renderMaterialsAssociations();
      renderMaterialsState();
      setMaterialState("save", view.draft ? "服务器：已载入" : "服务器：无草稿");
      setMaterialState("session", materialsEditor.recovery() ? "页面暂存：有" : "页面暂存：无");
      if (!view.draft && statusEl) {
        statusEl.textContent =
          "尚无本地资料草稿。第一次使用：1) 新增一条术语或人物；2）保存草稿；3）准备生产资料（准备不是批准）。";
      }
      setMaterialState("validate", "校验：未校验");
      if (materialsEditor.recovery()) {
        if ($("materials-restore")) $("materials-restore").hidden = false;
        if ($("materials-discard")) $("materials-discard").hidden = false;
      } else {
        hideMaterialsRecovery();
      }
    } catch (e) {
      if (statusEl) statusEl.textContent = "读取本地资料失败：" + (e.body?.error || e.message);
    } finally {
      if (materialsLoadingProject === project) materialsLoadingProject = null;
    }
  }

  function ensureMaterialsLoaded() {
    const project = getProjectId();
    if (!project || !isAuthed()) return;
    if (materialsLoadedProject === project || materialsLoadingProject === project) return;
    loadMaterialsView();
  }

  async function loadMaterialsComments() {
    const project = getProjectId();
    if (!project) return;
    try {
      const [mod, comments] = await Promise.all([
        ensureCollabMod(),
        api("/text/" + encodeURIComponent(project) + "/comments"),
      ]);
      if (project !== getProjectId()) return;
      mod.renderMaterialsCommentsList({
        doc,
        host: $("materials-comment-result"),
        statusEl: $("materials-status"),
        project,
        comments,
        getCurrentProject: getProjectId,
        formatLocation,
        promptText: (msg, def = "") => win.prompt(msg, def),
        apiCall: api,
        onReload: loadMaterialsComments,
      });
    } catch (e) {
      const st = $("materials-status");
      if (st) st.textContent = "读取评论失败：" + (e.body?.error || e.message);
    }
  }

  async function renderQaIssues() {
    const mod = await ensureCollabMod();
    mod.renderBlockQaIssues({
      doc,
      host: $("materials-qa-result"),
      issues: qaIssues,
      filter: $("materials-qa-filter")?.value || "",
      formatLocation,
      onNavigate: (paragraph) => onNavigate({ block: getBlockId(), paragraph }),
    });
  }

  async function renderMaterialsReport(result) {
    const mod = await ensureCollabMod();
    mod.renderMaterialsVisibilityReport({
      doc,
      host: $("materials-preview"),
      result,
      formatLocation,
      sectionTitles: {
        applicable: "适用（applicable）",
        automatic: "自动候选（automatic）",
        diagnostics: "诊断（diagnostics）",
      },
    });
  }

  function downloadBlob(blob, filename) {
    const url = URL.createObjectURL(blob);
    const a = doc.createElement("a");
    a.href = url;
    a.download = filename;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function bindEvents() {
    $("materials-load")?.addEventListener("click", loadMaterialsView);
    $("materials-refresh")?.addEventListener("click", loadMaterialsView);

    $("materials-validate")?.addEventListener("click", async () => {
      if (!materialsEditor) { loadMaterialsEditor(); return; }
      const snapshot = materialsEditor.previewState();
      if (!snapshot) { $("materials-status").textContent = "资料尚未载入或项目已变，请先刷新。"; return; }
      setMaterialState("validate", "校验：校验中…");
      $("materials-status").textContent = "正在校验本地资料…";
      $("materials-issues")?.replaceChildren();
      try {
        const result = await api("/text/" + encodeURIComponent(snapshot.project_id) + "/materials/validate", {
          workspace_id: snapshot.workspace_id,
          material: snapshot.material,
        });
        const issues = Array.isArray(result.issues) ? result.issues : [];
        for (const issue of issues) {
          const item = el(
            doc,
            "li",
            "",
            (Array.isArray(issue.path) ? issue.path.join(".") + "：" : "") + (issue.message || issue.code || "问题"),
          );
          $("materials-issues")?.append(item);
        }
        setMaterialState("validate", issues.length ? "校验：未通过（" + issues.length + " 处）" : "校验：通过（非批准）");
        $("materials-status").textContent = issues.length
          ? "校验未通过（" + issues.length + " 处），请按提示修改后重新校验。"
          : "校验通过。请保存草稿、准备资料，再由你单独批准。";
      } catch (e) {
        $("materials-status").textContent = "校验失败：" + materialAdvice(e.body?.error || e.message);
      }
    });

    $("materials-wizard")?.addEventListener("click", () => {
      if (!materialsEditor?.previewState?.()) { $("materials-status").textContent = "请先读取本地资料。"; return; }
      $("wizard-name").value = "";
      $("wizard-values").value = "";
      $("wizard-note").value = "";
      $("wizard-status").textContent = "";
      $("material-wizard")?.showModal?.();
    });

    $("wizard-add")?.addEventListener("click", () => {
      const kind = $("wizard-kind").value;
      const name = $("wizard-name").value.trim();
      const values = $("wizard-values").value.split(/[;；]/).map((s) => s.trim()).filter(Boolean);
      const note = $("wizard-note").value.trim();
      if (!name) { $("wizard-status").textContent = "请填写原文或姓名。"; return; }
      if (!values.length) { $("wizard-status").textContent = "请填写至少一个译法或别名。"; return; }
      const id = (kind === "terms" ? "t-" : "p-") + Date.now().toString(36);
      const patch =
        kind === "terms"
          ? { term_id: id, source: name, category: "common", allowed: values, note: note || undefined, scope: { kind: "project" }, evidence: [], status: "tentative" }
          : { person_id: id, name, aliases: values, terms: [], address_rules: [], voice: { description: note || "待补充" }, evidence: [], status: "tentative" };
      if (!materialsEditor.addWizardEntry(kind, patch)) {
        $("wizard-status").textContent = "当前不能新建，请确认资料已载入且不是观政。";
        return;
      }
      $("material-wizard")?.close?.();
      $("materials-status").textContent = "已加入本地草稿（未保存、未批准）；请检查后点「保存草稿」。";
    });

    $("materials-simple")?.addEventListener("change", (e) => {
      $("text-materials-editor")?.classList.toggle("simple-mode", e.target.checked);
      if (e.target.checked) $("materials-status").textContent = "简易模式：只显示常用字段；高级字段仍保留原值。";
    });

    $("text-materials-editor")?.addEventListener("click", (e) => {
      if (e.target?.closest?.('[data-role="add"]')) {
        $("materials-status").textContent = "第一步：填名称和译法；保存草稿后再按需补范围、证据或称谓。";
      }
    });

    $("materials-tbx-export")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) return;
      const r = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/termbase-tbx");
      if (!r.ok) { $("materials-status").textContent = "导出 TBX 失败"; return; }
      downloadBlob(await r.blob(), "ziyuan-termbase-" + project + ".tbx");
    });

    $("materials-tbx-import")?.addEventListener("click", () => $("materials-tbx-file")?.click());
    $("materials-tbx-file")?.addEventListener("change", async (e) => {
      const file = e.target.files?.[0];
      const project = getProjectId();
      if (!file || !project) return;
      try {
        const { text: xml } = await decodeImportedText(
          await file.arrayBuffer(),
          file.name,
          getProject()?.project?.source_language || null,
        );
        const r = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/termbase-tbx", {
          method: "POST",
          headers: { "Content-Type": "application/xml" },
          body: xml,
        });
        const data = await r.json().catch(() => ({}));
        if (!r.ok) throw new Error(data.error || "请求失败");
        await loadMaterialsView();
        $("materials-status").textContent = "已合并 TBX 到本地草稿（未批准）。";
      } catch (err) {
        $("materials-status").textContent = "导入 TBX 失败：" + (err.message || "");
      } finally {
        e.target.value = "";
      }
    });

    $("materials-tm-list")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) return;
      const mod = await ensureCollabMod();
      const entries = await api("/text/" + encodeURIComponent(project) + "/tm");
      if (project !== getProjectId()) return;
      mod.renderLocalTmPanel({
        doc,
        host: $("materials-tm-result"),
        statusEl: $("materials-status"),
        project,
        entries,
        getCurrentProject: getProjectId,
        apiCall: api,
        confirmAction: (msg) => win.confirm(msg),
        onReload: () => $("materials-tm-list")?.click(),
      });
    });

    $("materials-comment-list")?.addEventListener("click", loadMaterialsComments);
    $("materials-comment-add")?.addEventListener("click", async () => {
      const body = $("materials-comment-text").value.trim();
      const project = getProjectId();
      const block = getBlockId();
      if (!project || !block || !body) { $("materials-status").textContent = "请先选择块并写评论。"; return; }
      try {
        await api("/text/" + encodeURIComponent(project) + "/comments", {
          block,
          paragraph: getPickedParagraph() || "",
          body,
        });
        $("materials-comment-text").value = "";
        $("materials-status").textContent = "评论已保存（不修改译稿）。";
        await loadMaterialsComments();
      } catch (e) {
        $("materials-status").textContent = "保存评论失败：" + (e.body?.error || e.message);
      }
    });

    $("materials-termbase-export")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) { $("materials-status").textContent = "请先选择项目。"; return; }
      try {
        const response = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/termbase");
        if (!response.ok) throw new Error("导出失败");
        downloadBlob(await response.blob(), "ziyuan-termbase-" + project + ".csv");
        $("materials-status").textContent = "已导出术语表 CSV（本地草稿）。";
      } catch (e) {
        $("materials-status").textContent = "导出失败：" + materialAdvice(e.message);
      }
    });

    $("materials-termbase-export-bom")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) { $("materials-status").textContent = "请先选择项目。"; return; }
      try {
        const response = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/termbase?bom=1");
        if (!response.ok) throw new Error("导出失败");
        downloadBlob(await response.blob(), "ziyuan-termbase-" + project + "-excel.csv");
        $("materials-status").textContent = "已导出 Excel 友好术语表 CSV（含 UTF-8 BOM）。";
      } catch (e) {
        $("materials-status").textContent = "导出失败：" + materialAdvice(e.message);
      }
    });

    $("materials-termbase-propose")?.addEventListener("click", async () => {
      const project = getProjectId();
      const block = getBlockId();
      if (!project || !block) { $("materials-status").textContent = "请先选择项目和块。"; return; }
      const viewer = !isAuthed() || isViewer();
      try {
        const endpoint = "/text/" + encodeURIComponent(project) + "/blocks/" + encodeURIComponent(block) + "/term-proposals";
        const [mod, report] = await Promise.all([
          ensureCollabMod(),
          viewer ? api(endpoint) : api(endpoint, { write: true }),
        ]);
        if (project !== getProjectId() || block !== getBlockId()) return;
        const list = report.candidates || [];
        $("materials-status").textContent = viewer
          ? list.length
            ? `已预览 ${list.length} 条候选术语（观政只读，未写入磁盘）。`
            : "当前块未发现新的候选术语（观政只读）。"
          : list.length
            ? `已提取 ${list.length} 条候选术语并写入 ${report.path}（不自动入库；可在下方选填译法收入本地草稿）。`
            : `当前块未发现新的候选术语（已写入 ${report.path}）。`;
        mod.renderTermProposalsPanel({
          doc,
          host: $("materials-proposals"),
          statusEl: $("materials-status"),
          report,
          project,
          viewer,
          getCurrentProject: getProjectId,
          formatLocation,
          onNavigate: (paragraph) => onNavigate({ block, paragraph }),
          apiCall: api,
          onMerged: () => loadMaterialsView(),
        });
      } catch (e) {
        $("materials-status").textContent = "提取失败：" + materialAdvice(e.body?.error || e.message);
      }
    });

    $("materials-termbase-import")?.addEventListener("click", () => $("materials-termbase-file")?.click());
    $("materials-termbase-file")?.addEventListener("change", async (e) => {
      const file = e.target.files?.[0];
      const project = getProjectId();
      if (!file || !project) return;
      try {
        const { text } = await decodeImportedText(
          await file.arrayBuffer(),
          file.name,
          getProject()?.project?.source_language || null,
        );
        const response = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/termbase", {
          method: "POST",
          headers: { "Content-Type": "text/csv" },
          body: text,
        });
        const data = await response.json().catch(() => ({}));
        if (!response.ok) throw new Error(data.error || "导入失败");
        $("materials-status").textContent = "已合并术语表到本地草稿（未批准）；请刷新或重新读取。";
        await loadMaterialsView();
      } catch (err) {
        $("materials-status").textContent = "导入失败：" + materialAdvice(err.message);
      }
      e.target.value = "";
    });

    $("materials-bundle-export")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) { $("materials-status").textContent = "请先选择项目。"; return; }
      try {
        const response = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/bundle");
        if (!response.ok) {
          const data = await response.json().catch(() => ({}));
          throw new Error(data.error || "导出资料包失败");
        }
        downloadBlob(await response.blob(), "ziyuan-materials-bundle-" + project + ".json");
        $("materials-status").textContent =
          "已导出跨卷结构化资料包 JSON（仅含人物、术语与称谓规则草稿，不含译稿与事件簿）。";
      } catch (e) {
        $("materials-status").textContent = "导出失败：" + materialAdvice(e.message);
      }
    });

    $("materials-bundle-import")?.addEventListener("click", () => {
      if (!getProjectId()) { $("materials-status").textContent = "请先选择项目。"; return; }
      $("materials-bundle-file")?.click();
    });
    $("materials-bundle-file")?.addEventListener("change", async (e) => {
      const file = e.target.files?.[0];
      const project = getProjectId();
      if (!file || !project) return;
      const viewer = !isAuthed() || isViewer();
      try {
        const rawText = await file.text();
        const response = await fetchFn("api/text/" + encodeURIComponent(project) + "/materials/bundle/preview", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: rawText,
        });
        const data = await response.json().catch(() => ({}));
        if (!response.ok) throw new Error(data.error || "资料包预览失败");
        if (project !== getProjectId()) return;
        const mod = await ensureCollabMod();
        $("materials-status").textContent = viewer
          ? "已完成跨卷资料包只读预览（观政模式不可写入草稿）。"
          : "已完成跨卷资料包预览；请核对下方新增／合并计数与提示后再确认合并入本地草稿。";
        mod.renderMaterialBundlePreviewPanel({
          doc,
          host: $("materials-bundle-preview"),
          statusEl: $("materials-status"),
          preview: data,
          project,
          viewer,
          getCurrentProject: getProjectId,
          onConfirm: async (preview) => {
            const res = await fetchFn(
              "api/text/" +
                encodeURIComponent(project) +
                "/materials/bundle/import?confirm=" +
                encodeURIComponent(preview.fingerprint),
              { method: "POST", headers: { "Content-Type": "application/json" }, body: rawText },
            );
            const imported = await res.json().catch(() => ({}));
            if (!res.ok) throw new Error(imported.error || "资料包导入失败");
            $("materials-status").textContent =
              `已将跨卷资料包合并入本地草稿（修订 ${imported.receipt?.revision || ""}，尚未批准生产上下文）：术语新增 ${imported.preview?.terms_added ?? 0} 合并 ${imported.preview?.terms_merged ?? 0}，人物新增 ${imported.preview?.persons_added ?? 0} 合并 ${imported.preview?.persons_merged ?? 0}。`;
            await loadMaterialsView();
          },
          onCancel: () => {
            $("materials-status").textContent = "已取消跨卷资料包导入，未改动草稿。";
          },
        });
      } catch (err) {
        $("materials-status").textContent = "资料包预览失败：" + materialAdvice(err.message);
      }
      e.target.value = "";
    });

    $("materials-qa")?.addEventListener("click", async () => {
      const project = getProjectId();
      const block = getBlockId();
      if (!project || !block) { $("materials-status").textContent = "请先选择项目和块。"; return; }
      try {
        const report = await api("/text/" + encodeURIComponent(project) + "/blocks/" + encodeURIComponent(block) + "/qa");
        qaIssues = report.issues || [];
        renderQaIssues();
      } catch (e) {
        $("materials-qa-result").textContent = "检查失败：" + materialAdvice(e.body?.error || e.message);
      }
    });
    $("materials-qa-filter")?.addEventListener("change", renderQaIssues);
    $("materials-qa-ignore")?.addEventListener("click", () => {
      const host = $("materials-qa-result");
      for (const box of host?.querySelectorAll?.('input[type="checkbox"]:checked') || []) {
        box.closest("label")?.remove();
      }
      $("materials-status").textContent = "已在本次查看中忽略选中问题；未修改译稿或记录。";
    });

    $("materials-diff-run")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) { $("materials-status").textContent = "请先选择项目。"; return; }
      try {
        const [mod, diff] = await Promise.all([
          ensureCollabMod(),
          api("/text/" + encodeURIComponent(project) + "/materials/diff"),
        ]);
        $("materials-diff").textContent = mod.formatMaterialsDiffReport(diff);
      } catch (e) {
        $("materials-diff").textContent = "对比失败：" + materialAdvice(e.body?.error || e.message);
      }
    });

    $("materials-approve-context")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) { $("materials-status").textContent = "请先选择项目。"; return; }
      if (!isAuthed() || isViewer()) { $("materials-status").textContent = "观政不能批准上下文。"; return; }
      if (!win.confirm("确定将当前已准备的上下文批准为新版本？此前旧版译稿会被标为「上下文已更新」。")) return;
      $("materials-status").textContent = "正在批准上下文…";
      try {
        const r = await api("/text/" + encodeURIComponent(project) + "/context/approve", {});
        if (project !== getProjectId()) return;
        $("materials-status").textContent = `上下文已批准为 v${r.version}；此后下诏与人工送审均使用此版本。`;
        setMaterialState("save", `服务器：已批准 v${r.version}`);
        await onReloadProject();
      } catch (e) {
        if (project === getProjectId()) {
          $("materials-status").textContent = "批准上下文失败：" + materialAdvice(e.body?.error || e.message);
        }
      }
    });

    $("materials-prepare")?.addEventListener("click", async () => {
      const project = getProjectId();
      if (!project) { $("materials-status").textContent = "请先选择项目。"; return; }
      if (!isAuthed() || isViewer()) { $("materials-status").textContent = "观政不能准备生产资料。"; return; }
      setMaterialState("save", "服务器：准备中…");
      try {
        const result = await api("/text/" + encodeURIComponent(project) + "/materials/prepare", {});
        setMaterialState("save", "服务器：已准备（未批准）");
        $("materials-status").textContent =
          "已准备生产资料（" +
          result.bytes +
          " 字节）；尚未批准。下一步：在同一工具栏点「批准上下文」，或运行 ziyuan text context approve " +
          project;
      } catch (e) {
        setMaterialState("save", "服务器：准备失败");
        $("materials-status").textContent = "准备失败：" + materialAdvice(e.body?.error || e.message);
      }
    });

    $("materials-backup")?.addEventListener("click", () => {
      const snapshot = materialsEditor?.previewState();
      if (!snapshot) { $("materials-status").textContent = "资料尚未载入，无法导出。"; return; }
      const text = JSON.stringify(
        { workspace_id: snapshot.workspace_id, project: snapshot.project_id, revision: snapshot.revision, material: snapshot.material },
        null,
        2,
      );
      downloadBlob(
        new Blob([text], { type: "application/json" }),
        "ziyuan-materials-" + snapshot.project_id + "-" + snapshot.revision + ".json",
      );
      $("materials-status").textContent = "已导出当前资料备份（未批准草稿；可用于人工恢复）。";
    });

    $("materials-copy")?.addEventListener("click", async () => {
      const snapshot = materialsEditor?.previewState();
      if (!snapshot) { $("materials-status").textContent = "资料尚未载入，无法复制。"; return; }
      const text = JSON.stringify(
        { workspace_id: snapshot.workspace_id, project: snapshot.project_id, revision: snapshot.revision, material: snapshot.material },
        null,
        2,
      );
      try {
        await win.navigator.clipboard.writeText(text);
        $("materials-status").textContent = "已复制当前资料恢复 JSON（未批准草稿；可留作人工恢复）。";
      } catch {
        $("materials-status").textContent = "浏览器不允许写剪贴板；请手动复制当前资料内容。";
      }
    });

    $("materials-restore")?.addEventListener("click", () => {
      if (!materialsEditor?.restoreRecovery()) { $("materials-status").textContent = "没有可恢复的页面暂存。"; return; }
      hideMaterialsRecovery();
      renderMaterialsState();
      setMaterialState("session", "页面暂存：已恢复");
      $("materials-status").textContent = "已恢复页面暂存（未保存、未批准）；请核对后保存。";
    });

    $("materials-discard")?.addEventListener("click", async () => {
      if (!materialsEditor) return;
      materialsEditor.discardLocal();
      hideMaterialsRecovery();
      await loadMaterialsView();
      setMaterialState("session", "页面暂存：已放弃本地");
      $("materials-status").textContent =
        "已放弃本地改动并载入服务器版本（未批准）；如仍需旧输入，请从复制恢复 JSON 取回。";
    });

    $("n2b-refresh")?.addEventListener("click", () => {
      const host = $("text-n2b-hints");
      if (host) host.dataset.key = "";
      const st = $("n2b-assoc-state");
      if (st) st.textContent = "已刷新；使用当前临时关联";
      renderN2bHints();
    });

    $("materials-preview-run")?.addEventListener("click", async () => {
      const snapshot = materialsEditor?.previewState();
      if (!snapshot) { $("materials-status").textContent = "资料尚未载入或项目已变，请先刷新。"; return; }
      const block = getBlockId();
      if (!block) { $("materials-status").textContent = "请先在左侧选一组译稿，再预览身份可见性。"; return; }
      $("materials-status").textContent = "正在计算当前块的本地可见性…";
      $("materials-preview").textContent = "";
      try {
        const result = await api("/text/" + encodeURIComponent(snapshot.project_id) + "/materials/preview", {
          workspace_id: snapshot.workspace_id,
          material: snapshot.material,
          block,
          associations: readMaterialsAssociations(),
        });
        await renderMaterialsReport(result);
        $("materials-status").textContent =
          "预览只表示当前本地资料的身份判定；未标注段落按 unknown 处理，不是批准，也不外发。";
      } catch (e) {
        $("materials-status").textContent = "预览失败：" + (e.body?.error || e.message);
      }
    });

    $("materials-save")?.addEventListener("click", async () => {
      if (!materialsEditor) { loadMaterialsEditor(); return; }
      if (!isAuthed() || isViewer()) { $("materials-status").textContent = "观政不能保存本地资料。"; return; }
      const snapshot = materialsEditor.previewState();
      if (!snapshot) { $("materials-status").textContent = "资料尚未载入或项目已变，请先刷新。"; return; }
      materialsSaveRequest ||= "web-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
      setMaterialState("save", "服务器：保存中…");
      $("materials-status").textContent = "正在保存本地资料草稿…";
      try {
        await api("/text/" + encodeURIComponent(snapshot.project_id) + "/materials/draft", {
          workspace_id: snapshot.workspace_id,
          request_id: materialsSaveRequest,
          expected_revision: snapshot.revision,
          material: snapshot.material,
        });
        materialsSaveRequest = null;
        await loadMaterialsView();
        setMaterialState("save", "服务器：已保存");
        setMaterialState("validate", "校验：未校验");
        $("materials-status").textContent = "已保存本地资料草稿（未批准；不会自动生效）。";
      } catch (e) {
        setMaterialState("save", "服务器：保存失败");
        $("materials-status").textContent =
          "保存失败：" +
          materialAdvice(e.body?.error || e.message) +
          " 当前输入仍在编辑器中，未自动覆盖远端。可先「导出备份文件」留档，再「放弃本地，载入服务器」核对。";
        if ($("materials-discard")) $("materials-discard").hidden = false;
      }
    });
  }

  bindEvents();

  return {
    ensureMaterialsLoaded,
    loadMaterialsView,
    renderMaterialsAssociations,
    renderN2bHints,
    readMaterialsAssociations,
    materialAdvice,
    fillAssocDatalists,
  };
}
